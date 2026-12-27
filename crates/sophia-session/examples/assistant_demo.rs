//! Confined agent for the demo permission. It writes the approved steps once,
//! in order, and stops at the first that was not applied.
use sophia_session::operator::{Statement, WindowAccess, run_assistant_client};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::{Duration, Instant};

#[path = "operator_agent/file.rs"]
mod file;

fn accepts(s: &Statement) -> bool {
    matches!(s.policy.window_access, Some(WindowAccess::Demo(_)))
}

fn steps(s: &Statement, stream: UnixStream) -> Option<()> {
    let (Some(WindowAccess::Demo(steps)), Some(facts)) = (s.policy.window_access, s.window) else {
        return None;
    };
    let name = facts.window.name();
    let mut file = file::File::open(stream, &[b"inject", name.as_bytes(), b"input"], 2)?;
    file.end = Instant::now() + Duration::from_millis(s.lease_ms);
    for record in steps.records() {
        file.write(&record)?;
        // Outcome 1 is applied. Never repeat a step that may have arrived.
        if file.read(0, 16)?.get(8..12) != Some(&[1, 0, 0, 0]) {
            return None;
        }
    }
    Some(())
}

fn main() -> ExitCode {
    let run = |s: &Statement, _: Option<&mut _>, stream: Option<UnixStream>| {
        // The next use needs a new approval, whatever became of this one.
        if stream.and_then(|stream| steps(s, stream)).is_none() {
            eprintln!("The demo steps ended early");
        }
        Ok(())
    };
    if std::env::args_os().len() == 1 && run_assistant_client(accepts, run).is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
