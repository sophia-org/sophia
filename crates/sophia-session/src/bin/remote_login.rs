//! Private child of a trusted login manager. Never install setuid.
use rustix::process;
use sophia_session::operator::{run_remote_login, run_remote_manager};
use std::{io, os::fd::AsFd, process::ExitCode};

fn run() -> io::Result<()> {
    rustix::io::fcntl_setfd(io::stdin(), rustix::io::FdFlags::CLOEXEC)?;
    let input = io::stdin().as_fd().try_clone_to_owned()?;
    let mut args = std::env::args_os().skip(1);
    let Some(mode) = args.next() else {
        return run_remote_login(input);
    };
    let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
    let parent = args
        .next()
        .and_then(|s| s.to_str()?.parse::<i32>().ok())
        .filter(|pid| *pid > 0)
        .and_then(process::Pid::from_raw)
        .ok_or_else(denied)?;
    process::set_parent_process_death_signal(Some(process::Signal::KILL))?;
    if args.next().is_some() || process::getppid() != Some(parent) {
        return Err(denied());
    }
    run_remote_manager(mode.to_str().ok_or_else(denied)?, input.into())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
