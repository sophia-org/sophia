//! Kill a real SDK producer before its stream can settle. Keep the last
//! reader across both process waits. No ordinary Session uses this helper.
use super::*;

pub(super) fn killed_producer() {
    let mut session = Session::new("pull-killed");
    let (key, path, child, mut tx, mut rx) = protected::launch(
        &mut session,
        std::env::var_os("SOPHIA_PRIVATE_PANEL_PEER").unwrap(),
        false,
    );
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
    child.kill();
    session.owner.close(key).unwrap();
    let writer = child.finish_held(true);
    let bytes = session.owner.panel_accounts.bytes.clone();
    let sources = session.owner.panel_accounts.sources.clone();
    let image = expected_panel_image();
    let until = Instant::now() + WAIT;
    while bytes.used() != 2 * image {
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
