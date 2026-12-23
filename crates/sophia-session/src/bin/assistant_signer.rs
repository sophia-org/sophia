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
    if !hardened.undumpable || !hardened.no_core {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let dir = File::open(".")?;
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    if args.next().is_some() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if mode.as_deref() == Some(std::ffi::OsStr::new("--provision")) {
        if !rustix::process::getuid().is_root() || !rustix::process::geteuid().is_root() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        use std::io::Write;
        return writeln!(io::stdout().lock(), "{}", AssistantKey::provision(&dir)?);
    }
    if !rustix::fs::fstatvfs(&dir)?
        .f_flag
        .contains(rustix::fs::StatVfsMountFlags::RDONLY)
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let control = io::stdin().as_fd().try_clone_to_owned()?;
    let key = AssistantKey::load(&dir)?;
    let end = Instant::now() + Duration::from_secs(30);
    match mode {
        None => key.serve(control, end),
        #[cfg(feature = "remote-login")]
        Some(mode) if mode == "--remote" => key.serve_remote(control, end),
        _ => Err(io::ErrorKind::PermissionDenied.into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
