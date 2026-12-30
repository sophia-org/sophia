//! Launch, authenticate and replace a confined process without desktop devices.
#[cfg(target_os = "macos")]
#[path = "private_session/provider.rs"]
mod provider;

fn main() {
    #[cfg(target_os = "macos")]
    provider::run();
    #[cfg(not(target_os = "macos"))]
    panic!("requires Darwin");
}
