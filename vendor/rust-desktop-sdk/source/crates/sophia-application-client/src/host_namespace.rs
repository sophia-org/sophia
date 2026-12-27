//! Host adapter for finding the role in a launch directory. All hosts can
//! inspect discovery records. Only hosts with a directory implementation
//! can open the socket here. Other launchers supply their streams to login.
pub const PATH: &str = "roles/application";

/// A matching entry advertises the endpoint. Login still has to succeed.
pub fn available(names: &sophia_namespace_client::Discovery) -> bool {
    use sophia_namespace_client::{Availability, Protocol};
    names.endpoint(PATH).is_some_and(|e| {
        e.protocol == Protocol::NineP2000L
            && e.interface == "application"
            && e.version == 1
            && e.availability == Availability::Available
    })
}

/// Open the advertised role relative to the pinned launch directory.
#[cfg(target_os = "linux")]
pub fn connect(
    names: &sophia_namespace_client::Namespace,
) -> std::io::Result<std::os::unix::net::UnixStream> {
    if !available(names.discovery()) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    names.connect(PATH)
}
