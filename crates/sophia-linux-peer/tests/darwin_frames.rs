// The test runner must accept the supervisor's --child invocation directly.
#[cfg(target_os = "macos")]
#[path = "support/darwin_frames.rs"]
mod darwin;

fn main() {
    #[cfg(target_os = "macos")]
    darwin::run();
}
