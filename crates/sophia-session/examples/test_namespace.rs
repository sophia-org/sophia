//! The private namespace command for this package's own tests, which cannot
//! run their test program again as process 1.
use sophia_conformance::namespace::{NOT_STARTED, run};

fn main() -> std::process::ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let half = arguments.next().unwrap_or_default();
    let status = run(&half.to_string_lossy(), arguments.collect()).unwrap_or_else(|error| {
        eprintln!("namespace: {error}");
        NOT_STARTED
    });
    status.into()
}
