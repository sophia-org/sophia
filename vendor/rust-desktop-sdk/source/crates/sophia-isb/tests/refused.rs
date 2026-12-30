//! Where the crate has no storage, creation refuses rather than returning
//! an unsealed buffer.
#![cfg(not(target_os = "linux"))]

use sophia_isb::{IsbError, MappedIsb, MappedRing};

#[test]
fn creation_is_refused_after_the_arguments_are_checked() {
    let refused = IsbError::Refused(rustix::io::Errno::NOTSUP);
    assert_eq!(MappedIsb::create(1, 1, 4).unwrap_err(), refused);
    assert_eq!(MappedRing::create(4096).unwrap_err(), refused);
    assert_eq!(MappedIsb::create(0, 1, 4).unwrap_err(), IsbError::Argument);
    assert_eq!(MappedRing::create(0).unwrap_err(), IsbError::Argument);
}
