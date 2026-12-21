//! One protected launch. The caller mounts this agent's store read-only
//! as the working directory and gives only the control endpoint on stdin.
use sophia_session::operator::AssistantKey;
use std::{
    fs::File,
    io,
    os::fd::AsFd,
    process::ExitCode,
    time::{Duration, Instant},
};

fn run() -> io::Result<()> {
    let hardened = sophia_factotum::agent::harden(32 << 20);
    if !hardened.undumpable || !hardened.no_core || std::env::args_os().len() != 1 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let dir = File::open(".")?;
    if !rustix::fs::fstatvfs(&dir)?
        .f_flag
        .contains(rustix::fs::StatVfsMountFlags::RDONLY)
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let control = io::stdin().as_fd().try_clone_to_owned()?;
    AssistantKey::load(&dir)?.serve(control, Instant::now() + Duration::from_secs(30))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
