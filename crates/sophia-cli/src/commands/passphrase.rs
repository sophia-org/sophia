//! `sophia passphrase`: what gpg-agent starts to ask for a passphrase.
use std::os::fd::AsFd;
use std::path::PathBuf;

/// gpg-agent may pass `--display NAME`. No argument means anything, since the
/// login decides which program asks.
pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    // gpg-agent often runs without the variable.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(
        || PathBuf::from(format!("/run/user/{}", rustix::process::geteuid().as_raw())),
        PathBuf::from,
    );
    let (input, output) = (std::io::stdin(), std::io::stdout());
    sophia_runtime::passphrase::ask(&runtime, input.as_fd(), output.as_fd())
        .map_err(|error| format!("no passphrase prompt: {error}").into())
}
