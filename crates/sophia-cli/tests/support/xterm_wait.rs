#![cfg(test)]

use super::{XtermTwoClientState, wait_for_two_xterm_change, wait_for_xterm_cpu_state};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn stalled_pixel_waits_report_progress_and_exited_clients_fail_early() {
    // Keep the channel connected and the readers alive until we close stdin.
    let (_tx, rx) = std::sync::mpsc::channel();
    let reader = || Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
    let mut first = reader();
    let mut second = reader();
    let mut state = XtermTwoClientState::default();
    let mut route = None;
    let mut single = |child: &mut std::process::Child, deadline| {
        wait_for_xterm_cpu_state(
            &rx,
            child,
            deadline,
            None,
            &mut Default::default(),
            &mut route,
        )
        .unwrap_err()
        .to_string()
    };
    let mut pair = |a: &mut std::process::Child, b: &mut std::process::Child, deadline| {
        wait_for_two_xterm_change(&rx, a, b, deadline, (17, 1), &mut state)
            .unwrap_err()
            .to_string()
    };
    let until = || Instant::now() + Duration::from_millis(20);
    let idle = single(&mut first, until());
    let unchanged = pair(&mut first, &mut second, until());
    assert!(second.wait().unwrap().success());
    let later = || Instant::now() + Duration::from_secs(5);
    let lost_second = pair(&mut first, &mut second, later());
    assert!(first.wait().unwrap().success());
    let lost_first = single(&mut first, later());

    assert!(
        idle.contains("route=false buffers=0 generation=0"),
        "{idle}"
    );
    assert!(
        unchanged.contains("routes=0 buffers=0 generation=0 previous=17"),
        "{unchanged}"
    );
    assert!(lost_second.contains("second xterm exited"), "{lost_second}");
    assert!(lost_first.contains("client exited"), "{lost_first}");
}
