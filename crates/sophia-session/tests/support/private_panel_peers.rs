//! Both roles use the bounded receiver. Admission, application offers,
//! the application clock and the final display choices are supplied.
use super::*;
use crate::namespace_launch::images::tests::transfer::WindowPeer;
use std::process::{Child, Command, Stdio};

#[test]
fn a_partial_panel_and_a_partial_window_each_leave_the_other_running() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    let mut session = Session::new("shared-streams");
    let mut window = WindowPeer::open("shared-streams");
    let (key, path) = session.begin_private(std::process::id());
    let (tell, pause) = channel();
    let (resume, wait) = channel();
    let peer = std::thread::spawn(move || {
        let mut panel = PrivatePanel::connect(&path, key.grant);
        panel.draw(1);
        panel.draw_with_pause(2, || {
            tell.send(()).unwrap();
            wait.recv_timeout(WAIT).unwrap();
        });
        for n in 3..=22 {
            panel.draw(n);
        }
        panel
    });
    while pause.try_recv().is_err() {
        assert!(!peer.is_finished());
        session.turn();
    }
    // A panel writer still owes one byte. Do not let its deadline
    // advance the application fixture's independent supplied clock.
    for n in 1..=20 {
        session.turn();
        assert_eq!(session.accepted(1), 1);
        let (number, _, _) = session.owner.connections[1]
            .trial
            .as_ref()
            .unwrap()
            .request
            .unwrap();
        assert_eq!(number, 2);
        let (frame, lease) = session.held[0].leases.front().unwrap();
        assert_eq!(*frame, 1);
        check_pixels(1, HEIGHT, lease.cpu_bytes().unwrap()).unwrap();
        window.draw(n);
    }
    window.withhold_suffix(21);
    resume.send(()).unwrap();
    let mut panel = session.join(peer);
    assert_eq!(session.accepted(1), 22);
    window.expire(21);
    session.held[0].release(0);
    session.held[0].keep = 0;
    let panel = session.join(std::thread::spawn(move || {
        panel.draw(23);
        panel.collect(23);
        panel.peer.no_event();
        panel
    }));
    assert_eq!(session.accepted(1), 23);
    session.close();
    drop(panel);
}

// The child owns the SDK, both sockets and its drawing memory. The
// parent keeps its process handle even when a journal check fails.
struct Producer(Child);
impl Drop for Producer {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[test]
fn foreign_pixel_peer_cannot_join_an_admitted_childs_allocation() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    let mut session = Session::new("foreign-pixel");
    let mut child = Producer(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "shell_component_connections::panel::tests::progress::private_child",
            ])
            .env(CHILD, "allocation")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let (key, path) = session.begin_private(child.0.id());
    let pixel = path.with_file_name("pixel-v1.sock");
    let mut input = child.0.stdin.take().unwrap();
    writeln!(input, "{} {}", key.grant.connection_epoch, path.display()).unwrap();
    while !pixel.exists() {
        session.turn();
    }
    // Same uid, different pid. Keep the socket empty and connected. Only
    // the child owns the negotiated 9P connection.
    let _foreign = UnixStream::connect(&pixel).unwrap();
    let bytes = session.owner.panel_accounts.bytes.clone();
    assert_eq!(bytes.used(), expected_panel_queue());
    writeln!(input, "allocate").unwrap();
    loop {
        let ended = session.pass();
        if !ended.is_empty() {
            assert_eq!(ended, [(key, ShellTransportError::WrongContentGrant)]);
            break;
        }
    }
    assert!(!pixel.exists());
    assert_eq!(bytes.used(), 0);
    assert_eq!(session.owner.panel_accounts.sources.used(), 0);
    drop(input);
    drop(child);
    session.close();
}

fn sdk(session: &mut Session, frames: u64) -> Running {
    sdk_profile(session, frames, false)
}

fn sdk_profile(session: &mut Session, frames: u64, retained: bool) -> Running {
    let mut child = Producer(
        Command::new(std::env::var_os("SOPHIA_PRIVATE_PANEL_PEER").unwrap())
            .args(retained.then_some("--frames"))
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let (key, path) = session.begin_panel_profile(child.0.id(), retained);
    assert_eq!(key.grant.content_grant_epoch, key.grant.connection_epoch);
    let mut tx = child.0.stdin.take().unwrap();
    let mut replies = child.0.stdout.take().unwrap();
    let (tell, told) = channel();
    let (go, start) = channel();
    let thread = std::thread::spawn(move || {
        writeln!(
            tx,
            "{} {} {frames}",
            key.grant.connection_epoch,
            path.display()
        )
        .unwrap();
        for (expected, count) in [
            ("ready\n", 0),
            ("settled\n", frames),
            ("returned\n", frames),
        ] {
            let mut reply = [0; 9];
            replies.read_exact(&mut reply[..expected.len()]).unwrap();
            assert_eq!(&reply[..expected.len()], expected.as_bytes());
            tell.send(count).unwrap();
            if count == 0 {
                start.recv_timeout(WAIT).unwrap();
                writeln!(tx, "go").unwrap();
            }
        }
        assert_eq!(
            start.recv_timeout(WAIT),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        );
        writeln!(tx, "exit").unwrap();
        drop(tx);
        let end = Instant::now() + WAIT;
        loop {
            if let Some(status) = child.0.try_wait().unwrap() {
                assert!(status.success(), "{status:?}");
                break;
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(replies.read(&mut [0]).unwrap(), 0);
    });
    let mut running = Running { go, told, thread };
    assert_eq!(session.told(&mut running), 0);
    running
}

#[test]
#[ignore = "requires SOPHIA_PRIVATE_PANEL_PEER built in a separate SDK checkout"]
fn sdk_panel_with_window_and_neighbours() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    let mut session = Session::new("sdk-window");
    let mut window = WindowPeer::open("sdk-window");
    window.draw(1);
    let panel = sdk(&mut session, 120);
    window.withhold_suffix(2);
    panel.go.send(()).unwrap();
    session.finish(1, panel);
    assert_eq!(session.accepted(1), 120);
    window.expire(2);
    session.close();
    stalled("sdk-stalled", sdk);
    flood("sdk-flood", sdk);
}

/// The Session owner and child use real files. This test supplies the
/// renderer callbacks and keeps an extra reader through the second flip.
#[cfg(feature = "experimental-native-frame-transaction")]
#[test]
#[ignore = "requires the opt-in SDK peer with --frames"]
fn sdk_retained_frames() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    let mut session = Session::new("sdk-frames");
    let mut window = WindowPeer::open("sdk-frames");
    window.draw(1);
    let panel = sdk_profile(&mut session, 2, true);
    window.withhold_suffix(2);
    let key = session.held[0].key;
    panel.go.send(()).unwrap();
    let mut shown = 0;
    let mut predecessor = None;
    let mut replies = 0;
    while replies < 2 {
        session.turn();
        let now = session.owner.content_clock_msec();
        session
            .owner
            .with_connection(key, |transport| {
                let snapshots = transport.content_allocation_snapshots();
                let context = ContentCandidateContext {
                    output: OUTPUT,
                    facts_generation: 1,
                    interaction_generation: 1,
                    allocations: &snapshots,
                };
                transport
                    .service_content_candidates(&[context], now)
                    .unwrap();
                if let Some((output, generation)) = transport.next_content_submission() {
                    assert_eq!((output, generation), (OUTPUT, shown + 1));
                    let render = transport
                        .begin_content_submission(output, generation, now)
                        .unwrap();
                    let image = render.resource(resource(generation)).unwrap();
                    check_pixels(generation, HEIGHT, image.cpu_bytes().unwrap()).unwrap();
                    transport
                        .content_prepared(key.grant, output, generation, 7, 8, now)
                        .unwrap();
                    if generation == 1 {
                        predecessor = Some(
                            transport
                                .lease_content_resource(key.grant, resource(1))
                                .unwrap(),
                        );
                    }
                    transport
                        .content_presented_at(
                            key.grant,
                            output,
                            generation,
                            generation + 9,
                            7,
                            8,
                            now,
                        )
                        .unwrap();
                    shown = generation;
                    window.retained(1);
                    if generation == 2 {
                        let held = predecessor.take().unwrap();
                        check_pixels(1, HEIGHT, held.cpu_bytes().unwrap()).unwrap();
                    }
                }
            })
            .unwrap();
        match panel.told.try_recv() {
            Ok(count) => {
                assert_eq!((shown, count), (2, 2));
                replies += 1;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => (),
            Err(error) => panic!("retained peer failed: {error}"),
        }
    }
    assert_eq!(session.accepted(1), 2);
    // Both presentations and the predecessor release passed the SDK. Only
    // now advance the independent application clock to the missing byte.
    window.expire(2);
    session.held[0].release(0);
    session.owner.close(key).unwrap();
    drop(panel.go);
    session.join(panel.thread);
    session.close();
}
