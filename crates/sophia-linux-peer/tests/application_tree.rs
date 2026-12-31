//! Private process-lifetime checks on Linux. The X cases use an isolated listener.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/application_tree.rs"]
mod application_tree;

#[cfg(feature = "experimental-linux-direct")]
#[path = "support/application_x.rs"]
mod application_x;

use application_tree::{Tree, readable, ready, signal};
use std::fs;
use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::time::{Duration, Instant};

extern "C" fn shutdown(_: libc::c_int) {
    // SAFETY: exit the isolated fixture without unwinding.
    unsafe { libc::_exit(0) }
}

/// A helper starts a new session and outlives its own parent.
fn detach() {
    // SAFETY: fork children use raw calls only, then _exit. The only
    // descriptor they use is the inherited fixture rendezvous.
    unsafe {
        let first = libc::syscall(libc::SYS_fork) as i32;
        if first == 0 {
            if libc::setsid() < 0 {
                libc::_exit(120);
            }
            let detached = libc::syscall(libc::SYS_fork);
            if detached != 0 {
                libc::_exit(if detached > 0 { 0 } else { 121 });
            }
            for _ in 0..5000 {
                if libc::getppid() == 1 {
                    if libc::signal(libc::SIGTERM, libc::SIG_IGN) == libc::SIG_ERR
                        || libc::write(3, b"D".as_ptr().cast(), 1) != 1
                    {
                        libc::_exit(122);
                    }
                    loop {
                        libc::pause();
                    }
                }
                libc::usleep(1000);
            }
            libc::_exit(123);
        }
        assert!(first > 0);
        let mut status = 0;
        assert_eq!(libc::waitpid(first, &mut status, 0), first);
        assert_eq!(status, 0);
    }
}

#[test]
#[ignore = "only the private PID 2 workload launched below"]
fn fixture() {
    if std::env::var_os("SOPHIA_TREE_FIXTURE").is_none() {
        return;
    }
    assert_eq!(std::process::id(), 2);
    assert_eq!(fs::read_link("/proc/self").unwrap().to_str(), Some("2"));
    // Verify that init kept its report socket to itself, even across fork.
    assert!(fs::read_link("/proc/self/fd/4").is_err());
    let status = fs::read_to_string("/proc/self/status").unwrap();
    for entry in ["NoNewPrivs:\t1", "CapEff:\t0000000000000000"] {
        assert!(status.lines().any(|line| line == entry));
    }
    let mut control = UnixStream::from(sophia_linux_peer::duplicate_inherited_fd(3).unwrap());
    control
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    control.write_all(b"A").unwrap();
    let mut action = [0];
    control.read_exact(&mut action).unwrap();
    let handler = if action[0] == b'!' {
        libc::SIG_IGN
    } else {
        shutdown as *const () as usize
    };
    // SAFETY: the handler is static and affects only this test process.
    assert_ne!(
        unsafe { libc::signal(libc::SIGTERM, handler) },
        libc::SIG_ERR
    );
    detach();
    control.write_all(b"L").unwrap();
    let mut exit = [0];
    control.read_exact(&mut exit).unwrap();
    std::process::exit(exit[0].into());
}

fn children(init: i32) -> Vec<u32> {
    fs::read_to_string(format!("/proc/{init}/task/{init}/children"))
        .unwrap()
        .split_ascii_whitespace()
        .map(|p| p.parse().unwrap())
        .collect()
}

struct Running {
    tree: Tree,
    main: OwnedFd,
    helper: OwnedFd,
}

impl Running {
    fn start(mode: u8) -> Self {
        let mut tree = Tree::prepare().unwrap();
        let leader = tree.leader().unwrap() as u32;
        let main = sophia_linux_peer::child_exit_handle(leader).unwrap();
        assert_eq!(children(tree.pid), [leader]);
        assert!(!ready(main.as_fd(), Duration::ZERO).unwrap());
        tree.release().unwrap();
        assert_eq!(children(tree.pid), [leader]);
        tree.link.write_all(&[mode]).unwrap();
        let mut tags = [0; 2];
        tree.link.read_exact(&mut tags).unwrap();
        tags.sort_unstable();
        assert_eq!(&tags, b"DL");
        let kids = children(tree.pid);
        assert_eq!(kids.len(), 2);
        let detached = kids.into_iter().find(|pid| *pid != leader).unwrap();
        let helper = sophia_linux_peer::child_exit_handle(detached).unwrap();
        // A signal confined to the original session would miss the helper.
        // SAFETY: getsid is a read-only query with a scalar argument.
        let (a, b) = unsafe { (libc::getsid(leader as i32), libc::getsid(detached as i32)) };
        assert!(a >= 0 && b >= 0 && a != b, "sessions {a}, {b}");
        Self { tree, main, helper }
    }

    fn drained(&mut self) {
        for child in [&self.main, &self.helper] {
            readable(child.as_fd()).unwrap();
            assert_eq!(
                signal(child.as_fd(), 0).unwrap_err().raw_os_error(),
                Some(libc::ESRCH)
            );
        }
        assert_eq!(self.tree.link.read(&mut [0]).unwrap(), 0);
    }

    fn finish(mut self, expected: i32) {
        let status = self.tree.complete().unwrap();
        assert_eq!(status.code(), Some(expected));
        self.drained();
    }
}

#[test]
#[ignore = "unprivileged Linux user + PID and mount namespaces"]
fn leader_exit_drains_detached_helper_and_preserves_status() {
    for code in [0u8, 17, 137] {
        let mut app = Running::start(b'+');
        app.tree.link.write_all(&[code]).unwrap();
        app.finish(code.into());
    }
}

#[test]
#[ignore = "unprivileged Linux user + PID and mount namespaces"]
fn graceful_logout_and_forced_retirement_are_distinct() {
    let app = Running::start(b'+');
    signal(app.main.as_fd(), libc::SIGTERM).unwrap();
    app.finish(0);

    let mut app = Running::start(b'!');
    signal(app.main.as_fd(), libc::SIGTERM).unwrap();
    // A stopped or unresponsive application must not be recorded as
    // successful. Check it had a chance to exit before forced retirement.
    assert!(!ready(app.main.as_fd(), Duration::from_millis(25)).unwrap());
    signal(app.main.as_fd(), libc::SIGKILL).unwrap();
    assert_eq!(app.tree.complete().unwrap().signal(), Some(libc::SIGKILL));
    app.drained();
}

#[test]
#[ignore = "unprivileged Linux user + PID and mount namespaces"]
fn cancel_before_release_never_starts_the_application() {
    let mut tree = Tree::prepare().unwrap();
    let main = sophia_linux_peer::child_exit_handle(tree.leader().unwrap() as u32).unwrap();
    assert!(!ready(tree.link.as_fd(), Duration::from_millis(25)).unwrap());
    tree.cancel().unwrap();
    assert_eq!(tree.wait().unwrap().signal(), Some(libc::SIGKILL));
    readable(main.as_fd()).unwrap();
    assert_eq!(
        signal(main.as_fd(), 0).unwrap_err().raw_os_error(),
        Some(libc::ESRCH)
    );
    assert_eq!(tree.link.read(&mut [0]).unwrap(), 0);
}

#[test]
#[ignore = "unprivileged Linux user + PID and mount namespaces"]
fn cancellation_is_local_and_does_not_close_a_sibling() {
    let mut first = Running::start(b'!');
    let mut second = Running::start(b'+');
    first.tree.cancel().unwrap();
    assert_eq!(first.tree.wait().unwrap().signal(), Some(libc::SIGKILL));
    first.drained();
    second.tree.link.write_all(&[24]).unwrap();
    second.finish(24);
}

#[test]
#[ignore = "unprivileged Linux user + PID and mount namespaces"]
fn adopted_children_are_reaped_before_the_main_process_exits() {
    let mut app = Running::start(b'+');
    signal(app.helper.as_fd(), libc::SIGKILL).unwrap();
    readable(app.helper.as_fd()).unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    while children(app.tree.pid).len() != 1 {
        assert!(Instant::now() < end, "unreaped helper");
        std::thread::sleep(Duration::from_millis(2));
    }
    app.tree.link.write_all(&[19]).unwrap();
    app.finish(19);
}

#[test]
#[ignore = "unprivileged Linux user + PID and mount namespaces"]
fn losing_the_spawning_thread_ends_the_whole_tree() {
    let mut app = std::thread::spawn(|| Running::start(b'!')).join().unwrap();
    assert_eq!(app.tree.wait().unwrap().signal(), Some(libc::SIGKILL));
    app.drained();
}

#[test]
#[ignore = "unprivileged Linux user + PID and mount namespaces"]
fn owner_drop_reaps_init_and_closes_both_descendants() {
    let Running { tree, main, helper } = Running::start(b'!');
    let init = sophia_linux_peer::child_exit_handle(tree.pid as u32).unwrap();
    drop(tree);
    for descriptor in [init, main, helper] {
        readable(descriptor.as_fd()).unwrap();
        assert_eq!(
            signal(descriptor.as_fd(), 0).unwrap_err().raw_os_error(),
            Some(libc::ESRCH)
        );
    }
}

#[test]
#[ignore = "unprivileged Linux user + PID and mount namespaces"]
fn a_closed_gate_cannot_be_mistaken_for_authorization() {
    let mut tree = Tree::prepare().unwrap();
    tree.link.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(tree.complete().unwrap().code(), Some(125));
    assert_eq!(tree.link.read(&mut [0]).unwrap(), 0);
}
