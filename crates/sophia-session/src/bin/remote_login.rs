//! Private child of a trusted login manager. Never install setuid.
use std::{io, os::fd::AsFd, process::ExitCode};

fn run() -> io::Result<()> {
    if std::env::args_os().len() != 1 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    rustix::io::fcntl_setfd(io::stdin(), rustix::io::FdFlags::CLOEXEC)?;
    sophia_session::operator::run_remote_login(io::stdin().as_fd().try_clone_to_owned()?)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
