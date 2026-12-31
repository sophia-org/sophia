//! The lock owner keeps one endpoint directory across renderer replacements.
//! Its second socket is created only after authenticated image negotiation.
use super::{Error, ProtectedProcess, failed};
use crate::lock_files::LockFileTransport;
use crate::supervisor::{
    LaunchChannel, ProcessLaunchSpec, ProtectionBackendKind, ProtectionDomainRole,
    ProtectionDomainSpec, ProtectionPath, SupervisedProcessKind,
};
use rustix::fs::{Mode, OFlags};
use std::collections::BTreeSet;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;

const ENDPOINTS: &str = "/endpoints";
const CONFIG: &str = "/lock.kdl";

impl ProtectionDomainSpec {
    pub fn linux_lock(transport: &LockFileTransport, config: Option<&Path>) -> Result<Self, Error> {
        let socket = transport.socket_path();
        let directory = socket
            .parent()
            .ok_or_else(|| failed("missing lock directory"))?;
        if socket.file_name() != Some("lock.sock".as_ref()) {
            return Err(failed("unexpected lock endpoint"));
        }
        let (domain, _) = pin(directory, config)?;
        let bound = transport.bound_socket_identity().map_err(failed)?;
        if !matches!(domain.backend, ProtectionBackendKind::LinuxLockProvider { socket, .. } if socket == bound)
        {
            return Err(failed("lock listener changed after bind"));
        }
        Ok(domain)
    }
}

fn pin(
    directory: &Path,
    config: Option<&Path>,
) -> Result<(ProtectionDomainSpec, sophia_linux_peer::SingleProcess), Error> {
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let dir = File::from(
        rustix::fs::open(directory, flags | OFlags::DIRECTORY, Mode::empty()).map_err(failed)?,
    );
    let socket =
        File::from(rustix::fs::openat(&dir, "lock.sock", flags, Mode::empty()).map_err(failed)?);
    let uid = rustix::process::geteuid().as_raw();
    let d = dir.metadata().map_err(failed)?;
    let s = socket.metadata().map_err(failed)?;
    if d.uid() != uid
        || d.mode() & 0o777 != 0o700
        || !s.file_type().is_socket()
        || s.uid() != uid
        || s.mode() & 0o777 != 0o600
    {
        return Err(failed("expected private lock endpoints"));
    }
    let mut config_pin = None;
    let mut identity = None;
    if let Some(path) = config {
        let file = File::from(rustix::fs::open(path, flags, Mode::empty()).map_err(failed)?);
        let m = file.metadata().map_err(failed)?;
        if !m.is_file() || (m.uid() != 0 && m.uid() != uid) || m.mode() & 0o022 != 0 {
            return Err(failed("expected a trusted lock config file"));
        }
        identity = Some((m.dev(), m.ino()));
        config_pin = Some(file);
    }
    let mut domain = ProtectionDomainSpec::new(
        ProtectionBackendKind::LinuxLockProvider {
            directory: (d.dev(), d.ino()),
            socket: (s.dev(), s.ino()),
            config: identity,
        },
        BTreeSet::from([ProtectionDomainRole::LockProvider]),
    )
    .path(ProtectionPath::read_only_at(directory, ENDPOINTS))
    .map_err(failed)?;
    if let Some(path) = config {
        domain = domain
            .path(ProtectionPath::read_only_at(path, CONFIG))
            .map_err(failed)?;
    }
    Ok((
        domain,
        sophia_linux_peer::SingleProcess::LockProvider {
            directory: dir,
            socket,
            config: config_pin,
        },
    ))
}

pub(in crate::supervisor::protection) fn lock(
    process: SupervisedProcessKind,
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    channel: Option<LaunchChannel>,
    extra: bool,
) -> Result<ProtectedProcess, Error> {
    let channel = channel.ok_or_else(|| failed("lock requires a launch channel"))?;
    let program = Path::new(&launch.program);
    if extra
        || channel.companion_count() != 0
        || process != SupervisedProcessKind::LockProvider
        || !program.is_absolute()
    {
        return Err(failed("unexpected lock launch"));
    }
    let ProtectionBackendKind::LinuxLockProvider { config, .. } = domain.backend else {
        return Err(failed("expected a lock domain"));
    };
    let (directory, config) = match (domain.paths(), config) {
        ([dir], None) => (&dir.source, None),
        ([dir, file], Some(_)) => (&dir.source, Some(file.source.as_path())),
        _ => return Err(failed("unexpected lock paths")),
    };
    let (expected, profile) = pin(directory, config)?;
    if *launch
        != ProcessLaunchSpec::new(program)
            .process_group()
            .protection_domain(expected)
    {
        return Err(failed("lock endpoint, config or launch policy changed"));
    }
    let mut command = super::command(&profile);
    command
        .env(crate::SOPHIA_LOCK_9P_SOCKET_ENV, "/endpoints/lock.sock")
        .env(
            super::LAUNCH_AUTH_FD_ENV,
            channel.child.as_raw_fd().to_string(),
        );
    if config.is_some() {
        command.env("SOPHIA_LOCK_CONFIG", CONFIG);
    }
    let reservation = channel.reservation();
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut command, channel.child.into(), None)
        .map_err(failed)?;
    super::start(program, command, domain, profile, Some(reservation))
}
