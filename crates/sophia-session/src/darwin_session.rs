//! A private, trusted launch diagnostic. No desktop or external client listener.
#[cfg(target_os = "macos")]
pub mod launch_authentication;
#[cfg(target_os = "macos")]
#[path = "session_unlock_supervisor/launch_service.rs"]
pub mod session_unlock_supervisor;

#[cfg(target_os = "macos")]
mod darwin_headless;

#[cfg(target_os = "macos")]
fn report(row: std::fmt::Arguments<'_>) -> std::io::Result<()> {
    use std::io::Write;
    writeln!(std::io::stdout().lock(), "{row}")
}

#[cfg(target_os = "macos")]
fn main() -> std::io::Result<()> {
    darwin_headless::run()
}

#[cfg(not(target_os = "macos"))]
fn main() -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(target_os = "macos")]
#[path = "darwin_headless/snapshot.rs"]
mod storage;
