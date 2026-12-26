//! The same supervised Session with the experimental SDK storage adapter.
//! Built only by the isolated tools/darwin/session-ring manifest.
#![forbid(unsafe_code)]
use sophia_darwin_ring as storage;
mod darwin_headless;
pub mod launch_authentication;
#[path = "session_unlock_supervisor/launch_service.rs"]
pub mod session_unlock_supervisor;

fn report(row: std::fmt::Arguments<'_>) -> std::io::Result<()> {
    use std::io::Write;
    writeln!(std::io::stdout().lock(), "{row}")
}

fn main() -> std::io::Result<()> {
    darwin_headless::run()
}
