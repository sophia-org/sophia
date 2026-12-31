//! Roles that connect from their own PID. Pin only the selected listener and
//! leave admission to the existing protected 9P endpoint.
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

#[derive(Clone, Copy)]
enum Endpoint {
    Broker,
    #[cfg(feature = "experimental-linux-output")]
    Output,
}

impl Endpoint {
    fn name(self) -> &'static str {
        match self {
            Self::Broker => "broker",
            #[cfg(feature = "experimental-linux-output")]
            Self::Output => "output",
        }
    }

    fn domain(
        self,
        path: &Path,
        metadata: &std::fs::Metadata,
    ) -> Result<ProtectionDomainSpec, Error> {
        if !metadata.file_type().is_socket()
            || metadata.uid() != rustix::process::geteuid().as_raw()
            || metadata.mode() & 0o777 != 0o600
        {
            return Err(failed("expected a private role socket"));
        }
        let device = metadata.dev();
        let inode = metadata.ino();
        let (backend, role, socket) = match self {
            Self::Broker => (
                ProtectionBackendKind::LinuxMetadataBroker { device, inode },
                ProtectionDomainRole::MetadataBroker,
                "/broker.sock",
            ),
            #[cfg(feature = "experimental-linux-output")]
            Self::Output => (
                ProtectionBackendKind::LinuxOutputAuthority { device, inode },
                ProtectionDomainRole::OutputAuthority,
                "/output.sock",
            ),
        };
        ProtectionDomainSpec::new(backend, BTreeSet::from([role]))
            .path(ProtectionPath::read_only_at(path, socket))
            .map_err(failed)
    }

    fn pin(self, domain: &ProtectionDomainSpec) -> Result<File, Error> {
        let [socket] = domain.paths() else {
            return Err(failed(format!("expected one {} socket", self.name())));
        };
        let pin = File::from(
            rustix::fs::open(
                &socket.source,
                OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(failed)?,
        );
        if self.domain(&socket.source, &pin.metadata().map_err(failed)?)? != *domain {
            return Err(failed(format!(
                "{} socket or launch policy changed",
                self.name()
            )));
        }
        Ok(pin)
    }
}

impl ProtectionDomainSpec {
    pub fn linux_metadata_broker(listener: &BrokerFileListener) -> Result<Self, Error> {
        let path = listener.socket_path();
        Endpoint::Broker.domain(path, &path.symlink_metadata().map_err(failed)?)
    }

    #[cfg(feature = "experimental-linux-output")]
    pub fn linux_output(transport: &crate::OutputFileTransport) -> Result<Self, Error> {
        let path = transport.socket_path();
        Endpoint::Output.domain(path, &path.symlink_metadata().map_err(failed)?)
    }
}

pub(in crate::supervisor::protection) fn broker(
    process: SupervisedProcessKind,
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    extra: bool,
) -> Result<ProtectedProcess, Error> {
    let program = Path::new(&launch.program);
    if extra || process != SupervisedProcessKind::MetadataBroker || !program.is_absolute() {
        return Err(failed("unexpected broker launch"));
    }
    if *launch
        != ProcessLaunchSpec::new(program)
            .process_group()
            .protection_domain(domain.clone())
    {
        return Err(failed("broker socket or launch policy changed"));
    }
    let profile = sophia_linux_peer::SingleProcess::MetadataBroker(Endpoint::Broker.pin(domain)?);
    let mut command = super::command(&profile);
    command
        .env(SOPHIA_BROKER_9P_SOCKET_ENV, "/broker.sock")
        .env("SOPHIA_BROKER_DEFAULT_DISCLOSURE", "class-only");
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut command);
    super::start(program, command, domain, profile, None)
}

#[cfg(feature = "experimental-linux-output")]
pub(in crate::supervisor::protection) fn output(
    process: SupervisedProcessKind,
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    channel: Option<crate::supervisor::LaunchChannel>,
    extra: bool,
) -> Result<ProtectedProcess, Error> {
    use std::os::fd::AsRawFd;
    let channel = channel.ok_or_else(|| failed("output requires a launch channel"))?;
    let program = Path::new(&launch.program);
    let mut expected = ProcessLaunchSpec::new(program)
        .process_group()
        .protection_domain(domain.clone());
    // Arguments are the operator's output layout policy. They cannot add
    // files, environment entries or inherited descriptors.
    expected.args.clone_from(&launch.args);
    if extra
        || channel.companion_count() != 0
        || process != SupervisedProcessKind::OutputAuthority
        || !program.is_absolute()
        || *launch != expected
    {
        return Err(failed("unexpected output launch"));
    }
    let profile = sophia_linux_peer::SingleProcess::OutputAuthority(Endpoint::Output.pin(domain)?);
    let mut command = super::command(&profile);
    command
        .args(&launch.args)
        .env(crate::SOPHIA_OUTPUT_9P_SOCKET_ENV, "/output.sock")
        .env(
            super::LAUNCH_AUTH_FD_ENV,
            channel.child.as_raw_fd().to_string(),
        );
    let reservation = channel.reservation();
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut command, channel.child.into(), None)
        .map_err(failed)?;
    super::start(program, command, domain, profile, Some(reservation))
}
