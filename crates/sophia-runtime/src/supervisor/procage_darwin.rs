//! Direct Darwin child supervision. Reject every binding the selected
//! profile cannot represent. Only the WM can request filesystem access.
use super::process::ProcessHandle;
use super::protection::ProtectedProcess;
#[cfg(feature = "experimental-procage-wm")]
use super::{GRANT_ISSUER_FD_ENV, ProtectionPath};
use super::{
    LAUNCH_AUTH_FD_ENV, LaunchChannel, ProcessLaunchSpec, ProtectionBackendKind,
    ProtectionDomainEvidence, ProtectionDomainLaunchError as Error, ProtectionDomainSpec,
    SERVICE_FD_ENV,
};
#[cfg(all(sophia_puredarwin, not(target_arch = "aarch64")))]
compile_error!("the PureDarwin development guest requires ARM64");

#[cfg(not(sophia_puredarwin))]
use procage::macos::CageExt;
#[cfg(feature = "experimental-procage-wm")]
use procage::policy::{AbsPath, Access, FsRule};
use procage::policy::{Base, Exec, Policy};
#[cfg(not(sophia_puredarwin))]
use procage::{Cage, SpawnArgs};
use sophia_protocol::service_files::ServiceId;
#[cfg(not(sophia_puredarwin))]
use std::os::fd::{AsFd, AsRawFd};
#[cfg(feature = "experimental-procage-wm")]
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;
#[cfg(not(sophia_puredarwin))]
use std::process::{Command, Stdio};

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Spawn(format!("Procage: {error}"))
}

#[cfg(feature = "experimental-procage-wm")]
fn private_dir(path: &Path) -> Result<&Path, Error> {
    let dir = path
        .parent()
        .ok_or_else(|| Error::InvalidBinding(path.into()))?;
    let meta = dir.metadata().map_err(failed)?;
    if !meta.is_dir()
        || !dir.is_absolute()
        || dir.canonicalize().map_err(failed)? != dir
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        return Err(Error::InvalidBinding(dir.into()));
    }
    Ok(dir)
}

#[cfg(feature = "experimental-procage-wm")]
fn wm_policy(
    spec: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    private: bool,
) -> Result<Policy, Error> {
    if private && !cfg!(feature = "experimental-private-wm-test") {
        return Err(failed("private WM transport disabled"));
    }
    let mut socket = None;
    let mut candidate = None;
    let mut checkpoint = None;
    let mut activation = false;
    for (key, value) in &spec.environment {
        let slot = match key.to_str() {
            Some("SOPHIA_WM_9P_SOCKET") => &mut socket,
            Some("SOPHIA_WM_POLICY_CANDIDATE") => &mut candidate,
            Some("SOPHIA_WM_POLICY_CHECKPOINT") => &mut checkpoint,
            Some("SOPHIA_WM_POLICY_PROFILE_ACTIVATION") if !activation && value == "required" => {
                activation = true;
                continue;
            }
            Some(LAUNCH_AUTH_FD_ENV | GRANT_ISSUER_FD_ENV) => {
                return Err(Error::ReservedEnvironment);
            }
            _ => return Err(failed("unsupported environment")),
        };
        if slot.replace(Path::new(value)).is_some() {
            return Err(failed("duplicate WM path"));
        }
    }
    if socket.is_some() == private {
        return Err(failed("expected exactly one WM transport"));
    }
    let (Some(candidate), Some(checkpoint)) = (candidate, checkpoint) else {
        return Err(failed("missing WM paths"));
    };
    let state = private_dir(checkpoint)?;
    let safe_checkpoint = match checkpoint.symlink_metadata() {
        Ok(meta) => {
            meta.is_file() && meta.nlink() == 1 && meta.uid() == rustix::process::geteuid().as_raw()
        }
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    };
    if !safe_checkpoint
        || Path::new(&spec.program).starts_with(state)
        || !candidate.is_file()
        || candidate.canonicalize().map_err(failed)? != candidate
        || checkpoint.file_name().is_none()
    {
        return Err(failed("invalid WM paths"));
    }
    let mut expected = vec![
        ProtectionPath::read_only(candidate),
        ProtectionPath::read_write(state),
    ];
    if let Some(path) = socket {
        if !path
            .symlink_metadata()
            .map_err(failed)?
            .file_type()
            .is_socket()
        {
            return Err(Error::InvalidBinding(path.into()));
        }
        expected.push(ProtectionPath::read_only(private_dir(path)?));
    }
    if domain.paths().len() != expected.len()
        || !expected.iter().all(|p| domain.paths().contains(p))
    {
        return Err(failed("WM paths must match the explicit grants"));
    }
    let mut policy = Policy::default();
    policy.base = Base::Runtime;
    policy.process.exec = Exec::Program;
    policy.fs.push(FsRule::file(
        Access::Read,
        AbsPath::try_from(candidate).map_err(failed)?,
    ));
    policy.fs.push(FsRule::tree(
        Access::Write,
        AbsPath::try_from(state).map_err(failed)?,
    ));
    if let Some(path) = socket {
        // A private stream needs no socket path or directory grant.
        policy
            .ipc
            .unix_sockets
            .push(AbsPath::try_from(path).map_err(failed)?);
    }
    Ok(policy)
}

fn private_policy(
    spec: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    private: bool,
) -> Result<Policy, Error> {
    if !private
        || !spec.process_group
        || !spec.args.is_empty()
        || !spec.environment.is_empty()
        || !domain.paths().is_empty()
    {
        return Err(failed("expected only private role streams"));
    }
    let mut policy = Policy::default();
    policy.base = Base::Runtime;
    policy.process.exec = Exec::Program;
    // Each port reaches further than its one service needs: the first to other
    // power management operations, the second as far as recording. Never add
    // either to the common runtime or to another provider.
    let port = match domain.backend {
        ProtectionBackendKind::ProcageProvider(ServiceId::Battery) => {
            Some("com.apple.PowerManagement.control")
        }
        ProtectionBackendKind::ProcageProvider(ServiceId::Volume) => {
            Some("com.apple.audio.audiohald")
        }
        _ => None,
    };
    if let Some(port) = port {
        use procage::policy::{
            name::Name,
            seatbelt::{Effect, Filter, Layer, Operation, Rule},
        };
        let name = Name::new(port).map_err(failed)?;
        policy.seatbelt = Some(Layer::new(vec![Rule::new(
            Effect::Allow,
            vec![Operation::MachLookup],
            vec![Filter::GlobalName(name)],
        )]));
    }
    Ok(policy)
}

pub(super) fn spawn(
    spec: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    channel: Option<LaunchChannel>,
) -> Result<ProtectedProcess, Error> {
    let channel = channel.ok_or_else(|| failed("missing launch channel"))?;
    if channel.issuer.is_some()
        || spec.working_directory.is_some()
        || !spec.removed_environment.is_empty()
    {
        return Err(failed("unsupported launch options"));
    }
    let program = Path::new(&spec.program);
    if !program.is_file() || program.canonicalize().map_err(failed)? != program {
        return Err(Error::InvalidExecutable(program.into()));
    }
    let private = channel.role_stream.is_some();
    let (policy, role_env) = match domain.backend {
        #[cfg(feature = "experimental-procage-wm")]
        ProtectionBackendKind::ProcageWm => (wm_policy(spec, domain, private)?, "PROBE_ROLE_FD"),
        #[cfg(feature = "experimental-private-wm-test")]
        ProtectionBackendKind::ProcageShellProbe | ProtectionBackendKind::ProcageWmProbe => {
            (private_policy(spec, domain, private)?, "PROBE_ROLE_FD")
        }
        ProtectionBackendKind::ProcageProvider(_) => {
            (private_policy(spec, domain, private)?, SERVICE_FD_ENV)
        }
        ProtectionBackendKind::LinuxNamespace => return Err(failed("wrong backend")),
    };
    #[cfg(sophia_puredarwin)]
    let (pid, handle) = {
        let role = channel
            .role_stream
            .as_ref()
            .ok_or_else(|| failed("private role stream required"))?;
        if !spec.args.is_empty() || !spec.process_group {
            return Err(failed("unsupported guest launch"));
        }
        let streams = [(LAUNCH_AUTH_FD_ENV, &channel.child), (role_env, role)];
        // spawn_program compiles the one fixed runtime policy in the guest.
        #[cfg(not(feature = "experimental-procage-wm"))]
        let _ = policy;
        let child = match domain.backend {
            ProtectionBackendKind::ProcageProvider(ServiceId::System) => {
                procage::puredarwin::spawn_program(program, &streams)
            }
            ProtectionBackendKind::ProcageProvider(
                ServiceId::Battery
                | ServiceId::Volume
                | ServiceId::Network
                | ServiceId::Session
                | ServiceId::Power
                | ServiceId::Theme
                | ServiceId::Settings,
            ) => {
                return Err(failed("guest cannot enforce this provider's policy"));
            }
            #[cfg(feature = "experimental-private-wm-test")]
            ProtectionBackendKind::ProcageShellProbe | ProtectionBackendKind::ProcageWmProbe => {
                procage::puredarwin::spawn_program(program, &streams)
            }
            #[cfg(feature = "experimental-procage-wm")]
            ProtectionBackendKind::ProcageWm => procage::puredarwin::spawn_private_program(
                program,
                &streams,
                &spec.environment,
                &policy,
            ),
            ProtectionBackendKind::LinuxNamespace => return Err(failed("wrong backend")),
        }
        .map_err(failed)?;
        (child.id(), ProcessHandle::Procage(child))
    };
    #[cfg(not(sophia_puredarwin))]
    let (pid, handle) = {
        let cage = Cage::new(&policy).map_err(failed)?;
        if !cage.plan().degradations.is_empty()
            || !cage.plan().waivers.is_empty()
            || !cage.rewrites().is_empty()
        {
            return Err(failed("inexact Procage policy"));
        }
        let mut command = Command::new(program);
        command
            .args(&spec.args)
            .env_clear()
            .envs(spec.environment.iter().cloned())
            .env(LAUNCH_AUTH_FD_ENV, channel.child.as_raw_fd().to_string())
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let args = SpawnArgs::new().fd(channel.child.as_fd());
        let args = if let Some(stream) = &channel.role_stream {
            command.env(role_env, stream.as_raw_fd().to_string());
            args.fd(stream.as_fd())
        } else {
            args
        };
        let mut child = cage.spawn_with(&mut command, &args).map_err(failed)?;
        let pid = child.id();
        if child.program_id() != Some(pid) {
            return Err(failed("expected a live direct child"));
        }
        (pid, ProcessHandle::Procage(Box::new(child)))
    };
    Ok(ProtectedProcess {
        child: handle,
        inside: None,
        launch_reservation: Some(channel.reservation()),
        evidence: ProtectionDomainEvidence {
            backend: domain.backend,
            supervisor_pid: pid,
            peer_pid: pid,
            roles: domain.roles().clone(),
        },
    })
}
