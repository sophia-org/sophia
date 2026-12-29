//! A panel sending pixel ring frames beside a misbehaving neighbour, through
//! Session's own connection owner. Authority is supplied; the protected launch
//! is tested elsewhere. The only time limits are liveness deadlines.
#[path = "../../sophia-runtime/tests/support/image_test_authority.rs"]
mod authority;
#[path = "../../sophia-runtime/tests/support/shell_file_peer.rs"]
mod raw;
include!("support/neighbours.rs");

/// Below the grant's 4096 resource ids. Reaching it fails the frame count.
const ENDLESS: u64 = 4000;
/// Set for the process that `killed_panel` starts and kills.
const CHILD: &str = "SOPHIA_TEST_KILLED_PANEL";

#[test]
fn a_neighbour_that_stops_reading_does_not_hold_the_panel() {
    stalled("stalled", |s, frames| s.panel(1, frames, &Arc::default()));
}

#[test]
fn a_neighbour_sending_as_fast_as_it_can_does_not_hold_the_panel() {
    flood("flood", |s, frames| s.panel(1, frames, &Arc::default()));
}

/// The panel that `a_killed_panel_returns_every_charge` starts. Alone it does
/// nothing.
#[test]
fn killed_panel() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    // Session admits this process by its pid before it may connect.
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    let (epoch, path) = line.trim_end().split_once(' ').unwrap();
    let epoch = epoch.parse().unwrap();
    let grant = ContentGrant {
        connection_epoch: epoch,
        content_grant_epoch: epoch,
    };
    let panel = Panel::connect(Path::new(path), grant, ShellComponentRole::Bar);
    panel.stream(ENDLESS, &AtomicBool::new(false));
}

#[test]
fn a_killed_panel_returns_every_charge_and_leaves_its_neighbour_alone() {
    let mut session = Session::new("killed");
    let stop = Arc::new(AtomicBool::new(false));
    let neighbour = session.panel(0, ENDLESS, &stop);
    let alone = session.owner.accounting().reserved_bytes;
    neighbour.go.send(()).unwrap();

    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "killed_panel"])
        .env(CHILD, "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let (key, path) = session.begin(1, child.id());
    let epoch = key.grant.connection_epoch;
    assert_eq!(key.grant.content_grant_epoch, epoch, "sent as one number");
    writeln!(child.stdin.take().unwrap(), "{epoch} {}", path.display()).unwrap();
    while session.accepted(1) < 20 {
        session.turn();
    }
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(9)
    );

    let at_death = session.accepted(0);
    loop {
        let ended = session.pass();
        if !ended.is_empty() {
            assert_eq!(ended, [(key, ShellTransportError::NotConnected)]);
            break;
        }
    }
    session.owner.close(key).unwrap();
    // Only the two leased frames stay charged, and their pixels stay.
    while session.owner.collect().reserved_bytes != alone + SLOTS as u64 * FRAME_BYTES {
        session.turn();
    }
    assert_eq!(session.owner.accounting().retired_epochs, 1);
    let mut held = session.held.pop().unwrap();
    assert_eq!((held.key, held.leases.len()), (key, SLOTS));
    held.release(0);
    let after = session.owner.collect();
    assert_eq!((after.reserved_bytes, after.retired_epochs), (alone, 0));

    while session.accepted(0) < at_death + FRAMES {
        session.turn();
    }
    stop.store(true, Ordering::Relaxed);
    session.finish(0, neighbour);
    session.close();
}
