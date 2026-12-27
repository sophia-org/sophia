//! Runs in a protected signer outside Session. Only the signer gets the
//! directory. Its launcher supplies the independent registration and intent.
use super::*;
use sophia_factotum::operator::{message, namespace};
use ssh_key::{
    HashAlg, LineEnding, PrivateKey, SshSig,
    private::{Ed25519Keypair, KeypairData},
};
use zeroize::Zeroizing;

/// One local Assistant's dedicated OpenSSH identity. Never pass this handle
/// or the directory into Session, an application or a general signing agent.
pub struct AssistantKey(PrivateKey);

fn identity(dir: &File, flags: OFlags) -> io::Result<File> {
    protected_directory(dir)?;
    let file = File::from(openat(
        dir,
        "identity",
        flags | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::RUSR | Mode::WUSR,
    )?);
    protected(&file)?;
    Ok(file)
}

impl AssistantKey {
    /// Explicit first use. An interrupted write requires owner recovery.
    /// A missing or damaged credential must never trigger auto-provisioning.
    pub fn provision(dir: &File) -> io::Result<String> {
        let mut seed = Zeroizing::new([0; 32]);
        let n = rustix::rand::getrandom(&mut *seed, rustix::rand::GetRandomFlags::NONBLOCK)?;
        if n != seed.len() {
            return Err(denied());
        }
        let key = PrivateKey::new(KeypairData::Ed25519(Ed25519Keypair::from_seed(&seed)), "")
            .map_err(|_| denied())?;
        let bytes = key.to_openssh(LineEnding::LF).map_err(|_| denied())?;
        let mut file = identity(dir, OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY)?;
        file.write_all(bytes.as_bytes())?;
        file.sync_all()?;
        dir.sync_all()?;
        key.public_key().to_openssh().map_err(|_| denied())
    }

    /// Open only the key made by provision in a protected, stable directory.
    pub fn load(dir: &File) -> io::Result<Self> {
        let file = identity(dir, OFlags::RDONLY)?;
        let len = file.metadata()?.len();
        if !(1..=1024).contains(&len) {
            return Err(denied());
        }
        let mut bytes = Zeroizing::new(vec![0; len as usize]);
        file.read_exact_at(&mut bytes, 0)?;
        let key = PrivateKey::from_openssh(&*bytes).map_err(|_| denied())?;
        if key.key_data().ed25519().is_none()
            || key
                .to_openssh(LineEnding::LF)
                .map_err(|_| denied())?
                .as_bytes()
                != bytes.as_slice()
            || file.metadata()?.len() != len
        {
            return Err(denied());
        }
        Ok(Self(key))
    }

    pub fn public_key(&self) -> [u8; 32] {
        self.0
            .key_data()
            .ed25519()
            .expect("validated Ed25519 key")
            .public
            .0
    }

    /// The protected signer constructs intent independently. The request
    /// digest can veto that intent but can never replace the signed bytes.
    pub(crate) fn prove(
        &self,
        intent: &Statement,
        requested: [u8; 32],
        nonce: [u8; 32],
    ) -> io::Result<Proof> {
        let p = &intent.policy;
        if !intent.valid_personal_request()
            || p.key != self.public_key()
            || !p.offered_by_login()
            || !matches!(intent.channel, Channel::Launch { .. })
        {
            return Err(denied());
        }
        remaining(p.expires_unix)?;
        let binding = intent.binding()?;
        if binding != requested {
            return Err(denied());
        }
        self.sign(intent.purpose, binding, nonce)
    }

    // Only for a binding this process computed from its own statement.
    pub(super) fn sign(
        &self,
        purpose: Purpose,
        binding: [u8; 32],
        nonce: [u8; 32],
    ) -> io::Result<Proof> {
        let armor = SshSig::sign(
            &self.0,
            namespace(purpose),
            HashAlg::Sha512,
            &message(purpose, binding, nonce),
        )
        .and_then(|s| s.to_pem(LineEnding::LF))
        .map_err(|_| denied())?;
        Proof::new(armor.as_bytes()).ok_or_else(denied)
    }
}

/// A protected signer's fixed intent for one launch. Recreate on Session,
/// registration or rights change. The Session lock epoch may only
/// advance. Neither the requester nor Session chooses the operation or lease.
/// A receive timeout before any bytes returns TimedOut and leaves the channel
/// idle. A new call requires fresh intent. A partial record ends the channel.
pub struct AssistantSigner {
    key: AssistantKey,
    wire: Option<UnixStream>,
    startup: OwnerStartup,
    policy: Policy,
    source: EnrollmentSource,
    epoch: u64,
    credential: Option<NonZeroU64>,
    launch: Option<u64>,
}

impl AssistantSigner {
    /// Create the pair in this process before handoff. Give its other end
    /// only to the launcher. Obtain startup and intent independently of it.
    pub fn open(
        key: AssistantKey,
        wire: UnixStream,
        startup: OwnerStartup,
        policy: Policy,
        source: EnrollmentSource,
        epoch: u64,
        credential: Option<NonZeroU64>,
    ) -> io::Result<Self> {
        if key.public_key() != policy.key
            || !matches!(source, EnrollmentSource::Launch { .. })
            || !source.supports(policy.principal)
            || !policy.offered_by_login()
            || startup.session == 0
            || startup.last_attempt == u64::MAX
            || startup.seat == [0; 32]
            || credential.is_some_and(|id| id.get() > startup.last_attempt)
        {
            return Err(denied());
        }
        remaining(policy.expires_unix)?;
        Ok(Self {
            key,
            wire: Some(wire),
            startup,
            policy,
            source,
            epoch,
            credential,
            launch: None,
        })
    }

    /// Only when the protected caller independently intends to enroll.
    /// A proof creates no grant and does not establish that Session saved it.
    pub fn enroll(&mut self, deadline: Instant) -> io::Result<bool> {
        if self.credential.is_some() {
            return Err(denied());
        }
        self.answer(Purpose::Enroll, 0, deadline, None)
    }

    /// Explicit enrollment for a changed catalog or inspection generation.
    /// Preserve the exact rights and key expiry, always ask for consent.
    pub fn reapprove_catalog(&mut self, deadline: Instant) -> io::Result<bool> {
        if self.credential.is_none() {
            return Err(denied());
        }
        self.answer(Purpose::Enroll, 0, deadline, None)
    }

    /// Authorize a single fresh proof. Session still checks consent.
    pub fn admit(&mut self, lease_ms: u64, deadline: Instant) -> io::Result<()> {
        self.answer(Purpose::Admit, lease_ms, deadline, None)
            .map(|_| ())
    }

    pub(super) fn answer(
        &mut self,
        purpose: Purpose,
        lease_ms: u64,
        deadline: Instant,
        control: Option<&OwnedFd>,
    ) -> io::Result<bool> {
        use rustix::net::{SendFlags, send};
        let wire = self.wire.take().ok_or_else(denied)?;
        let ttl = remaining(self.policy.expires_unix)?.min(Duration::from_millis(CHALLENGE_MSEC));
        let deadline = deadline.min(Instant::now() + ttl);
        let EnrollmentSource::Launch {
            principal,
            namespace,
            audience,
        } = self.source
        else {
            return Err(denied());
        };
        if purpose == Purpose::Admit && self.credential.is_none() {
            return Err(denied());
        }
        let names_window = purpose == Purpose::Admit && self.policy.demo().is_some();
        let mut request = [0; 104 + WindowInput::BYTES];
        let size = if names_window { request.len() } else { 104 };
        if let Err(e) = receive_record(&wire, &mut request[..size], control, deadline) {
            if e.kind() == io::ErrorKind::TimedOut {
                self.wire = Some(wire);
            }
            return Err(e);
        }
        let (mut bytes, window) = request.split_at(104);
        let window = names_window
            .then(|| WindowInput::decode(window).ok_or_else(denied))
            .transpose()?;
        let launch = u64::from_le_bytes(read(&mut bytes)?);
        let attempt = u64::from_le_bytes(read(&mut bytes)?);
        let epoch = u64::from_le_bytes(read(&mut bytes)?);
        let catalog = u64::from_le_bytes(read(&mut bytes)?);
        let inspection = NonZeroU64::new(u64::from_le_bytes(read(&mut bytes)?));
        if attempt <= self.startup.last_attempt
            || *self.launch.get_or_insert(launch) != launch
            || epoch < self.epoch
        {
            return Err(denied());
        }
        let policy = if purpose == Purpose::Enroll {
            if self.credential.is_some() {
                self.policy.refreshed(catalog, inspection)?
            } else {
                if self.policy.inspection.is_some() != inspection.is_some() {
                    return Err(denied());
                }
                let mut initial = self.policy.clone();
                initial.commands.generation = catalog;
                initial.inspection = inspection;
                initial
            }
        } else {
            if self.policy.commands.generation != catalog || self.policy.inspection != inspection {
                return Err(denied());
            }
            self.policy.clone()
        };
        let credential = match purpose {
            Purpose::Enroll => attempt,
            Purpose::Admit => self.credential.ok_or_else(denied)?.get(),
        };
        let mut intent = Statement {
            purpose,
            seat: self.startup.seat,
            session: self.startup.session,
            attempt,
            credential,
            lock_epoch: epoch,
            desktop: Desktop::Personal,
            policy,
            window,
            lease_ms,
            channel: Channel::Launch {
                principal,
                namespace,
                audience,
                launch,
            },
        };
        let requested = read(&mut bytes)?;
        // Stop can withdraw standing consent without restarting the signer.
        // Only the exact same invocation with stricter consent can match.
        if purpose == Purpose::Admit
            && intent.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked
            && intent.binding()? != requested
        {
            intent.policy.consent = AssistantConsent::AskEveryTime;
        }
        let proof = self.key.prove(&intent, requested, read(&mut bytes)?)?;
        let armor = proof.as_bytes();
        let reply = [&(armor.len() as u32).to_le_bytes()[..], armor].concat();
        if Instant::now() >= deadline
            || control.is_some_and(|fd| !owner::quiet(fd))
            || !owner::quiet(&wire)
            || send(&wire, &reply, SendFlags::NOSIGNAL | SendFlags::DONTWAIT)? != reply.len()
        {
            return Err(denied());
        }
        self.epoch = epoch;
        self.startup.last_attempt = attempt;
        if purpose == Purpose::Admit {
            self.policy.consent = intent.policy.consent;
        }
        let mut accepted = true;
        if purpose == Purpose::Enroll {
            let mut reply = [0; 9];
            // Once signed there is no authority left to spend. Allow the
            // controlled enrollment its full review period to report a result.
            let deadline = if control.is_some() {
                Instant::now()
                    + remaining(self.policy.expires_unix)?
                        .min(Duration::from_millis(CHALLENGE_MSEC))
            } else {
                deadline
            };
            receive_record(&wire, &mut reply, control, deadline).map_err(|_| denied())?;
            if reply[..8] != attempt.to_le_bytes() || reply[8] > 1 || Instant::now() >= deadline {
                return Err(denied());
            }
            accepted = reply[8] == 1;
            if accepted {
                self.policy = intent.policy;
                self.credential = NonZeroU64::new(credential);
            }
        }
        self.wire = Some(wire);
        Ok(accepted)
    }
}

// TimedOut is reserved for a wait that consumed no part of a request.
pub(super) fn receive_record(
    wire: &UnixStream,
    mut bytes: &mut [u8],
    control: Option<&OwnedFd>,
    deadline: Instant,
) -> io::Result<()> {
    control::wait(wire, Some(deadline), control)?;
    loop {
        let n = sophia_linux_peer::recv_plain(wire.as_fd(), bytes, false)?;
        if n == 0 {
            return Err(denied());
        }
        bytes = &mut bytes[n..];
        if bytes.is_empty() {
            return Ok(());
        }
        control::wait(wire, Some(deadline), control).map_err(|_| denied())?;
    }
}
