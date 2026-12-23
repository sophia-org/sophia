//! Attended check only. Leave the grant open after one confirmed focus change.
#[path = "assistant_focus/client.rs"]
mod client;

use sophia_runtime::AdminClient;
use sophia_session::operator::{Statement, assistant_exit};
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

fn takeover(s: &Statement, commands: &mut AdminClient, mut view: UnixStream) -> Result<(), u8> {
    use assistant_exit::{FOCUS, INSPECTION};
    let end = Instant::now() + Duration::from_millis(s.lease_ms);
    // Only the 9P client reads until it has consumed the last reply.
    // Keep the same socket in this invocation to observe its shutdown.
    let inspection = view.try_clone().map_err(|_| INSPECTION)?;
    if !client::focus(s, commands, inspection)? {
        return Err(FOCUS);
    }
    view.set_read_timeout(Some(end.saturating_duration_since(Instant::now())))
        .map_err(|_| INSPECTION)?;
    // EOF alone cannot prove Pause. Session must record withdrawal before
    // grant end. Neither timeout nor unexpected data authorizes another write.
    match view.read(&mut [0]) {
        Ok(0) => Ok(()),
        _ => Err(INSPECTION),
    }
}

fn main() -> std::process::ExitCode {
    client::start(takeover)
}
