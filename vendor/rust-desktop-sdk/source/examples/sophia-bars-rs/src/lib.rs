//! A bar on every Bound output and one popout, as plain colours.
//!
//! Session starts one process as a shell component with the `bar` role. A click
//! on the left half of a bar repaints that bar. A click on the right half opens
//! the popout below it, and a press outside closes it. Nothing is drawn by time.
//! Each step is one line on standard error.
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-output-bindings"
))]
mod bars;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-output-bindings"
))]
mod launch;

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-output-bindings"
))]
pub fn main(pointer: bool) -> std::process::ExitCode {
    launch::stop_on_sigterm();
    let run = || {
        let launch = launch::start(pointer)?;
        bars::run(launch.connection, launch::stopping)
    };
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            bars::line(&format!("sophia-bars-rs: {error}"));
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-output-bindings"
)))]
pub fn main(_pointer: bool) -> std::process::ExitCode {
    eprintln!("sophia-bars-rs: this trial runs on Linux x86-64 only");
    std::process::ExitCode::FAILURE
}
