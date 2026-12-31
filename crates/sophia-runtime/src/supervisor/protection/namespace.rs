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
    let cache = Path::new("/etc/ld.so.cache");
    if cache.try_exists().map_err(failed)? {
        root.bind(cache, cache, false).map_err(failed)?;
    }
    for binding in bindings(domain, program, have_store)? {
        let writable = binding.access == ProtectionPathAccess::ReadWrite;
        root.bind(&binding.source, &binding.destination, writable)
            .map_err(|_| Error::InvalidBinding(binding.source))?;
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

/// Plan the fixed system tree and grants together. A user grant may never
/// shadow a store, and a program in that store needs no separate mount.
#[cfg(any(
    test,
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
pub(super) fn bindings(
    domain: &ProtectionDomainSpec,
    program: &Path,
    have_store: bool,
) -> Result<Vec<ProtectionPath>, Error> {
    let store = Path::new("/nix/store");
    let usr = Path::new("/usr");
    let mut paths = vec![ProtectionPath::read_only(usr)];
    if have_store {
        paths.push(ProtectionPath::read_only(store));
    }
    let mut covered = program.starts_with(usr)
        || program.starts_with("/bin")
        || have_store && program.starts_with(store);
    for binding in &domain.paths {
        let target = &binding.destination;
        if have_store && paths_overlap(target, store) {
            return Err(Error::InvalidBinding(target.clone()));
        }
        // Never permit an alias or writable subtree to replace system files.
        if target.starts_with(usr) || target.starts_with("/bin") {
            if binding.access == ProtectionPathAccess::ReadOnly
                && target == &binding.source
                && target.exists()
            {
                continue;
            }
            return Err(Error::InvalidBinding(target.clone()));
        }
        // Some peers share one read-only directory with a changing nonce.
        // The launcher pins the executable inside that directory separately.
        if program.starts_with(target) {
            if binding.access != ProtectionPathAccess::ReadOnly
                || target != &binding.source
                || (target != program && program.parent() != Some(target))
            {
                return Err(Error::InvalidBinding(target.clone()));
            }
            covered = true;
        }
        if !paths.contains(binding) {
            paths.push(binding.clone());
        }
    }
    if !covered {
        paths.push(ProtectionPath::read_only(program));
    }
    Ok(paths)
}
