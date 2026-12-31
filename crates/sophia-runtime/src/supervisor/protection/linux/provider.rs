//! Exact launch shape for a single Linux service. No caller-chosen arguments,
//! descriptor numbers, working directory, environment or additional mounts.
use super::{Error, failed};
use crate::supervisor::{
    LaunchChannel, ProcessLaunchSpec, ProtectionBackendKind, ProtectionDomainRole,
    ProtectionDomainSpec, ProtectionPath, SupervisedProcessKind, power_supply,
};
use sophia_linux_peer::SingleProcess;
use sophia_protocol::service_files::ServiceId;
use std::collections::BTreeSet;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Component, Path, PathBuf};

impl ProtectionDomainSpec {
    pub fn linux_provider(service: ServiceId) -> Result<Self, Error> {
        if !matches!(
            service,
            ServiceId::System | ServiceId::Battery | ServiceId::Volume | ServiceId::Network
        ) {
            return Err(failed("unsupported Linux provider"));
        }
        Ok(Self::new(
            ProtectionBackendKind::LinuxProvider(service),
            BTreeSet::from([ProtectionDomainRole::ServiceProvider]),
        ))
    }

    pub fn native_provider(&self) -> Option<ServiceId> {
        match self.backend {
            ProtectionBackendKind::LinuxProvider(id) => Some(id),
            _ => None,
        }
    }
}

fn battery(paths: &[ProtectionPath]) -> Result<SingleProcess, Error> {
    let mut supplies = BTreeSet::new();
    let mut files = Vec::new();
    for binding in paths {
        let path = &binding.source;
        let rest = path.strip_prefix(power_supply::SUPPLIES).map_err(failed)?;
        let mut parts = rest.components();
        let (Some(Component::Normal(name)), Some(Component::Normal(file)), None) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(failed("invalid power supply file"));
        };
        supplies.insert(name);
        if supplies.len() > power_supply::MAX_SUPPLIES
            || !power_supply::BATTERY
                .iter()
                .chain(&power_supply::CHARGER)
                .any(|key| file == *key)
        {
            return Err(failed("unexpected power supply file"));
        }
        files.push(path.clone());
    }
    Ok(SingleProcess::Battery(files))
}

fn sound_server() -> Result<PathBuf, Error> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| failed("missing runtime directory"))?;
    let pulse = runtime.join("pulse");
    let metadata = pulse.symlink_metadata().map_err(failed)?;
    if !metadata.is_dir()
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o022 != 0
        || !pulse
            .join("native")
            .symlink_metadata()
            .map_err(failed)?
            .file_type()
            .is_socket()
    {
        return Err(failed("invalid sound server directory or socket"));
    }
    Ok(pulse)
}

pub(in crate::supervisor::protection) fn provider(
    process: SupervisedProcessKind,
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    channel: Option<LaunchChannel>,
    extra: bool,
) -> Result<super::ProtectedProcess, Error> {
    let id = domain
        .native_provider()
        .ok_or_else(|| failed("unexpected provider handoff"))?;
    let channel = channel.ok_or_else(|| failed("missing provider launch channel"))?;
    let provider = channel
        .provider
        .ok_or_else(|| failed("missing provider stream"))?;
    let program = Path::new(&launch.program);
    if extra
        || process != SupervisedProcessKind::ServiceProvider
        || provider.service != id
        || provider.network.is_some() != (id == ServiceId::Network)
        || !program.is_absolute()
        || !launch.process_group
        || !launch.args.is_empty()
        || !launch.removed_environment.is_empty()
        || launch.working_directory.is_some()
        || !launch.environment.is_empty()
    {
        return Err(failed(
            "provider launch does not match the reserved service",
        ));
    }
    let mut expected = ProtectionDomainSpec::linux_provider(id)?;
    let profile = match (id, domain.paths.as_slice()) {
        (ServiceId::System, []) => SingleProcess::System,
        (ServiceId::Network, []) => SingleProcess::Network,
        (ServiceId::Battery, files) => {
            let profile = battery(files)?;
            for file in files {
                expected = expected
                    .path(ProtectionPath::read_only(&file.source))
                    .map_err(failed)?;
            }
            profile
        }
        (ServiceId::Volume, [_]) => {
            let directory = sound_server()?;
            expected = expected
                .path(ProtectionPath::read_only(&directory))
                .map_err(failed)?;
            SingleProcess::Volume(directory)
        }
        _ => return Err(failed("unsupported provider grants")),
    };
    if domain != &expected {
        return Err(failed("unexpected provider grants"));
    }
    super::spawn(
        program,
        channel.child,
        provider.stream,
        channel.reservation,
        domain,
        profile,
        provider.network,
    )
}
