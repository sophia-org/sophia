//! Confined requester for one locally selected window manager command.
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args_os().len() == 1 && sophia_session::operator::run_assistant_action().is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
