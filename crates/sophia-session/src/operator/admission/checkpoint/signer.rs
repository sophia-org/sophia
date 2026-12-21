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
            || p.profile != OperatorProfile::Assistant
            || !matches!(intent.channel, Channel::Launch { .. })
        {
            return Err(denied());
        }
        remaining(p.expires_unix)?;
        let binding = intent.binding()?;
        if binding != requested {
            return Err(denied());
        }
        let armor = SshSig::sign(
            &self.0,
            namespace(intent.purpose),
            HashAlg::Sha512,
            &message(intent.purpose, binding, nonce),
        )
        .and_then(|s| s.to_pem(LineEnding::LF))
        .map_err(|_| denied())?;
        Proof::new(armor.as_bytes()).ok_or_else(denied)
    }
}

/// A protected signer's fixed intent for one launch. Recreate on Session,
/// policy, credential, catalog or epoch change. The agent cannot select
/// these facts, the operation, or the lease on the private proof channel.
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
            || policy.profile != OperatorProfile::Assistant
            || !policy.eligible(Desktop::Personal)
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
    pub fn enroll(&mut self, deadline: Instant) -> io::Result<()> {
        self.answer(Purpose::Enroll, 0, deadline)
    }

    /// Authorize a single fresh proof. Session still checks consent.
    pub fn admit(&mut self, lease_ms: u64, deadline: Instant) -> io::Result<()> {
        self.answer(Purpose::Admit, lease_ms, deadline)
    }

    fn answer(&mut self, purpose: Purpose, lease_ms: u64, deadline: Instant) -> io::Result<()> {
        use rustix::net::{SendFlags, send};
        let mut wire = self.wire.take().ok_or_else(denied)?;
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
        if (purpose == Purpose::Enroll) != self.credential.is_none() {
            return Err(denied());
        }
        let mut request = [0; 104];
        links::read_record(&mut wire, &mut request, deadline)?;
        let mut bytes = request.as_slice();
        let launch = u64::from_le_bytes(read(&mut bytes)?);
        let attempt = u64::from_le_bytes(read(&mut bytes)?);
        if attempt <= self.startup.last_attempt
            || *self.launch.get_or_insert(launch) != launch
            || u64::from_le_bytes(read(&mut bytes)?) != self.epoch
            || u64::from_le_bytes(read(&mut bytes)?) != self.policy.commands.generation
            || u64::from_le_bytes(read(&mut bytes)?)
                != self.policy.inspection.map_or(0, NonZeroU64::get)
        {
            return Err(denied());
        }
        let credential = self.credential.map_or(attempt, NonZeroU64::get);
        let intent = Statement {
            purpose,
            seat: self.startup.seat,
            session: self.startup.session,
            attempt,
            credential,
            lock_epoch: self.epoch,
            desktop: Desktop::Personal,
            policy: self.policy.clone(),
            window: None,
            lease_ms,
            channel: Channel::Launch {
                principal,
                namespace,
                audience,
                launch,
            },
        };
        let proof = self
            .key
            .prove(&intent, read(&mut bytes)?, read(&mut bytes)?)?;
        let armor = proof.as_bytes();
        let reply = [&(armor.len() as u32).to_le_bytes()[..], armor].concat();
        if Instant::now() >= deadline
            || !owner::quiet(&wire)
            || send(&wire, &reply, SendFlags::NOSIGNAL | SendFlags::DONTWAIT)? != reply.len()
        {
            return Err(denied());
        }
        self.startup.last_attempt = attempt;
        self.credential = NonZeroU64::new(credential);
        self.wire = Some(wire);
        Ok(())
    }
}
