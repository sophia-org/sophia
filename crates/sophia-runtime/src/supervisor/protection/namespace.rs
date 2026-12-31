//! Compile Session grants into one Linux namespace, with no host launcher.
//! The child has one system tree, one private root and its named grants.
use super::*;
type Error = ProtectionDomainLaunchError;

pub(super) fn command(
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    prepare_host: impl FnOnce(&mut Command),
) -> Result<Command, Error> {
    if domain.backend != ProtectionBackendKind::LinuxNamespace {
        return Err(Error::Spawn("expected a Linux namespace domain".into()));
    }
    let program = Path::new(&launch.program);
    if !program.is_absolute() || !program.is_file() {
        return Err(Error::InvalidExecutable(program.into()));
    }
    let working = launch
        .working_directory
        .as_deref()
        .unwrap_or(Path::new("/"));
    if !working.is_absolute()
        || working
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(Error::InvalidWorkingDirectory(working.into()));
    }
    let mut command = Command::new(program);
    command.env_clear();
    prepare_host(&mut command);
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut command);
    command.args(&launch.args).env("PWD", working);
    for (key, value) in &launch.environment {
        if !launch.removed_environment.contains(key) {
            command.env(key, value);
        }
    }
    command.env("PATH", "/usr/bin");
    for key in &launch.removed_environment {
        command.env_remove(key);
    }
    if launch.process_group {
        command.process_group(0);
    }
    if launch.null_stdin || !domain.inherited_fds.contains(&0) {
        command.stdin(Stdio::null());
    }
    if !domain.inherited_fds.contains(&1) {
        command.stdout(Stdio::null());
    }
    if !domain.inherited_fds.contains(&2) {
        command.stderr(Stdio::null());
    }
    install(&mut command, program, working, domain)?;
    Ok(command)
}

#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn install(_: &mut Command, _: &Path, _: &Path, _: &ProtectionDomainSpec) -> Result<(), Error> {
    Err(Error::Spawn(
        "Linux process namespaces unavailable on this host".into(),
    ))
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn install(
    command: &mut Command,
    program: &Path,
    working: &Path,
    domain: &ProtectionDomainSpec,
) -> Result<(), Error> {
    use sophia_linux_peer::namespace::Namespace;
    let failed = |error: std::io::Error| Error::Spawn(format!("Linux namespace: {error}"));
    let mut root = match domain.network() {
        ProtectionNetworkAccess::Denied => {
            Namespace::new(PROTECTION_DOMAIN_HOSTNAME, working).map_err(failed)?
        }
    };
    root.desktop().map_err(failed)?;
    let store = Path::new("/nix/store");
    let have_store = match std::fs::symlink_metadata(store) {
        Ok(metadata) if metadata.is_dir() => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        _ => return Err(Error::InvalidBinding(store.into())),
    };
    let usr = Path::new("/usr");
    let cache = Path::new("/etc/ld.so.cache");
    root.bind(usr, usr, false).map_err(failed)?;
    if have_store {
        root.bind(store, store, false).map_err(failed)?;
    }
    if cache.try_exists().map_err(failed)? {
        root.bind(cache, cache, false).map_err(failed)?;
    }
    if !program.starts_with(usr) && !(have_store && program.starts_with(store)) {
        root.bind(program, program, false)
            .map_err(|_| Error::InvalidExecutable(program.into()))?;
    }
    for binding in &domain.paths {
        let target = &binding.destination;
        if have_store && paths_overlap(target, store) {
            return Err(Error::InvalidBinding(target.clone()));
        }
        let writable = match binding.access {
            ProtectionPathAccess::ReadOnly => false,
            ProtectionPathAccess::ReadWrite => true,
        };
        // An explicit grant of a system binary adds no mount. Never allow
        // an alias or writable subtree to shadow the read-only system tree.
        if !writable && target.starts_with(usr) && target == &binding.source && target.exists() {
            continue;
        }
        root.bind(&binding.source, target, writable)
            .map_err(|_| Error::InvalidBinding(binding.source.clone()))?;
    }
    for device in &domain.devices {
        let invalid = || Error::InvalidBinding(device.source.clone());
        let id = device.identity.as_ref().ok_or_else(invalid)?;
        root.device(
            &device.source,
            &device.destination,
            (id.filesystem_device, id.inode, id.device_number),
        )
        .map_err(|_| invalid())?;
    }
    root.install(command).map_err(failed)
}
