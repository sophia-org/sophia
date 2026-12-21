//! Clean handoff between Sessions. The trusted launcher supplies both the
//! exclusive, preopened policy file and an independent expected digest.
//! Consume the previous checkpoint durably *before* using any permission.
//! A crash during ownership disables restoration until trusted recovery.
use super::*;
use rustix::fs::{Mode, OFlags, openat};
use sha2::{Digest, Sha256};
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
const LIMIT: usize = 64 + MAX_ENROLLED * (ADMIN_CATALOG_MAX_BYTES + 128) + MAX_RETIRED * 41;

fn protected(file: &File) -> io::Result<()> {
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o7777 != 0o600 || meta.nlink() != 1 {
        return Err(denied());
    }
    Ok(())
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

/// Held only by the trusted launcher. The two directory handles must be
/// independently protected and dedicated to this owner, desktop and policy.
pub struct CheckpointCustodian {
    receipt: File,
    policy: File,
    expected: Option<[u8; 32]>,
    keyboard: Option<File>,
}

fn keyboard_directory(node: &File) -> io::Result<()> {
    if !rustix::fs::fcntl_getfl(node)?.contains(OFlags::PATH) || !node.metadata()?.is_dir() {
        return Err(denied());
    }
    Ok(())
}

impl CheckpointCustodian {
    /// Explicit provisioning only. Never retry a failed resume as creation.
    pub fn create(policy: &File, receipts: &File) -> io::Result<(Self, File)> {
        Self::prepare(policy, receipts, true)
    }

    /// Give Session only the returned policy file and the expected digest.
    pub fn resume(policy: &File, receipts: &File) -> io::Result<(Self, File)> {
        Self::prepare(policy, receipts, false)
    }

    fn prepare(policy_dir: &File, receipt_dir: &File, create: bool) -> io::Result<(Self, File)> {
        let a = policy_dir.metadata()?;
        let b = receipt_dir.metadata()?;
        if (a.dev(), a.ino()) == (b.dev(), b.ino())
            || [&a, &b]
                .iter()
                .any(|m| !m.is_dir() || m.uid() != 0 || m.mode() & 0o7777 != 0o700)
        {
            return Err(denied());
        }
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
        let receipt = open(receipt_dir, "receipt", flags)?;
        receipt.try_lock().map_err(|_| denied())?;
        let session = open(policy_dir, "policy", flags)?;
        // A dup would share Session's file lock and offset.
        let mut policy = open(policy_dir, "policy", OFlags::RDONLY)?;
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
            let mut digest = [0; 32];
            receipt.read_exact_at(&mut digest, 0)?;
            if receipt.metadata()?.len() != 32
                || <[u8; 32]>::from(Sha256::digest(contents(&mut policy)?)) != digest
            {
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
            Self {
                receipt,
                policy,
                expected,
                keyboard: None,
            },
            session,
        ))
    }

    /// A trusted launcher selects a protected keyboard before opening the seat.
    /// Session checks this handle against sysfs and the live roster at startup.
    pub fn with_owner_keyboard(mut self, node: File) -> io::Result<Self> {
        if self.keyboard.is_some() {
            return Err(denied());
        }
        keyboard_directory(&node)?;
        self.keyboard = Some(node);
        Ok(self)
    }

    /// Launch one trusted Session in a prepared sandbox. Neither protected
    /// directory may be visible there. Stdin is reserved for the handoff.
    pub fn run_session(
        self,
        policy: File,
        console: &UnixStream,
        mut command: std::process::Command,
    ) -> io::Result<()> {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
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
        let mut storage = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(3))];
        let mut control = SendAncillaryBuffer::new(&mut storage);
        if !control.push(SendAncillaryMessage::ScmRights(&fds))
            || sendmsg(
                &parent,
                &[IoSlice::new(&header)],
                &mut control,
                SendFlags::NOSIGNAL,
            )? != header.len()
        {
            return Err(denied());
        }
        drop(policy);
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
        if !bytes.starts_with(MAGIC) || <[u8; 32]>::from(Sha256::digest(bytes)) != digest {
            return Err(denied());
        }
        self.receipt.write_all_at(&digest, 0)?;
        self.receipt.sync_all()
    }
}

/// Startup only, on the dedicated channel from CheckpointCustodian.
/// Never accept a handoff over an application or operator connection.
pub struct SessionHandoff {
    policy: File,
    keyboard: Option<File>,
    expected: Option<[u8; 32]>,
    channel: UnixStream,
    pub(crate) console: UnixStream,
}

impl SessionHandoff {
    pub fn receive(mut channel: UnixStream) -> io::Result<Self> {
        rustix::io::fcntl_setfd(&channel, rustix::io::FdFlags::CLOEXEC)?;
        channel.set_nonblocking(true)?;
        let mut header = [0; 33];
        let mut rights = sophia_linux_peer::receive_rights(channel.as_fd(), &mut header)?;
        let has_keyboard = header[0] & 2 != 0;
        if rights.bytes != header.len()
            || rights.count != 2 + usize::from(has_keyboard)
            || channel.read(&mut [0])? != 0
        {
            return Err(denied());
        }
        let expected = match header[0] & !2 {
            0 if header[1..] == [0; 32] => None,
            1 => Some(header[1..].try_into().map_err(|_| denied())?),
            _ => return Err(denied()),
        };
        let keyboard = rights.descriptors[2].take().map(File::from);
        if let Some(node) = &keyboard {
            keyboard_directory(node)?;
        }
        Ok(Self {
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
        if self.keyboard.is_some() && desktop != Desktop::Personal {
            return Err(denied());
        }
        let mut seat =
            AuthenticatedSeat::open_checkpoint(desktop, launches, self.policy, self.expected)?;
        seat.bind_owner(self.console)?;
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
            Some(digest) if <[u8; 32]>::from(Sha256::digest(&bytes)) == digest => {
                seat.restore(&bytes)?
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
        let bytes = self.snapshot()?;
        // Keep byte zero invalid until the entire new body is durable.
        file.write_all_at(&bytes[1..], 1)?;
        file.set_len(bytes.len() as u64)?;
        file.sync_all()?;
        file.write_all_at(&bytes[..1], 0)?;
        file.sync_all()?;
        Ok(Sha256::digest(&bytes).into())
    }

    fn snapshot(&self) -> io::Result<Vec<u8>> {
        let mut out = MAGIC.to_vec();
        out.push(u8::from(self.grants.desktop == Desktop::Personal));
        out.extend(self.last.to_le_bytes());
        out.extend((self.retired.len() as u16).to_le_bytes());
        for &(key, id) in &self.retired {
            principal_to(&mut out, id);
            out.extend(key);
        }
        out.push(self.records.len() as u8);
        for r in &self.records {
            let p = &r.policy;
            principal_to(&mut out, p.principal);
            out.extend(p.key);
            match r.source {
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
            out.extend(r.generation.to_le_bytes());
            out.extend(p.expires_unix.to_le_bytes());
            out.push(match (p.profile, p.window_access, p.desktop_access) {
                (OperatorProfile::Isolated, Some(WindowAccess::Input), None) => 4,
                (OperatorProfile::Isolated, Some(WindowAccess::ReadToggle), None) => 5,
                (OperatorProfile::Isolated, Some(WindowAccess::ActivateToggle), None) => 6,
                (OperatorProfile::Isolated, None, None) => 1,
                (OperatorProfile::Assistant, None, None) => 2,
                (OperatorProfile::Operator, None, None) => 3,
                (OperatorProfile::Operator, None, Some(DesktopAccess::Input)) => 7,
                (OperatorProfile::Operator, None, Some(DesktopAccess::Frames)) => 8,
                (OperatorProfile::Operator, None, Some(DesktopAccess::InputAndFrames)) => 9,
                (OperatorProfile::Operator, None, Some(DesktopAccess::LaunchWitness)) => 10,
                _ => return Err(denied()),
            });
            out.push(u8::from(
                p.consent == AssistantConsent::AlwaysAllowWhileUnlocked,
            ));
            out.extend(p.inspection.map_or(0, NonZeroU64::get).to_le_bytes());
            let catalog = encode_admin_catalog(&p.commands).map_err(|_| denied())?;
            out.extend((catalog.len() as u32).to_le_bytes());
            out.extend(catalog);
        }
        if out.len() > LIMIT {
            return Err(denied());
        }
        Ok(out)
    }

    fn restore(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        if read::<8>(&mut bytes)? != *MAGIC
            || read::<1>(&mut bytes)? != [u8::from(self.grants.desktop == Desktop::Personal)]
        {
            return Err(denied());
        }
        self.last = u64::from_le_bytes(read(&mut bytes)?);
        let retired = usize::from(u16::from_le_bytes(read(&mut bytes)?));
        if retired > MAX_RETIRED {
            return Err(denied());
        }
        for _ in 0..retired {
            let id = principal_from(&mut bytes)?;
            let key = read(&mut bytes)?;
            if key == [0; 32] || self.retired.iter().any(|(k, _)| *k == key) {
                return Err(denied());
            }
            self.retired.push((key, id));
        }
        let count = usize::from(read::<1>(&mut bytes)?[0]);
        if count > MAX_ENROLLED || count + retired > MAX_RETIRED {
            return Err(denied());
        }
        for _ in 0..count {
            let principal = principal_from(&mut bytes)?;
            let key = read(&mut bytes)?;
            let source = match read(&mut bytes)? {
                [1] => EnrollmentSource::Launch {
                    principal: u64::from_le_bytes(read(&mut bytes)?),
                    namespace: u64::from_le_bytes(read(&mut bytes)?),
                    audience: u64::from_le_bytes(read(&mut bytes)?),
                },
                [2] => EnrollmentSource::Ssh(read(&mut bytes)?),
                _ => return Err(denied()),
            };
            let generation = u64::from_le_bytes(read(&mut bytes)?);
            let expires_unix = u64::from_le_bytes(read(&mut bytes)?);
            let window = |access| (OperatorProfile::Isolated, Some(access), None);
            let desktop = |access| (OperatorProfile::Operator, None, Some(access));
            let (profile, window_access, desktop_access) = match read(&mut bytes)? {
                [1] => (OperatorProfile::Isolated, None, None),
                [2] => (OperatorProfile::Assistant, None, None),
                [3] => (OperatorProfile::Operator, None, None),
                [4] => window(WindowAccess::Input),
                [5] => window(WindowAccess::ReadToggle),
                [6] => window(WindowAccess::ActivateToggle),
                [7] => desktop(DesktopAccess::Input),
                [8] => desktop(DesktopAccess::Frames),
                [9] => desktop(DesktopAccess::InputAndFrames),
                [10] => desktop(DesktopAccess::LaunchWitness),
                _ => return Err(denied()),
            };
            let consent = match read(&mut bytes)? {
                [0] => AssistantConsent::AskEveryTime,
                [1] => AssistantConsent::AlwaysAllowWhileUnlocked,
                _ => return Err(denied()),
            };
            let inspection = NonZeroU64::new(u64::from_le_bytes(read(&mut bytes)?));
            let len = u32::from_le_bytes(read(&mut bytes)?) as usize;
            let (encoded, rest) = bytes.split_at_checked(len).ok_or_else(denied)?;
            bytes = rest;
            let commands = decode_admin_catalog(encoded).map_err(|_| denied())?;
            if generation == 0
                || !self.accepts_source(principal, source)
                || generation > self.last
                || key == [0; 32]
                || self.retired.iter().any(|(k, _)| *k == key)
                || self.records.iter().any(|r| {
                    r.generation == generation
                        || r.policy.key == key
                        || r.policy.principal == principal
                })
            {
                return Err(denied());
            }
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
            if !policy.eligible(self.grants.desktop) {
                return Err(denied());
            }
            let now = Instant::now();
            let expires = now
                .checked_add(remaining(expires_unix).unwrap_or_default())
                .ok_or_else(denied)?;
            self.records.push(Record {
                policy,
                source,
                generation,
                expires,
            });
        }
        if !bytes.is_empty() {
            return Err(denied());
        }
        Ok(())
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
