//! The private backing experiment has no non-Linux adapter.
#![cfg(all(feature = "experimental-resident-transfer", not(target_os = "linux")))]

#[test]
fn a_host_without_the_adapter_refuses() {
    assert!(matches!(
        sophia_linux_peer::ResidentPixels::extent(4096),
        Err(error) if error.kind()==std::io::ErrorKind::Unsupported
    ));
    assert!(matches!(
        sophia_linux_peer::ResidentPixels::reserve(4096,8192),
        Err(error) if error.kind()==std::io::ErrorKind::Unsupported
    ));
}
