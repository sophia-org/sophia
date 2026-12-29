//! A directly supervised macOS WM. Accept only the three local bindings
//! needed for a headless launch. No host fallback and no permission fitting.
use super::process::ProcessHandle;
use super::protection::ProtectedProcess;
use super::{
    GRANT_ISSUER_FD_ENV, LAUNCH_AUTH_FD_ENV, LaunchChannel, ProcessLaunchSpec,
    ProtectionBackendKind, ProtectionDomainEvidence, ProtectionDomainLaunchError as Error,
    ProtectionDomainSpec, ProtectionPath,
};
use procage::macos::CageExt;
use procage::policy::{AbsPath, Access, Base, Exec, FsRule, Policy};
use procage::{Cage, SpawnArgs};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;
use std::process::{Command, Stdio};

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Spawn(format!("Procage WM: {error}"))
}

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

fn wm_policy(spec: &ProcessLaunchSpec, domain: &ProtectionDomainSpec) -> Result<Policy, Error> {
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
    let (Some(socket), Some(candidate), Some(checkpoint)) = (socket, candidate, checkpoint) else {
        return Err(failed("missing WM paths"));
    };
    let endpoint = private_dir(socket)?;
    let state = private_dir(checkpoint)?;
    let safe_checkpoint = match checkpoint.symlink_metadata() {
        Ok(meta) => {
            meta.is_file() && meta.nlink() == 1 && meta.uid() == rustix::process::geteuid().as_raw()
        }
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    };
    if !safe_checkpoint
        || Path::new(&spec.program).starts_with(state)
        || !socket
            .symlink_metadata()
            .map_err(failed)?
            .file_type()
            .is_socket()
        || !candidate.is_file()
        || candidate.canonicalize().map_err(failed)? != candidate
        || checkpoint.file_name().is_none()
    {
        return Err(failed("invalid WM paths"));
    }
    let expected = [
        ProtectionPath::read_only(candidate),
        ProtectionPath::read_only(endpoint),
        ProtectionPath::read_write(state),
    ];
    if domain.paths().len() != expected.len()
        || !expected.iter().all(|p| domain.paths().contains(p))
    {
        return Err(failed("WM paths must match the three explicit grants"));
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
    // The directory grant bounds the endpoint. Only this socket is needed.
    policy
        .ipc
        .unix_sockets
        .push(AbsPath::try_from(socket).map_err(failed)?);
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
    let policy = wm_policy(spec, domain)?;
    let cage = Cage::new(&policy).map_err(failed)?;
    if !cage.plan().degradations.is_empty()
        || !cage.plan().waivers.is_empty()
        || !cage.rewrites().is_empty()
    {
        return Err(failed("inexact WM policy"));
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
    let mut child = cage
        .spawn_with(&mut command, &SpawnArgs::new().fd(channel.child.as_fd()))
        .map_err(failed)?;
    let pid = child.id();
    if child.program_id() != Some(pid) {
        return Err(failed("expected a live direct child"));
    }
    Ok(ProtectedProcess {
        child: ProcessHandle::Procage(Box::new(child)),
        inside: None,
        launch_reservation: Some(channel.reservation()),
        evidence: ProtectionDomainEvidence {
            backend: ProtectionBackendKind::ProcageWm,
            supervisor_pid: pid,
            peer_pid: pid,
            roles: domain.roles().clone(),
        },
    })
}
