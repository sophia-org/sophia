#[cfg(not(target_os = "macos"))]
#[test]
fn query_observes_untriggered_then_triggered_xshmfence() {
    let fd = sophia_xshmfence::allocate().unwrap();
    assert_eq!(sophia_xshmfence::query(&fd), Ok(false));
    sophia_xshmfence::trigger(&fd).unwrap();
    assert_eq!(sophia_xshmfence::query(&fd), Ok(true));
}

#[cfg(target_os = "macos")]
#[test]
fn darwin_refuses_an_unsealable_fence_and_leaves_it_open() {
    use sophia_xshmfence::{XShmFenceQueryError, admit};
    use std::os::fd::OwnedFd;

    let fd = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
    assert_eq!(admit(&fd), Err(XShmFenceQueryError::Unsealable));
    assert!(fd.try_clone().is_ok());
}
