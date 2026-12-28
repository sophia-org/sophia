//! Lasting enrollment of one disposable client. The trusted launcher keeps
//! the client's directory in `/custody`, outside Session. Each role signs in
//! its own process, which sees only that role's key.
use super::*;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use serde::{Deserialize, Serialize};
use std::{
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    process::Command,
};

const CUSTODY: &str = "/custody";
const WAIT: Duration = Duration::from_secs(5);
const LEASE_MS: u64 = 10_000;
/// One launch can use this many seat attempts past the restored one.
const ATTEMPTS: u64 = 32;
const ADMISSIONS: u32 = 5;
/// Purpose, seat, five counters and the nonce.
pub const REQUEST_BYTES: usize = 1 + 32 + 5 * 8 + 32;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Inspect,
    Driver,
    Capture,
}

impl Role {
    pub const ALL: [Self; 3] = [Self::Inspect, Self::Driver, Self::Capture];

    pub fn name(self) -> &'static str {
        match self {
            Self::Inspect => "inspect",
            Self::Driver => "driver",
            Self::Capture => "capture",
        }
    }

    pub fn namespace(self) -> u64 {
        match self {
            Self::Inspect => 5,
            Self::Driver => 4,
            Self::Capture => 6,
        }
    }

    // Unique for as long as an authority number is never reused.
    fn principal(self, authority: NonZeroU64) -> io::Result<NonZeroU64> {
        authority
            .checked_mul(const { NonZeroU64::new(100).unwrap() })
            .and_then(|n| n.checked_add(self as u64 + 1))
            .ok_or_else(denied)
    }

    /// The one policy this role may hold. Only the service generations come
    /// from Session, and enrollment fixes them.
    pub fn policy(
        self,
        principal: NonZeroU64,
        key: [u8; 32],
        expires_unix: u64,
        catalog: u64,
        inspection: Option<NonZeroU64>,
    ) -> io::Result<Policy> {
        let policy = Policy {
            principal: Principal::ConfinedAgent(principal),
            key,
            expires_unix,
            profile: match self {
                Self::Capture => OperatorProfile::Operator,
                _ => OperatorProfile::Isolated,
            },
            consent: AssistantConsent::AskEveryTime,
            commands: ControlCatalog {
                generation: catalog,
                commands: Vec::new(),
            },
            inspection,
            window_access: (self == Self::Driver).then_some(WindowAccess::Input),
            desktop_access: (self == Self::Capture).then_some(DesktopAccess::Capture),
        };
        if inspection.is_some() != (self == Self::Inspect) || !policy.eligible(Desktop::Disposable)
        {
            return Err(denied());
        }
        Ok(policy)
    }
}

/// `client.json`. Public facts only, written once at enrollment.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Client {
    version: u8,
    authority: NonZeroU64,
    expires_unix: u64,
    /// OpenSSH public keys, in the order of `Role::ALL`.
    keys: [String; 3],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoleState {
    pub role: Role,
    pub principal: NonZeroU64,
    pub key: [u8; 32],
    /// None until the owner approves this role's enrollment.
    pub credential: Option<NonZeroU64>,
}

/// What the store being launched already holds. It grants nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct State {
    pub authority: NonZeroU64,
    /// Every request of this seat takes the next number, whatever its role.
    pub next_attempt: u64,
    pub roles: [RoleState; 3],
}

impl State {
    // A record outside the client's three fixed roles refuses the launch.
    fn derive(authority: NonZeroU64, keys: [[u8; 32]; 3], snapshot: &Snapshot) -> io::Result<Self> {
        let mut roles = [RoleState {
            role: Role::Inspect,
            principal: authority,
            key: [0; 32],
            credential: None,
        }; 3];
        let mut known = 0;
        for ((state, role), key) in roles.iter_mut().zip(Role::ALL).zip(keys) {
            let principal = role.principal(authority)?;
            let id = Principal::ConfinedAgent(principal);
            if snapshot.retired.iter().any(|&(k, p)| k == key || p == id) {
                return Err(denied());
            }
            let mut credential = None;
            if let Some(r) = snapshot.records.iter().find(|r| r.policy.principal == id) {
                let p = &r.policy;
                let expected = role.policy(
                    principal,
                    key,
                    p.expires_unix,
                    p.commands.generation,
                    p.inspection,
                )?;
                if *p != expected || r.source != source(role, principal) {
                    return Err(denied());
                }
                credential = NonZeroU64::new(r.generation);
                known += 1;
            }
            *state = RoleState {
                role,
                principal,
                key,
                credential,
            };
        }
        if known != snapshot.records.len() {
            return Err(denied());
        }
        Ok(Self {
            authority,
            next_attempt: snapshot.last.checked_add(1).ok_or_else(denied)?,
            roles,
        })
    }

    pub fn role(&self, role: Role) -> RoleState {
        self.roles[role as usize]
    }

    fn json(&self, client: &Client) -> io::Result<Vec<u8>> {
        let mut roles = serde_json::Map::new();
        for r in self.roles {
            roles.insert(
                r.role.name().into(),
                serde_json::json!({
                    "principal": r.principal,
                    "namespace": r.role.namespace(),
                    "key": client.keys[r.role as usize],
                    "credential": r.credential,
                }),
            );
        }
        Ok(serde_json::to_vec(&serde_json::json!({
            "version": 1,
            "authority": self.authority,
            "expires_unix": client.expires_unix,
            "next_attempt": self.next_attempt,
            "roles": roles,
        }))?)
    }
}

fn source(role: Role, principal: NonZeroU64) -> EnrollmentSource {
    EnrollmentSource::Launch {
        principal: principal.get(),
        namespace: role.namespace(),
        audience: principal.get(),
    }
}

/// In Session, before the handoff is opened. The same facts the launcher
/// sent to the console, read from the policy file Session is about to use.
pub fn state(handoff: &SessionHandoff) -> io::Result<State> {
    let expected = handoff.expected.ok_or_else(denied)?;
    let [inspect, driver, capture] = handoff.signers.as_slice() else {
        return Err(denied());
    };
    let authority = NonZeroU64::new(inspect.agent().get() / 100).ok_or_else(denied)?;
    let links = [inspect, driver, capture];
    for (link, role) in links.iter().zip(Role::ALL) {
        if link.agent() != role.principal(authority)? {
            return Err(denied());
        }
    }
    let bytes = contents(&mut handoff.policy.try_clone()?)?;
    let snapshot = Snapshot::decode(Desktop::Disposable, &bytes, expected)?;
    State::derive(authority, links.map(AssistantLink::key), &snapshot)
}

fn directory(path: &Path) -> io::Result<File> {
    let dir = File::from(rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )?);
    protected_directory(&dir)?;
    Ok(dir)
}

fn new_directory(path: &Path) -> io::Result<File> {
    std::fs::DirBuilder::new().mode(0o700).create(path)?;
    directory(path)
}

impl Client {
    /// Explicit first use in an empty directory. Makes keys and an empty
    /// store but approves nothing. Every launch then resumes this store, so
    /// a lost store can never start again at the first attempt.
    pub(crate) fn enroll(root: &Path, authority: NonZeroU64, expires_unix: u64) -> io::Result<()> {
        let dir = directory(root)?;
        remaining(expires_unix)?;
        let keys_dir = new_directory(&root.join("keys"))?;
        let mut keys = [const { String::new() }; 3];
        for (role, key) in Role::ALL.into_iter().zip(&mut keys) {
            *key = AssistantKey::provision(&new_directory(&root.join("keys").join(role.name()))?)?;
        }
        keys_dir.sync_all()?;
        let client = Self {
            version: 1,
            authority,
            expires_unix,
            keys,
        };
        client.check()?;
        let policies = new_directory(&root.join("policies"))?;
        let receipts = new_directory(&root.join("receipts"))?;
        let (custodian, policy) = client.scope().create(&policies, &receipts)?;
        let empty = Snapshot {
            last: 0,
            retired: Vec::new(),
            records: Vec::new(),
        };
        custodian.commit(empty.write(Desktop::Disposable, &policy)?)?;
        let mut file = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(root.join("client.json"))?;
        file.write_all(&serde_json::to_vec(&client)?)?;
        file.sync_all()?;
        dir.sync_all()
    }

    pub(crate) fn load(root: &Path) -> io::Result<Self> {
        directory(root)?;
        let file = rustix::fs::open(
            root.join("client.json"),
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
            Mode::empty(),
        )?;
        let client: Self = protected_object(File::from(file), 4096)?;
        client.check()?;
        Ok(client)
    }

    fn check(&self) -> io::Result<()> {
        let [a, b, c] = self.public_keys()?;
        if self.version != 1 || a == b || b == c || a == c {
            return Err(denied());
        }
        Role::Capture.principal(self.authority).map(|_| ())
    }

    fn public_keys(&self) -> io::Result<[[u8; 32]; 3]> {
        let mut keys = [[0; 32]; 3];
        for (key, line) in keys.iter_mut().zip(&self.keys) {
            *key = sophia_factotum::operator::enrollment_key(line).ok_or_else(denied)?;
        }
        Ok(keys)
    }

    fn scope(&self) -> CheckpointScope {
        CheckpointScope {
            owner: NonZeroU64::MIN,
            authority: self.authority,
            desktop: Desktop::Disposable,
        }
    }

    /// Spends the receipt. Only a clean end writes a new one.
    fn resume(&self, root: &Path) -> io::Result<(CheckpointCustodian, File)> {
        self.scope().resume(
            &directory(&root.join("policies"))?,
            &directory(&root.join("receipts"))?,
        )
    }

    /// Retire every key of this client without a Session, used or not. An
    /// expired client can still be revoked.
    pub(crate) fn revoke(&self, root: &Path) -> io::Result<()> {
        let (mut custodian, policy) = self.resume(root)?;
        let mut snapshot = custodian.restored_snapshot()?;
        let stored = snapshot.records.drain(..);
        let mut retiring: Vec<_> = stored.map(|r| (r.policy.key, r.policy.principal)).collect();
        for (role, key) in Role::ALL.into_iter().zip(self.public_keys()?) {
            retiring.push((
                key,
                Principal::ConfinedAgent(role.principal(self.authority)?),
            ));
        }
        for (key, principal) in retiring {
            if !snapshot.retired.iter().any(|(k, _)| *k == key) {
                snapshot.retired.push((key, principal));
            }
        }
        custodian.commit(snapshot.write(Desktop::Disposable, &policy)?)
    }
}

/// Launcher verbs. Call before stdin is taken as the console:
/// `enroll AUTHORITY EXPIRES_UNIX`, `revoke`, and the internal `signer`.
/// False means the arguments are for another entry.
pub fn run(args: &[std::ffi::OsString]) -> io::Result<bool> {
    let words: Vec<_> = args.iter().filter_map(|a| a.to_str()).collect();
    let root = Path::new(CUSTODY);
    match (words.as_slice(), args.len()) {
        (["enroll", authority, expires], 3) => Client::enroll(
            root,
            authority.parse().map_err(|_| denied())?,
            expires.parse().map_err(|_| denied())?,
        )?,
        (["revoke"], 1) => Client::load(root)?.revoke(root)?,
        (["signer"], 1) => {
            let hardened = sophia_factotum::agent::harden(32 << 20);
            let dir = File::open(".")?;
            if !hardened.undumpable
                || !hardened.no_core
                || !rustix::fs::fstatvfs(&dir)?
                    .f_flag
                    .contains(rustix::fs::StatVfsMountFlags::RDONLY)
            {
                return Err(denied());
            }
            serve(
                AssistantKey::load(&dir)?,
                io::stdin().as_fd().try_clone_to_owned()?,
            )?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Keep this until `run_session` returns. Dropping it ends every signer.
pub struct Signers(Vec<(OwnedFd, sophia_runtime::ProtectedChild)>);

impl Drop for Signers {
    fn drop(&mut self) {
        for (control, _) in &self.0 {
            let _ = rustix::net::shutdown(control, rustix::net::Shutdown::Both);
        }
    }
}

/// The custodian, the policy file for `run_session`, and the signers.
/// None without an enrolled client. Never falls back to a new store.
pub fn open(console: &UnixStream) -> io::Result<Option<(CheckpointCustodian, File, Signers)>> {
    if !Path::new(CUSTODY).join("client.json").try_exists()? {
        return Ok(None);
    }
    let exe = std::env::current_exe()?;
    launch(Path::new(CUSTODY), console, |keys| {
        let mut command = Command::new("/usr/bin/bwrap");
        command
            .args(["--die-with-parent", "--unshare-user", "--unshare-all"])
            .args(["--uid", "0", "--gid", "0", "--ro-bind", "/", "/"])
            .args(["--clearenv", "--proc", "/proc", "--dev", "/dev"])
            .args(["--tmpfs", "/tmp", "--tmpfs", CUSTODY, "--ro-bind"])
            .arg(keys)
            .args(["/tmp/key", "--chdir", "/tmp/key"])
            .arg(&exe)
            .arg("signer");
        command
    })
    .map(Some)
}

pub(crate) fn launch(
    root: &Path,
    mut console: &UnixStream,
    spawn: impl Fn(&Path) -> Command,
) -> io::Result<(CheckpointCustodian, File, Signers)> {
    let client = Client::load(root)?;
    remaining(client.expires_unix)?;
    let mut signers = Signers(Vec::new());
    let mut controls = Vec::new();
    // Start every signer before the receipt is spent. A missing key then
    // leaves the store usable.
    for role in Role::ALL {
        let (control, stdin) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )?;
        let mut command = spawn(&root.join("keys").join(role.name()));
        command.stdin(stdin);
        sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut command);
        let signer = sophia_runtime::ProtectedChild::hold(command.spawn()?);
        // Its end of the channel is the signer's alone from here on.
        drop(command);
        signers
            .0
            .push((control.try_clone()?, signer.map_err(io::Error::other)?));
        control::check_pair(&control)?;
        control::wait(&control, Some(Instant::now() + WAIT), None)?;
        let mut key = [0; 32];
        if sophia_linux_peer::recv_plain(control.as_fd(), &mut key, false)? != key.len()
            || key != client.public_keys()?[role as usize]
        {
            return Err(denied());
        }
        controls.push(control);
    }
    let (mut custodian, policy) = client.resume(root)?;
    let snapshot = custodian.restored_snapshot()?;
    let state = State::derive(client.authority, client.public_keys()?, &snapshot)?;
    for (control, r) in controls.iter().zip(state.roles) {
        let id = Principal::ConfinedAgent(r.principal);
        let stored = snapshot.records.iter().find(|s| s.policy.principal == id);
        if stored.is_some_and(|s| s.policy.expires_unix != client.expires_unix) {
            return Err(denied());
        }
        let profile = Profile {
            role: r.role,
            principal: r.principal,
            expires_unix: client.expires_unix,
            last_attempt: snapshot.last,
            enrolled: stored.map(|s| Enrolled {
                credential: s.generation,
                catalog: s.policy.commands.generation,
                inspection: s.policy.inspection,
            }),
        };
        control::send(control, &serde_json::to_vec(&profile)?)?;
        control::wait(control, Some(Instant::now() + WAIT), None)?;
        let (agent, key, wire) = links::receive_link(control, None)?;
        if agent != r.principal || key != r.key {
            return Err(denied());
        }
        links::insert(&mut custodian.signers, agent, key, wire)?;
    }
    let record = state.json(&client)?;
    if record.len() > 4096 {
        return Err(denied());
    }
    console.write_all(&[&(record.len() as u32).to_le_bytes()[..], &record].concat())?;
    Ok((custodian, policy, signers))
}

/// Sent once by the launcher. Nothing in a request can change it.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    role: Role,
    principal: NonZeroU64,
    expires_unix: u64,
    last_attempt: u64,
    enrolled: Option<Enrolled>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Enrolled {
    credential: u64,
    catalog: u64,
    inspection: Option<NonZeroU64>,
}

// The X11 application trial starts from fresh allocators, with one confined
// X group and this driver. The request never names a target.
pub(crate) fn target() -> io::Result<WindowInput> {
    Ok(WindowInput {
        application_session: NonZeroU64::MIN,
        seat: sophia_protocol::SeatId::from_raw(1),
        window: sophia_9p_authority::driver::Window::parse(b"0000000000000001")
            .ok_or_else(denied)?,
        namespace: sophia_protocol::NamespaceId::from_raw(2),
        driver: sophia_protocol::ClientAdmissionId::from_raw(2),
        driver_namespace: sophia_protocol::NamespaceId::from_raw(Role::Driver.namespace()),
        demo: None,
    })
}

struct Signing {
    key: AssistantKey,
    profile: Profile,
    first: u64,
    admissions: u32,
    origin: Option<([u8; 32], u64, u64)>,
}

impl Signing {
    fn answer(&mut self, request: &[u8; REQUEST_BYTES]) -> io::Result<Proof> {
        let mut bytes = request.as_slice();
        let purpose = match read(&mut bytes)? {
            [1] => Purpose::Enroll,
            [2] => Purpose::Admit,
            _ => return Err(denied()),
        };
        let seat = read(&mut bytes)?;
        let mut number = || read(&mut bytes).map(u64::from_le_bytes);
        let (session, launch, attempt) = (number()?, number()?, number()?);
        let (catalog, inspection) = (number()?, NonZeroU64::new(number()?));
        let nonce = read(&mut bytes)?;
        let p = &mut self.profile;
        let origin = (seat, session, launch);
        if seat == [0; 32]
            || session == 0
            || launch == 0
            || *self.origin.get_or_insert(origin) != origin
            || attempt <= p.last_attempt
            || attempt - self.first > ATTEMPTS
        {
            return Err(denied());
        }
        remaining(p.expires_unix)?;
        let credential = match (purpose, p.enrolled) {
            (Purpose::Enroll, None) => attempt,
            (Purpose::Admit, Some(e))
                if (e.catalog, e.inspection) == (catalog, inspection)
                    && self.admissions < ADMISSIONS =>
            {
                e.credential
            }
            _ => return Err(denied()),
        };
        let key = self.key.public_key();
        let admit = purpose == Purpose::Admit;
        let statement = Statement {
            purpose,
            seat,
            session,
            attempt,
            credential,
            lock_epoch: 0,
            desktop: Desktop::Disposable,
            policy: p
                .role
                .policy(p.principal, key, p.expires_unix, catalog, inspection)?,
            channel: Channel::Launch {
                principal: p.principal.get(),
                namespace: p.role.namespace(),
                launch,
                audience: p.principal.get(),
            },
            lease_ms: if admit { LEASE_MS } else { 0 },
            window: (admit && p.role == Role::Driver).then(target).transpose()?,
        };
        let proof = self.key.sign(purpose, statement.binding()?, nonce)?;
        p.last_attempt = attempt;
        self.admissions += u32::from(admit);
        // Session decides whether the enrollment counts. If it was refused,
        // it also refuses an admission that names this credential.
        p.enrolled = Some(Enrolled {
            credential,
            catalog,
            inspection,
        });
        Ok(proof)
    }
}

/// Runs until the launcher or the agent closes its channel. Any refusal is
/// an error, which closes both.
fn serve(key: AssistantKey, control: OwnedFd) -> io::Result<()> {
    control::check_pair(&control)?;
    control::send(&control, &key.public_key())?;
    // The launcher starts all three signers before it sends a profile.
    control::wait(&control, Some(Instant::now() + 3 * WAIT), None)?;
    let mut buffer = [0; 1024];
    let size = sophia_linux_peer::recv_plain(control.as_fd(), &mut buffer, false)?;
    let profile: Profile = serde_json::from_slice(&buffer[..size]).map_err(|_| denied())?;
    remaining(profile.expires_unix)?;
    let (wire, peer) = UnixStream::pair()?;
    links::send_link(&control, profile.principal, key.public_key(), peer, None)?;
    let mut signing = Signing {
        key,
        first: profile.last_attempt,
        profile,
        admissions: 0,
        origin: None,
    };
    let ended = |fd: std::os::fd::BorrowedFd<'_>| {
        matches!(sophia_linux_peer::recv_plain(fd, &mut [0], true), Ok(0))
    };
    loop {
        if let Err(e) = control::wait(&wire, None, Some(&control)) {
            return if ended(control.as_fd()) {
                Ok(())
            } else {
                Err(e)
            };
        }
        if ended(wire.as_fd()) {
            return Ok(());
        }
        let mut request = [0; REQUEST_BYTES];
        signer::receive_record(&wire, &mut request, Some(&control), Instant::now() + WAIT)?;
        let proof = signing.answer(&request)?;
        let armor = proof.as_bytes();
        links::send_once(
            &wire,
            &[&(armor.len() as u32).to_le_bytes()[..], armor].concat(),
        )?;
    }
}
