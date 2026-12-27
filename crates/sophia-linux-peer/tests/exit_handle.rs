//! The handle by which an owner sees that its own child has ended.
use sophia_linux_peer::child_exit_handle;
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::{Child, Command, Stdio};

fn ended(handle: &OwnedFd, wait_ms: i32) -> bool {
    let mut state = libc::pollfd {
        fd: handle.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: poll receives one live initialized descriptor record.
    match unsafe { libc::poll(&mut state, 1, wait_ms) } {
        ready if ready < 0 => panic!("{}", std::io::Error::last_os_error()),
        ready => ready == 1,
    }
}

/// Lives until its input is closed.
fn child() -> Child {
    Command::new("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn a_handle_and_its_copy_tell_the_exit_of_their_own_child_and_keep_telling_it() {
    let (mut one, mut other) = (child(), child());
    let handle = child_exit_handle(one.id()).unwrap();
    let copy = handle.try_clone().unwrap();
    let neighbour = child_exit_handle(other.id()).unwrap();
    assert!(!ended(&handle, 50) && !ended(&copy, 0));

    drop(one.stdin.take());
    assert!(ended(&handle, 10_000), "before anyone waits for the child");
    assert!(
        ended(&copy, 0) && ended(&handle, 0),
        "reading takes nothing"
    );
    one.wait().unwrap();
    assert!(ended(&handle, 0) && ended(&copy, 0));
    assert!(!ended(&neighbour, 0));

    drop(other.stdin.take());
    assert!(ended(&neighbour, 10_000));
    other.wait().unwrap();
}

#[test]
fn a_child_that_has_exited_never_looks_alive() {
    let mut one = child();
    let watch = child_exit_handle(one.id()).unwrap();
    drop(one.stdin.take());
    assert!(ended(&watch, 10_000));
    if let Ok(late) = child_exit_handle(one.id()) {
        assert!(ended(&late, 0));
    }
    one.wait().unwrap();
}

#[test]
fn numbers_that_name_no_child_are_refused() {
    assert!(child_exit_handle(0).is_err());
    assert!(child_exit_handle(u32::MAX).is_err());
}
