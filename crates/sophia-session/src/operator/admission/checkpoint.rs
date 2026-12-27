//! Clean handoff between Sessions. The trusted launcher supplies both the
//! exclusive, preopened policy file and an independent expected digest.
//! Consume the previous checkpoint durably *before* using any permission.
//! A crash during ownership disables restoration until trusted recovery.
use super::*;
#[cfg(feature = "assistant-login")]
mod action;
#[cfg(feature = "assistant-login")]
pub use action::{run_assistant_action, run_assistant_client};
mod control;
#[path = "../../../tests/support/operator_demo_record.rs"]
mod demo_record;
#[cfg(feature = "operator-trial")]
pub mod enrollment;
mod links;
mod login;
pub use login::{AssistantLogin, AssistantOwner};
#[cfg(feature = "assistant-login")]
mod manager;
#[cfg(feature = "assistant-login")]
pub use manager::{AssistantStartup, AssistantSupervisor, run_assistant_login};
mod program;
mod relay;
#[cfg(feature = "remote-login")]
mod remote_login;
pub use control::{SignerControl, SignerInstruction, SignerOutcome};
pub(super) use links::{AssistantLink, Exchange};
pub(crate) use program::AssistantProgram;
pub use program::AssistantRegistration;
#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
pub use relay::RelayProcess;
pub use relay::RelayRegistration;
#[cfg(feature = "remote-login")]
pub(crate) use remote_login::RemoteStartup;
#[cfg(feature = "remote-login")]
pub use remote_login::{run_remote_agent, run_remote_login, run_remote_manager};
#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
mod sandbox;
mod selection;
#[cfg(any(test, feature = "assistant-signer"))]
mod signer;
use rustix::fs::{Mode, OFlags, openat};
pub(crate) use selection::AssistantSelection;
use sha2::{Digest, Sha256};
#[cfg(any(test, feature = "assistant-signer"))]
pub use signer::{AssistantKey, AssistantSigner};
use sophia_protocol::admin_files::{
    ADMIN_CATALOG_MAX_BYTES, decode_admin_catalog, encode_admin_catalog,
};
use std::{
    fs::File,
    io::{IoSlice, Read, Seek, Write},
    os::fd::AsFd,
    os::unix::fs::{FileExt, MetadataExt},
};

const MAGIC: &[u8; 8] = b"SOPHOP02";
const DEMO_TAG: u8 = 14;
const LIMIT: usize = 64 + MAX_ENROLLED * (ADMIN_CATALOG_MAX_BYTES + 128) + MAX_RETIRED * 41;

fn protected(file: &File) -> io::Result<()> {
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o7777 != 0o600 || meta.nlink() != 1 {
        return Err(denied());
    }
    Ok(())
}

fn send_files(
    socket: &impl AsFd,
    header: &[u8],
    files: &[std::os::fd::BorrowedFd<'_>],
) -> io::Result<()> {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    let mut storage = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
    let mut control = SendAncillaryBuffer::new(&mut storage);
    if !control.push(SendAncillaryMessage::ScmRights(files))
        || sendmsg(
            socket,
            &[IoSlice::new(header)],
            &mut control,
            SendFlags::NOSIGNAL | SendFlags::DONTWAIT,
        )? != header.len()
    {
        return Err(denied());
    }
    Ok(())
}

fn protected_bytes(file: File, limit: u64) -> io::Result<Vec<u8>> {
    protected(&file)?;
    let flags = rustix::fs::fcntl_getfl(&file)?;
    let size = file.metadata()?.len();
    if size > limit || flags.intersects(OFlags::PATH | OFlags::WRONLY | OFlags::RDWR) {
        return Err(denied());
    }
    let mut bytes = vec![0; size as usize];
    file.read_exact_at(&mut bytes, 0)?;
    if file.metadata()?.len() != size {
        return Err(denied());
    }
    Ok(bytes)
}

fn protected_object<T: serde::de::DeserializeOwned>(file: File, limit: u64) -> io::Result<T> {
    let bytes = protected_bytes(file, limit)?;
    // Serde also accepts positional arrays for structs.
    if !bytes.trim_ascii_start().starts_with(b"{") {
        return Err(denied());
    }
    serde_json::from_slice(&bytes).map_err(|_| denied())
}

fn contents(file: &mut File) -> io::Result<Vec<u8>> {
    file.rewind()?;
    let mut bytes = Vec::new();
    file.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(denied());
    }
    Ok(bytes)
}

/// Stable, never reused assignments from the trusted launcher. Neither the
/// login uid nor anything supplied by an operator selects these numbers.
#[derive(Clone, Copy)]
pub struct CheckpointScope {
    pub owner: NonZeroU64,
    pub authority: NonZeroU64,
    pub desktop: Desktop,
}

/// Held only by the trusted launcher, outside the Session sandbox.
pub struct CheckpointCustodian {
    assistant_button: bool,
    scope: CheckpointScope,
    receipt: File,
    policy: File,
    expected: Option<[u8; 32]>,
    keyboard: Option<File>,
    selected: Option<Vec<AssistantSelection>>,
    signers: Vec<AssistantLink>,
    instructions: Option<OwnedFd>,
}

pub(super) fn keyboard_directory(node: &File) -> io::Result<()> {
    if !rustix::fs::fcntl_getfl(node)?.contains(OFlags::PATH) || !node.metadata()?.is_dir() {
        return Err(denied());
    }
    Ok(())
}

fn protected_directory(dir: &File) -> io::Result<std::fs::Metadata> {
    let m = dir.metadata()?;
    if !m.is_dir() || m.uid() != 0 || m.mode() & 0o7777 != 0o700 {
        return Err(denied());
    }
    Ok(m)
}

/// The PAM manager enters its private state directory before exec.
#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
fn installed_state() -> io::Result<File> {
    let root = File::open(".")?;
    protected_directory(&root)?;
    for parent in std::env::current_dir()?.ancestors().skip(1) {
        let m = parent.metadata()?;
        if m.uid() != 0 || m.mode() & 0o022 != 0 {
            return Err(denied());
        }
    }
    Ok(root)
}

fn protected_pair(policy: &File, receipts: &File) -> io::Result<()> {
    let a = protected_directory(policy)?;
    let b = protected_directory(receipts)?;
    if (a.dev(), a.ino()) == (b.dev(), b.ino()) {
        return Err(denied());
    }
    Ok(())
}

impl Desktop {
    fn checkpoint_tag(self) -> u8 {
        match self {
            Self::Disposable => 0,
            Self::Personal => 1,
            #[cfg(feature = "remote-login")]
            Self::RemoteOnly => 2,
        }
    }
}

impl CheckpointScope {
    /// Explicit provisioning only. Never retry a failed resume as creation.
    pub fn create(self, policy: &File, receipts: &File) -> io::Result<(CheckpointCustodian, File)> {
        self.prepare(policy, receipts, true)
    }

    /// Give Session only the returned policy file and the expected digest.
    pub fn resume(self, policy: &File, receipts: &File) -> io::Result<(CheckpointCustodian, File)> {
        self.prepare(policy, receipts, false)
    }

    fn receipt(self, digest: [u8; 32]) -> [u8; 32] {
        Sha256::new()
            .chain_update(b"sophia-operator-receipt-v1")
            .chain_update(self.owner.get().to_le_bytes())
            .chain_update(self.authority.get().to_le_bytes())
            .chain_update([self.desktop.checkpoint_tag()])
            .chain_update(digest)
            .finalize()
            .into()
    }

    fn prepare(
        self,
        policy: &File,
        receipts: &File,
        create: bool,
    ) -> io::Result<(CheckpointCustodian, File)> {
        protected_pair(policy, receipts)?;
        let desktop = match self.desktop {
            Desktop::Personal => "personal",
            Desktop::Disposable => "disposable",
            #[cfg(feature = "remote-login")]
            Desktop::RemoteOnly => "remote",
        };
        let name = format!("{desktop}-{}-{}", self.owner, self.authority);
        let child = |root: &File| -> io::Result<File> {
            if create {
                rustix::fs::mkdirat(root, name.as_str(), Mode::RWXU)?;
                root.sync_all()?;
            }
            Ok(File::from(openat(
                root,
                name.as_str(),
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
                Mode::empty(),
            )?))
        };
        let policy_dir = child(policy)?;
        let receipt_dir = child(receipts)?;
        protected_pair(&policy_dir, &receipt_dir)?;
        let open = |dir: &File, name: &str, flags: OFlags| -> io::Result<File> {
            let file = File::from(openat(
                dir,
                name,
                flags | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
                Mode::RUSR | Mode::WUSR,
            )?);
            protected(&file)?;
            Ok(file)
        };
        let flags = if create {
            OFlags::RDWR | OFlags::CREATE | OFlags::EXCL
        } else {
            OFlags::RDWR
        };
        let receipt = open(&receipt_dir, "receipt", flags)?;
        receipt.try_lock().map_err(|_| denied())?;
        let session = open(&policy_dir, "policy", flags)?;
        // A dup would share Session's file lock and offset.
        let mut policy = open(&policy_dir, "policy", OFlags::RDONLY)?;
        let source = session.metadata()?;
        let check = policy.metadata()?;
        if (source.dev(), source.ino()) != (check.dev(), check.ino()) {
            return Err(denied());
        }
        policy.try_lock().map_err(|_| denied())?;
        let expected = if create {
            policy_dir.sync_all()?;
            receipt_dir.sync_all()?;
            None
        } else {
            let mut stored = [0; 32];
            receipt.read_exact_at(&mut stored, 0)?;
            let digest = Sha256::digest(contents(&mut policy)?).into();
            if receipt.metadata()?.len() != 32 || self.receipt(digest) != stored {
                return Err(denied());
            }
            // A previous policy copy must not work after a crash, even if
            // the policy volume is restored to its last clean snapshot.
            receipt.set_len(0)?;
            receipt.sync_all()?;
            Some(digest)
        };
        policy.unlock()?;
        Ok((
            CheckpointCustodian {
                assistant_button: false,
                scope: self,
                receipt,
                policy,
                expected,
                keyboard: None,
                selected: Some(Vec::new()),
                signers: Vec::new(),
                instructions: None,
            },
            session,
        ))
    }
}

impl CheckpointCustodian {
    /// Read the committed personal enrollment before handing off the file.
    /// This is a ceiling for review, never proof or a decision for this run.
    pub fn restored_policy(
        &mut self,
        principal: Principal,
        source: EnrollmentSource,
    ) -> io::Result<(Policy, u64)> {
        if self.scope.desktop != Desktop::Personal {
            return Err(denied());
        }
        let snapshot = self.restored_snapshot()?;
        let record = snapshot
            .records
            .into_iter()
            .find(|r| r.policy.principal == principal && r.source == source)
            .ok_or_else(denied)?;
        remaining(record.policy.expires_unix)?;
        Ok((record.policy, record.generation))
    }

    fn restored_snapshot(&mut self) -> io::Result<Snapshot> {
        let expected = self.expected.ok_or_else(denied)?;
        protected(&self.policy)?;
        let bytes = contents(&mut self.policy)?;
        Snapshot::decode(self.scope.desktop, &bytes, expected)
    }

    /// A trusted launcher selects a protected keyboard before opening the seat.
    /// Session checks this handle against sysfs and the live roster at startup.
    pub fn with_owner_keyboard(mut self, node: File) -> io::Result<Self> {
        if self.scope.desktop == Desktop::Disposable || self.keyboard.is_some() {
            return Err(denied());
        }
        keyboard_directory(&node)?;
        self.keyboard = Some(node);
        Ok(self)
    }

    /// Launch one trusted Session in a prepared sandbox. Neither protected
    /// directory may be visible there. Stdin is reserved for the handoff.
    pub fn run_session(
        mut self,
        policy: File,
        console: &UnixStream,
        mut command: std::process::Command,
    ) -> io::Result<()> {
        if self.keyboard.is_some() != (self.scope.desktop != Desktop::Disposable) {
            return Err(denied());
        }
        let source = policy.metadata()?;
        let check = self.policy.metadata()?;
        if (source.dev(), source.ino()) != (check.dev(), check.ino()) {
            return Err(denied());
        }
        let (mut parent, child) = UnixStream::pair()?;
        let mut header = [0; 33];
        if let Some(expected) = self.expected {
            header[0] = 1;
            header[1..].copy_from_slice(&expected);
        }
        let mut fds = vec![policy.as_fd(), console.as_fd()];
        if let Some(node) = &self.keyboard {
            header[0] |= 2;
            fds.push(node.as_fd());
        }
        header[0] |= (self.signers.len() as u8) << 2;
        send_files(&parent, &header, &fds)?;
        drop(policy);
        for signer in self.signers.drain(..) {
            signer.send_to(&parent, self.instructions.take())?;
        }
        parent.shutdown(std::net::Shutdown::Write)?;
        command.stdin(OwnedFd::from(child));
        sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut command);
        let mut session = command.spawn()?;
        drop(command);
        // A digest sent before failed cleanup or a crash is not a receipt.
        if !session.wait()?.success() {
            return Err(denied());
        }
        parent.set_nonblocking(true)?;
        let mut digest = [0; 32];
        parent.read_exact(&mut digest)?;
        // The digest must already be queued. A sandbox supervisor can
        // report exit just before its last stdin reference is released.
        // Allow only EOF during that short interval, never another byte.
        parent.set_nonblocking(false)?;
        parent.set_read_timeout(Some(Duration::from_millis(500)))?;
        if parent.read(&mut [0])? != 0 {
            return Err(denied());
        }
        self.commit(digest)
    }

    pub fn expected(&self) -> Option<[u8; 32]> {
        self.expected
    }

    /// Call only after clean Session exit with its close_checkpoint result.
    /// Dropping the custodian without this step leaves recovery disabled.
    pub fn commit(mut self, digest: [u8; 32]) -> io::Result<()> {
        self.policy.try_lock().map_err(|_| denied())?;
        protected(&self.policy)?;
        protected(&self.receipt)?;
        let bytes = contents(&mut self.policy)?;
        if !bytes.starts_with(MAGIC)
            || bytes.get(MAGIC.len()) != Some(&self.scope.desktop.checkpoint_tag())
            || <[u8; 32]>::from(Sha256::digest(bytes)) != digest
        {
            return Err(denied());
        }
        self.receipt.write_all_at(&self.scope.receipt(digest), 0)?;
        self.receipt.sync_all()
    }
}

/// Startup only, on the dedicated channel from CheckpointCustodian.
/// Never accept a handoff over an application or operator connection.
pub struct SessionHandoff {
    disposable: bool,
    signers: Vec<AssistantLink>,
    instructions: Option<OwnedFd>,
    policy: File,
    keyboard: Option<File>,
    expected: Option<[u8; 32]>,
    channel: UnixStream,
    pub(crate) console: UnixStream,
}

impl SessionHandoff {
    pub fn receive(channel: UnixStream) -> io::Result<Self> {
        Self::receive_from(channel, false)
    }

    /// The disposable trial entry only. Its signers belong to no keyboard
    /// owner, and each one goes to its own client through `take_signer`.
    #[cfg(feature = "operator-trial")]
    pub fn receive_disposable(channel: UnixStream) -> io::Result<Self> {
        Self::receive_from(channel, true)
    }

    /// Before `open`, which refuses a disposable handoff with signers left.
    #[cfg(feature = "operator-trial")]
    pub fn take_signer(&mut self, principal: NonZeroU64) -> io::Result<UnixStream> {
        if !self.disposable {
            return Err(denied());
        }
        let index = self.signers.iter().position(|s| s.agent() == principal);
        self.signers.remove(index.ok_or_else(denied)?).into_wire()
    }

    fn receive_from(mut channel: UnixStream, disposable: bool) -> io::Result<Self> {
        rustix::io::fcntl_setfd(&channel, rustix::io::FdFlags::CLOEXEC)?;
        channel.set_nonblocking(true)?;
        let mut header = [0; 33];
        let mut rights = sophia_linux_peer::receive_rights(channel.as_fd(), &mut header)?;
        let has_keyboard = header[0] & 2 != 0;
        let count = usize::from(header[0] >> 2);
        if rights.bytes != header.len()
            || rights.count != 2 + usize::from(has_keyboard)
            || count > MAX_ENROLLED
            || (count != 0 && !has_keyboard && !disposable)
            || (disposable && has_keyboard)
        {
            return Err(denied());
        }
        let expected = match header[0] & 1 {
            0 if header[1..] == [0; 32] => None,
            1 => Some(header[1..].try_into().map_err(|_| denied())?),
            _ => return Err(denied()),
        };
        let keyboard = rights.descriptors[2].take().map(File::from);
        if let Some(node) = &keyboard {
            keyboard_directory(node)?;
        }
        let (signers, instructions) = links::receive(&channel, count)?;
        if channel.read(&mut [0])? != 0 || (disposable && instructions.is_some()) {
            return Err(denied());
        }
        Ok(Self {
            disposable,
            signers,
            instructions,
            keyboard,
            policy: File::from(rights.descriptors[0].take().ok_or_else(denied)?),
            console: UnixStream::from(rights.descriptors[1].take().ok_or_else(denied)?),
            expected,
            channel,
        })
    }

    pub fn resumed(&self) -> bool {
        self.expected.is_some()
    }

    pub fn open(
        self,
        desktop: Desktop,
        launches: &LaunchCoordinator,
    ) -> io::Result<AuthenticatedSeat> {
        if !matches!(desktop, Desktop::Disposable | Desktop::Personal)
            || self.instructions.is_some()
            || self.keyboard.is_some() != (desktop == Desktop::Personal)
            || (self.disposable && (desktop != Desktop::Disposable || !self.signers.is_empty()))
        {
            return Err(denied());
        }
        let mut seat =
            AuthenticatedSeat::open_checkpoint(desktop, launches, self.policy, self.expected)?;
        seat.bind_owner(self.console)?;
        seat.signers = self.signers;
        seat.owner_keyboard_node = self.keyboard;
        seat.return_receipt = Some(self.channel);
        Ok(seat)
    }
}

impl AuthenticatedSeat {
    pub(crate) fn finish_session(mut self) -> io::Result<()> {
        if let Some(mut channel) = self.return_receipt.take() {
            channel.write_all(&self.close_checkpoint()?)
        } else if self.checkpoint.is_some() {
            Err(denied())
        } else {
            Ok(())
        }
    }

    /// Startup only. The trusted launcher keeps the directory and the
    /// last successful receipt outside this user's control. Never infer
    /// the expected digest from the file being checked. None means a new,
    /// empty file. Do not reuse a receipt for a changed owner or policy.
    pub fn open_checkpoint(
        desktop: Desktop,
        launches: &LaunchCoordinator,
        mut file: File,
        expected: Option<[u8; 32]>,
    ) -> io::Result<Self> {
        protected(&file)?;
        rustix::io::fcntl_setfd(&file, rustix::io::FdFlags::CLOEXEC)?;
        file.try_lock().map_err(|_| denied())?;
        if rustix::fs::fcntl_getfl(&file)?.contains(rustix::fs::OFlags::APPEND) {
            return Err(denied());
        }
        let bytes = contents(&mut file)?;
        let mut seat = Self::new(desktop, launches)?;
        match expected {
            Some(digest) => {
                let snapshot = Snapshot::decode(desktop, &bytes, digest)?;
                seat.last = snapshot.last;
                seat.retired = snapshot.retired;
                seat.records = snapshot.records;
            }
            None if bytes.is_empty() => (),
            _ => return Err(denied()),
        }
        file.write_all_at(&[0], 0)?;
        file.sync_all()?;
        seat.checkpoint = Some(file);
        Ok(seat)
    }

    /// Clean shutdown only. No I/O on the live owner loop. The launcher
    /// must retain the returned receipt before acknowledging persistence.
    pub fn close_checkpoint(mut self) -> io::Result<[u8; 32]> {
        self.interrupt();
        let file = self.checkpoint.take().ok_or_else(denied)?;
        let snapshot = Snapshot {
            last: self.last,
            retired: std::mem::take(&mut self.retired),
            records: std::mem::take(&mut self.records),
        };
        snapshot.write(self.grants.desktop, &file)
    }
}

impl Snapshot {
    fn write(&self, desktop: Desktop, file: &File) -> io::Result<[u8; 32]> {
        let bytes = self.encode(desktop)?;
        // Keep byte zero invalid until the entire new body is durable.
        file.write_all_at(&bytes[1..], 1)?;
        file.set_len(bytes.len() as u64)?;
        file.sync_all()?;
        file.write_all_at(&bytes[..1], 0)?;
        file.sync_all()?;
        Ok(Sha256::digest(&bytes).into())
    }

    fn encode(&self, desktop: Desktop) -> io::Result<Vec<u8>> {
        let mut out = MAGIC.to_vec();
        out.push(desktop.checkpoint_tag());
        out.extend(self.last.to_le_bytes());
        out.extend((self.retired.len() as u16).to_le_bytes());
        for &(key, id) in &self.retired {
            principal_to(&mut out, id);
            out.extend(key);
        }
        out.push(self.records.len() as u8);
        for r in &self.records {
            encode_record(&mut out, &r.policy, r.source, r.generation)?;
        }
        if out.len() > LIMIT {
            return Err(denied());
        }
        Ok(out)
    }
}

fn encode_record(
    out: &mut Vec<u8>,
    p: &Policy,
    source: EnrollmentSource,
    generation: u64,
) -> io::Result<()> {
    principal_to(out, p.principal);
    out.extend(p.key);
    match source {
        EnrollmentSource::Launch {
            principal,
            namespace,
            audience,
        } => {
            out.push(1);
            for value in [principal, namespace, audience] {
                out.extend(value.to_le_bytes());
            }
        }
        EnrollmentSource::Ssh(host) => {
            out.push(2);
            out.extend(host);
        }
    }
    out.extend(generation.to_le_bytes());
    out.extend(p.expires_unix.to_le_bytes());
    out.push(match (p.profile, p.window_access, p.desktop_access) {
        (OperatorProfile::Isolated, Some(WindowAccess::CopyFromWindow), None) => 12,
        (OperatorProfile::Isolated, Some(WindowAccess::PasteToWindow), None) => 13,
        (OperatorProfile::Isolated, Some(WindowAccess::Input), None) => 4,
        (OperatorProfile::Isolated, Some(WindowAccess::ReadToggle), None) => 5,
        (OperatorProfile::Isolated, Some(WindowAccess::ActivateToggle), None) => 6,
        (OperatorProfile::Isolated, Some(WindowAccess::Demo(_)), None) => DEMO_TAG,
        (OperatorProfile::Isolated, None, None) => 1,
        (OperatorProfile::Assistant, None, None) => 2,
        (OperatorProfile::Operator, None, None) => 3,
        (OperatorProfile::Operator, None, Some(DesktopAccess::Input)) => 7,
        (OperatorProfile::Operator, None, Some(DesktopAccess::Frames)) => 8,
        (OperatorProfile::Operator, None, Some(DesktopAccess::InputAndFrames)) => 9,
        (OperatorProfile::Operator, None, Some(DesktopAccess::LaunchWitness)) => 10,
        (OperatorProfile::Operator, None, Some(DesktopAccess::Capture)) => 11,
        _ => return Err(denied()),
    });
    if let Some(WindowAccess::Demo(steps)) = p.window_access {
        out.extend(steps.encode());
    }
    out.push(u8::from(
        p.consent == AssistantConsent::AlwaysAllowWhileUnlocked,
    ));
    out.extend(p.inspection.map_or(0, NonZeroU64::get).to_le_bytes());
    let catalog = encode_admin_catalog(&p.commands).map_err(|_| denied())?;
    out.extend((catalog.len() as u32).to_le_bytes());
    out.extend(catalog);
    Ok(())
}

fn decode_record(bytes: &mut &[u8]) -> io::Result<(Policy, EnrollmentSource, u64)> {
    let principal = principal_from(bytes)?;
    let key = read(bytes)?;
    let source = match read(bytes)? {
        [1] => EnrollmentSource::Launch {
            principal: u64::from_le_bytes(read(bytes)?),
            namespace: u64::from_le_bytes(read(bytes)?),
            audience: u64::from_le_bytes(read(bytes)?),
        },
        [2] => EnrollmentSource::Ssh(read(bytes)?),
        _ => return Err(denied()),
    };
    let generation = u64::from_le_bytes(read(bytes)?);
    let expires_unix = u64::from_le_bytes(read(bytes)?);
    let window = |access| (OperatorProfile::Isolated, Some(access), None);
    let desktop = |access| (OperatorProfile::Operator, None, Some(access));
    let (profile, window_access, desktop_access) = match read(bytes)? {
        [1] => (OperatorProfile::Isolated, None, None),
        [2] => (OperatorProfile::Assistant, None, None),
        [3] => (OperatorProfile::Operator, None, None),
        [12] => window(WindowAccess::CopyFromWindow),
        [13] => window(WindowAccess::PasteToWindow),
        [DEMO_TAG] => window(WindowAccess::Demo(
            DemoSteps::decode(read(bytes)?).ok_or_else(denied)?,
        )),
        [4] => window(WindowAccess::Input),
        [5] => window(WindowAccess::ReadToggle),
        [6] => window(WindowAccess::ActivateToggle),
        [7] => desktop(DesktopAccess::Input),
        [8] => desktop(DesktopAccess::Frames),
        [9] => desktop(DesktopAccess::InputAndFrames),
        [10] => desktop(DesktopAccess::LaunchWitness),
        [11] => desktop(DesktopAccess::Capture),
        _ => return Err(denied()),
    };
    let consent = match read(bytes)? {
        [0] => AssistantConsent::AskEveryTime,
        [1] => AssistantConsent::AlwaysAllowWhileUnlocked,
        _ => return Err(denied()),
    };
    let inspection = NonZeroU64::new(u64::from_le_bytes(read(bytes)?));
    let len = u32::from_le_bytes(read(bytes)?) as usize;
    let (encoded, rest) = bytes.split_at_checked(len).ok_or_else(denied)?;
    *bytes = rest;
    let commands = decode_admin_catalog(encoded).map_err(|_| denied())?;
    let policy = Policy {
        window_access,
        desktop_access,
        principal,
        key,
        expires_unix,
        profile,
        consent,
        commands,
        inspection,
    };
    Ok((policy, source, generation))
}

struct Snapshot {
    last: u64,
    retired: Vec<([u8; 32], Principal)>,
    records: Vec<Record>,
}

impl Snapshot {
    fn decode(kind: Desktop, mut bytes: &[u8], digest: [u8; 32]) -> io::Result<Self> {
        if <[u8; 32]>::from(Sha256::digest(bytes)) != digest
            || read::<8>(&mut bytes)? != *MAGIC
            || read::<1>(&mut bytes)? != [kind.checkpoint_tag()]
        {
            return Err(denied());
        }
        let last = u64::from_le_bytes(read(&mut bytes)?);
        let retired = usize::from(u16::from_le_bytes(read(&mut bytes)?));
        if retired > MAX_RETIRED {
            return Err(denied());
        }
        let mut retired_keys = Vec::with_capacity(retired);
        for _ in 0..retired {
            let id = principal_from(&mut bytes)?;
            let key = read(&mut bytes)?;
            if key == [0; 32] || retired_keys.iter().any(|(k, _)| *k == key) {
                return Err(denied());
            }
            retired_keys.push((key, id));
        }
        let count = usize::from(read::<1>(&mut bytes)?[0]);
        if count > MAX_ENROLLED || count + retired > MAX_RETIRED {
            return Err(denied());
        }
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let (policy, source, generation) = decode_record(&mut bytes)?;
            let Policy {
                principal,
                key,
                expires_unix,
                ..
            } = policy;
            if generation == 0
                || !source.available_to(principal, &records)
                || generation > last
                || key == [0; 32]
                || retired_keys.iter().any(|(k, _)| *k == key)
                || records.iter().any(|r| {
                    r.generation == generation
                        || r.policy.key == key
                        || r.policy.principal == principal
                })
            {
                return Err(denied());
            }
            if !policy.eligible(kind) {
                return Err(denied());
            }
            let now = Instant::now();
            let expires = now
                .checked_add(remaining(expires_unix).unwrap_or_default())
                .ok_or_else(denied)?;
            records.push(Record {
                policy,
                source,
                generation,
                expires,
            });
        }
        if !bytes.is_empty() {
            return Err(denied());
        }
        Ok(Self {
            last,
            retired: retired_keys,
            records,
        })
    }
}

fn read<const N: usize>(bytes: &mut &[u8]) -> io::Result<[u8; N]> {
    let mut v = [0; N];
    bytes.read_exact(&mut v)?;
    Ok(v)
}

fn principal_to(out: &mut Vec<u8>, principal: Principal) {
    let (kind, id) = match principal {
        Principal::HumanDevice(id) => (1u8, id),
        Principal::ConfinedAgent(id) => (2u8, id),
    };
    out.push(kind);
    out.extend(id.get().to_le_bytes());
}

fn principal_from(bytes: &mut &[u8]) -> io::Result<Principal> {
    let [kind] = read(bytes)?;
    let id = NonZeroU64::new(u64::from_le_bytes(read(bytes)?)).ok_or_else(denied)?;
    match kind {
        1 => Ok(Principal::HumanDevice(id)),
        2 => Ok(Principal::ConfinedAgent(id)),
        _ => Err(denied()),
    }
}
