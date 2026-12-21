//! Private post-PAM entry and its child. Never install setuid.
use rustix::process;
use sophia_session::operator::{AssistantSupervisor, run_assistant_login};
use std::{io, os::fd::AsFd, process::ExitCode};

fn run() -> io::Result<()> {
    let input = io::stdin().as_fd().try_clone_to_owned()?;
    let mut args = std::env::args_os().skip(1);
    let Some(mode) = args.next() else {
        return run_assistant_login(input);
    };
    let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
    let parent = args
        .next()
        .and_then(|s| s.to_str()?.parse::<i32>().ok())
        .filter(|pid| *pid > 0)
        .and_then(process::Pid::from_raw)
        .ok_or_else(denied)?;
    // Arm before checking the PID so an early manager exit cannot orphan us.
    process::set_parent_process_death_signal(Some(process::Signal::KILL))?;
    if args.next().is_some() || process::getppid() != Some(parent) {
        return Err(denied());
    }
    AssistantSupervisor::run_installed(mode.to_str().ok_or_else(denied)?, input.into())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
