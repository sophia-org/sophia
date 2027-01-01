//! One bar with one popout, drawn as plain colours over the protected pull path.
//!
//! Session starts it as a shell component with the `bar` role. Click the square
//! at the left of the bar to open the popout. Click the square in the popout, or
//! press anywhere outside it, to close it. Each step is one line on standard
//! error.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod launch;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod panel;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod pictures;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod rest;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod scene;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-target-pointer"
))]
mod slider;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn main() -> std::process::ExitCode {
    launch::stop_on_sigterm();
    match launch::start().and_then(panel::run) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sophia-panel-rs: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
fn main() -> std::process::ExitCode {
    eprintln!("sophia-panel-rs: the protected panel path runs on Linux x86-64 only");
    std::process::ExitCode::FAILURE
}
