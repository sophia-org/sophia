//! What a `volume` provider reaches on Linux (t110): the user's PulseAudio
//! socket, which PipeWire also serves. It reaches further than volume, as far
//! as recording, so no other provider gets it.
use std::path::{Path, PathBuf};

use sophia_runtime::{ProcessLaunchSpec, ProtectionPath};

/// Where the sound server puts its socket. `None` without a runtime directory.
pub(super) fn directory() -> Option<PathBuf> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    runtime.is_absolute().then(|| runtime.join("pulse"))
}

/// Binds the socket's directory, not the socket, so that a provider can connect
/// again after the sound server restarts. `None` until that server has started.
pub(super) fn grant(
    mut spec: ProcessLaunchSpec,
    directory: &Path,
) -> Result<Option<ProcessLaunchSpec>, String> {
    let socket = directory.join("native");
    if !socket.exists() {
        return Ok(None);
    }
    let domain = spec
        .protection_domain
        .take()
        .ok_or("a volume provider needs a protection domain")?
        .path(ProtectionPath::read_only(directory))
        .map_err(|error| error.to_string())?;
    #[cfg(feature = "experimental-linux-services")]
    if domain.native_provider().is_some() {
        // The native launcher sets the private socket path in its own root.
        return Ok(Some(spec.protection_domain(domain)));
    }
    let mut server = std::ffi::OsString::from("unix:");
    server.push(&socket);
    Ok(Some(
        spec.env("PULSE_SERVER", server).protection_domain(domain),
    ))
}
