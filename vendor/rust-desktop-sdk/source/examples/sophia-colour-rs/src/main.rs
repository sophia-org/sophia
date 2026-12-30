//! A real launch only. No inherited stdin role, auto-reconnect or fallback.
use std::process::ExitCode;

macro_rules! event {
    ($($args:tt)*) => {{
        let mut line = format!($($args)*);
        line.push('\n');
        let _ = std::io::Write::write(&mut std::io::stderr().lock(), line.as_bytes());
    }};
}

#[cfg(any(test, all(target_os = "linux", target_has_atomic = "64")))]
mod colour;
#[cfg(all(target_os = "linux", target_has_atomic = "64"))]
mod launch;
#[cfg(all(target_os = "linux", target_has_atomic = "64"))]
mod setup;
#[cfg(all(target_os = "linux", target_has_atomic = "64"))]
#[cfg_attr(feature = "experimental-pixel-pull", path = "pull.rs")]
mod window;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--native")) || args.next().is_some() {
        event!("usage: sophia-colour-rs --native");
        return ExitCode::FAILURE;
    }
    #[cfg(all(target_os = "linux", target_has_atomic = "64"))]
    match launch::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            event!("COLOUR failed {e}");
            ExitCode::FAILURE
        }
    }
    #[cfg(not(all(target_os = "linux", target_has_atomic = "64")))]
    {
        event!("COLOUR unsupported host");
        ExitCode::FAILURE
    }
}
