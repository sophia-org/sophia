//! Kill a real SDK producer before its stream can settle. Keep the last
//! reader across both process waits. No ordinary Session uses this helper.
use super::*;
use std::os::{fd::AsRawFd, unix::process::ExitStatusExt};

pub(super) fn killed_producer() {
    let mut session = Session::new("pull-killed");
    let (key, source, exit) = prepare_pull(&mut session, false);
    let lane = session.owner.connections[1]
        .trial
        .as_mut()
        .unwrap()
        .pull
        .as_mut()
        .unwrap();
    let writer = lane.before_source_handoff().unwrap();
    let mut cmd = Command::new(std::env::var_os("SOPHIA_PRIVATE_PANEL_PEER").unwrap());
    cmd.env_clear()
        .arg("--pull")
        .arg(source.as_raw_fd().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    sophia_linux_peer::inherit_one_fd_on_exec(&mut cmd, source.into()).unwrap();
    let mut child = Producer(cmd.spawn().unwrap());
    drop(cmd);
    lane.bind_child(&child.0).unwrap();
    let (_, path) = session.begin_reserved(key, child.0.id(), true, 1);
    let mut tx = child.0.stdin.take().unwrap();
    let mut rx = child.0.stdout.take().unwrap();
    writeln!(tx, "{} {} 200", key.grant.connection_epoch, path.display()).unwrap();
    let _rx = session.join(std::thread::spawn(move || {
        let mut ready = [0; 6];
        rx.read_exact(&mut ready).unwrap();
        assert_eq!(&ready, b"ready\n");
        rx
    }));
    writeln!(tx, "go").unwrap();
    while session.accepted(1) < 20 {
        session.turn();
    }
    assert_eq!(session.accepted(1), 20);
    child.0.kill().unwrap();
    assert_eq!(child.0.wait().unwrap().signal(), Some(9));
    session.owner.close(key).unwrap();
    let bytes = session.owner.panel_accounts.bytes.clone();
    let sources = session.owner.panel_accounts.sources.clone();
    let image = expected_panel_image();
    let until = Instant::now() + WAIT;
    while !exit.reaped() || bytes.used() != 2 * image {
        assert!(Instant::now() < until, "helper retirement");
        session.owner.collect();
        bytes.check_disposals();
        std::thread::sleep(Duration::from_millis(1));
    }
    // Keep the producer receipt deliberately outstanding until this point.
    assert_eq!(sources.used(), 1);
    writer.retired();
    assert_eq!(bytes.used(), image);
    let mut held = session.held.pop().unwrap();
    assert_eq!(held.leases.front().unwrap().0, 20);
    held.release(0);
    session.close();
    bytes.check_disposals();
    assert_eq!((bytes.used(), sources.used()), (0, 0));
    println!("pull sdk killed=9 held=20 source=charged retired=0");
}
