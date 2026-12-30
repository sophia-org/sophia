#[cfg(all(sophia_puredarwin, target_arch = "aarch64", target_os = "macos"))]
#[path = "private_session/owner.rs"]
mod owner;

fn main() {
    #[cfg(all(sophia_puredarwin, target_arch = "aarch64", target_os = "macos"))]
    owner::run(owner::Resources::Recovery);
    #[cfg(not(all(sophia_puredarwin, target_arch = "aarch64", target_os = "macos")))]
    panic!("use the ARM64 guest build");
}
