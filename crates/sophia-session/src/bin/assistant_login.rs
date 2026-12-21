//! Private child of the authenticated login manager. Never install setuid.
use std::{io, os::fd::AsFd, process::ExitCode};

fn main() -> ExitCode {
    if std::env::args_os().len() != 1 {
        return ExitCode::FAILURE;
    }
    match io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .and_then(sophia_session::operator::run_assistant_login)
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
