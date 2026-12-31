//! The broker must connect from its own PID. Grant the listener inode at a
//! fixed name and leave admission to the existing protected 9P endpoint.
use super::{Error, ProtectedProcess, failed};
use crate::broker_files::{BrokerFileListener, SOPHIA_BROKER_9P_SOCKET_ENV};
use crate::supervisor::{
    ProcessLaunchSpec, ProtectionBackendKind, ProtectionDomainRole, ProtectionDomainSpec,
    ProtectionPath, SupervisedProcessKind,
};
use rustix::fs::{Mode, OFlags};
use std::collections::BTreeSet;
use std::fs::File;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;

const SOCKET: &str = "/broker.sock";

impl ProtectionDomainSpec {
    pub fn linux_metadata_broker(listener: &BrokerFileListener) -> Result<Self, Error> {
        let path = listener.socket_path();
        let metadata = path.symlink_metadata().map_err(failed)?;
        Self::broker_domain(path, &metadata)
    }

    fn broker_domain(path: &Path, metadata: &std::fs::Metadata) -> Result<Self, Error> {
        if !metadata.file_type().is_socket()
            || metadata.uid() != rustix::process::geteuid().as_raw()
            || metadata.mode() & 0o777 != 0o600
        {
            return Err(failed("expected a private broker socket"));
        }
        Self::new(
            ProtectionBackendKind::LinuxMetadataBroker {
                device: metadata.dev(),
                inode: metadata.ino(),
            },
            BTreeSet::from([ProtectionDomainRole::MetadataBroker]),
        )
        .path(ProtectionPath::read_only_at(path, SOCKET))
        .map_err(failed)
    }
}

pub(in crate::supervisor::protection) fn broker(
    process: SupervisedProcessKind,
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    extra: bool,
) -> Result<ProtectedProcess, Error> {
    let program = Path::new(&launch.program);
    let [socket] = domain.paths() else {
        return Err(failed("expected one broker socket"));
    };
    if extra || process != SupervisedProcessKind::MetadataBroker || !program.is_absolute() {
        return Err(failed("unexpected broker launch"));
    }
    let pin = File::from(
        rustix::fs::open(
            &socket.source,
            OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(failed)?,
    );
    let expected =
        ProtectionDomainSpec::broker_domain(&socket.source, &pin.metadata().map_err(failed)?)?;
    if *launch
        != ProcessLaunchSpec::new(program)
            .process_group()
            .protection_domain(expected)
    {
        return Err(failed("broker socket or launch policy changed"));
    }
    let profile = sophia_linux_peer::SingleProcess::MetadataBroker(pin);
    let mut command = super::command(&profile);
    command
        .env(SOPHIA_BROKER_9P_SOCKET_ENV, SOCKET)
        .env("SOPHIA_BROKER_DEFAULT_DISCLOSURE", "class-only");
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut command);
    super::start(program, command, domain, profile, None)
}
