//! Exercise one protected launcher role without a display or shell content.
#[cfg(target_os = "macos")]
#[path = "private_session/shell.rs"]
mod shell;

fn main() {
    #[cfg(target_os = "macos")]
    shell::run();
    #[cfg(not(target_os = "macos"))]
    panic!("requires a Darwin test build");
}
