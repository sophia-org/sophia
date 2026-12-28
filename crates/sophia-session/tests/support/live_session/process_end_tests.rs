//! How Session ends the programs that it started.
use super::*;
use crate::live_session::ManagedSessionChild;

#[test]
fn programs_that_ignore_the_end_share_one_wait() {
    use std::os::unix::process::CommandExt;
    let stubborn = || {
        let mut child = std::process::Command::new("sh")
            .args(["-c", "trap '' TERM; echo; while :; do sleep 0.1; done"])
            .stdout(std::process::Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        // It speaks once it ignores the signal.
        std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut [0]).unwrap();
        ManagedSessionChild::new(None, child)
    };
    let children: Vec<_> = (0..3).map(|_| stubborn()).collect();
    let pids: Vec<_> = children
        .iter()
        .filter_map(|c| c.child.process_id())
        .collect();
    assert_eq!(pids.len(), 3);
    let mut guard = SessionProcessGuard {
        child: None,
        diagnostic: None,
        secondary_children: children,
        socket_path: None,
        grouped: true,
    };
    let started = Instant::now();
    guard.terminate().unwrap();
    let took = started.elapsed();
    assert!(
        took >= Duration::from_secs(2),
        "none was given its time: {took:?}"
    );
    assert!(
        took < Duration::from_secs(4),
        "each had a wait of its own: {took:?}"
    );
    for pid in pids {
        assert!(crate::launch_origin::read_process(pid).is_none());
    }
}
