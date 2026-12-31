//! Standalone conformance host. This is never a desktop CLI command.
//! `namespace` is the private namespace command of the test tools, so that an
//! installed kit needs no other program for it.
use std::process::ExitCode;

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut arguments = std::env::args_os().skip(1);
    if let Some(half @ ("namespace" | "namespace-init")) =
        arguments.next().as_deref().and_then(|a| a.to_str())
    {
        let status = sophia_conformance::namespace::run(half, arguments.collect())?;
        return Ok(ExitCode::from(status));
    }
    sophia_session::run_operator_trial()?;
    Ok(ExitCode::SUCCESS)
}
