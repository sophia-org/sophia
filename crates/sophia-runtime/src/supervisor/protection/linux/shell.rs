//! A direct pull producer always enters the same placement gate as its
//! wrapped counterpart. Session supplies both the relay and the source.
use super::{Error, ProtectedProcess, failed};
use crate::supervisor::{
    LaunchChannel, ProcessLaunchSpec, ProtectionBackendKind, ProtectionDomainRole,
    ProtectionDomainSpec, SupervisedProcessKind,
    linux_shell::{Files, ShellInputs},
};
use std::collections::BTreeSet;
use std::os::fd::AsRawFd;
use std::path::Path;

impl ProcessLaunchSpec {
    pub fn linux_shell(program: &Path, inputs: ShellInputs<'_>) -> Result<Self, Error> {
        if !program.is_absolute() {
            return Err(Error::InvalidExecutable(program.to_owned()));
        }
        Ok(spec(Files::new(program, inputs).map_err(failed)?))
    }
}

fn spec(files: Files) -> ProcessLaunchSpec {
    let mut domain = ProtectionDomainSpec::new(
        ProtectionBackendKind::LinuxShell,
        BTreeSet::from([ProtectionDomainRole::MetadataShell]),
    );
    let launch = ProcessLaunchSpec::new(files.program())
        .arg("--serve")
        .process_group();
    domain.shell = Some(files);
    launch.protection_domain(domain)
}

pub(in crate::supervisor::protection) fn shell(
    process: SupervisedProcessKind,
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    channel: Option<LaunchChannel>,
    gate: Option<sophia_linux_peer::ExecGateChild>,
    extra_io: bool,
) -> Result<ProtectedProcess, Error> {
    let files = domain
        .shell
        .as_ref()
        .ok_or_else(|| failed("missing shell inputs"))?;
    if process != SupervisedProcessKind::Shell || extra_io || *launch != spec(files.clone()) {
        return Err(failed("unexpected shell launch"));
    }
    let gate = gate.ok_or_else(|| failed("shell requires pixel placement"))?;
    let channel = channel.ok_or_else(|| failed("shell requires a launch channel"))?;
    let profile = files.profile().map_err(failed)?;
    let reservation = channel.reservation();
    // The common entry has already rejected reserved environment keys
    // and any second companion. Only PullPanel can supply this descriptor.
    let source = channel
        .panel_source
        .ok_or_else(|| failed("shell requires pixel source"))?;
    let mut command = super::command(&profile);
    command
        .arg("--serve")
        .env("SOPHIA_SHELL_9P_SOCKET", "/t533.9p")
        .env(
            super::LAUNCH_AUTH_FD_ENV,
            channel.child.as_raw_fd().to_string(),
        )
        .env("SOPHIA_PIXEL_SOURCE_FD", source.as_raw_fd().to_string());
    if let Some((config, thickness)) = files.panel() {
        command
            .env("SOPHIA_SHELL_CONFIG", config)
            .env("SOPHIA_SHELL_BAR_THICKNESS", thickness.to_string());
    }
    if files.has_reader() {
        command.env("SOPHIA_SERVICE_9P_SOCKET", "/service-reader.sock");
    }
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut command, channel.child.into(), Some(source))
        .map_err(failed)?;
    gate.install(&mut command);
    super::start(files.program(), command, domain, profile, Some(reservation))
}
