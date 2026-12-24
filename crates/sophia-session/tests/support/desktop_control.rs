use super::*;
use op::DesktopAccess::{self, Capture, Frames, Input, InputAndFrames, LaunchWitness};
use sophia_protocol::OutputId;
use sophia_renderer_live::{
    LiveCpuComposedFrame, LiveCpuCompositionElementRef, compose_live_cpu_display_list_frame,
};
use std::io::{BufRead, BufReader};
use std::sync::{Arc, mpsc};

fn grant(access: DesktopAccess) -> (Approval, op::Indicator, op::DesktopGrant) {
    let mut owner = Approval::with_policy(None, Some(access));
    let s = owner.signer.prove(
        &mut owner.seat,
        owner.signer.request(),
        &owner.lock,
        &owner.catalog,
    );
    let hash = s.binding().unwrap();
    for other in [Input, Frames, InputAndFrames, LaunchWitness, Capture] {
        let mut changed = s.clone();
        changed.policy.desktop_access = Some(other);
        assert_eq!(hash == changed.binding().unwrap(), access == other);
    }
    let mut invalid = s.clone();
    invalid.desktop = op::Desktop::Personal;
    assert!(invalid.binding().is_err());
    invalid = s.clone();
    invalid.policy.consent = op::AssistantConsent::AlwaysAllowWhileUnlocked;
    assert!(invalid.binding().is_err());
    invalid = s.clone();
    invalid.policy.window_access = Some(op::WindowAccess::Input);
    assert!(invalid.binding().is_err());
    assert!(owner.answer("admit", b'A', None).is_none());
    let Some(op::OwnerEvent::Granted(indicator, streams)) = owner.answer("active", b'V', None)
    else {
        panic!("not granted")
    };
    assert!(streams.commands.is_none() && streams.inspection.is_none() && streams.input.is_none());
    (owner, *indicator, streams.desktop.unwrap())
}

fn open(
    access: DesktopAccess,
) -> (
    Approval,
    op::Indicator,
    op::DesktopControl,
    op::DesktopStreams,
) {
    let (owner, indicator, desktop) = grant(access);
    let (ctrl, peers) = desktop.open(1, SEAT, DEVICE).unwrap();
    assert_eq!(
        (peers.input.is_some(), peers.frames.is_some()),
        (access.input(), access.pixels())
    );
    (owner, indicator, ctrl, peers)
}

#[test]
fn launch_is_separate() {
    let (_owner, _indicator, desktop) = grant(LaunchWitness);
    assert!(desktop.open(1, SEAT, DEVICE).is_err());
    #[cfg(feature = "operator-trial")]
    {
        let (_owner, _indicator, desktop) = grant(InputAndFrames);
        assert!(desktop.open_launch().is_err());
    }
}

#[cfg(feature = "operator-trial")]
#[test]
#[ignore = "requires SOPHIA_DESKTOP_C and SOPHIA_DESKTOP_RUST"]
fn independent_desktop_peers_stop_during_launch() {
    for key in ["SOPHIA_DESKTOP_C", "SOPHIA_DESKTOP_RUST"] {
        let (mut owner, _indicator, desktop) = grant(LaunchWitness);
        let (mut control, stream) = desktop.open_launch().unwrap();
        let peer = Command::new(std::env::var_os(key).unwrap())
            .env_clear()
            .arg("launch")
            .stdin(Stdio::from(OwnedFd::from(stream)))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut claimed = false;
        while !claimed {
            assert!(Instant::now() < deadline);
            control
                .turn(|| {
                    claimed = true;
                    None
                })
                .unwrap();
            std::thread::yield_now();
        }
        owner.seat.interrupt();
        assert!(
            control
                .turn(|| panic!("revoked preparation polled"))
                .is_err()
        );
        drop(control);
        let output = peer.wait_with_output().unwrap();
        assert!(!output.status.success() && output.stdout.is_empty());
    }
}

fn frame(second: bool) -> LiveCpuComposedFrame {
    let (width, height, [blue, green, red]) = if second {
        (32, 16, [0x44, 0x55, 0x66])
    } else {
        (64, 32, [0x11, 0x22, 0x33])
    };
    let paint = LiveCpuCompositionElementRef::Solid {
        opacity: 255,
        geometry: sophia_protocol::Rect {
            x: 0,
            y: 0,
            width,
            height,
        },
        color: sophia_engine::CompositorRgb8 { red, green, blue },
    };
    let mut image = compose_live_cpu_display_list_frame(
        sophia_protocol::Size { width, height },
        &[paint],
        None,
    )
    .unwrap()
    .frame;
    // Both peers must see opaque pixels even when the unused byte is dirty.
    Arc::make_mut(&mut image.bytes)[3] = 0x7e;
    image
}

#[test]
fn separate_permissions_and_coverage() {
    let [a, _] = heads();
    let (_owner, _indicator, mut control, _peers) = open(Capture);
    control.publish(1, &a.head, &frame(false)).unwrap();
    assert!(control.resync(2).is_err());
    assert!(control.pump().is_err());
    let (_owner, _indicator, mut control, _peers) = open(Input);
    assert!(control.publish(1, &a.head, &frame(false)).is_err());
    assert!(control.pump().is_err());
    let (_owner, _indicator, mut control, _peers) = open(Frames);
    control.publish(1, &a.head, &frame(false)).unwrap();
    let mut head = Desktop::new(4);
    head.head.policy_visible = true;
    assert!(control.publish(1, &head.head, &frame(false)).is_err());
    let (_owner, _indicator, mut control, _peers) = open(Frames);
    assert!(control.commit(&[head.scene()]).is_err());
    head.head.policy_visible = false;
    assert!(control.pump().is_err());
    let (_owner, indicator, mut control, _peers) = open(InputAndFrames);
    drop(indicator);
    assert!(control.pump().is_err());
}

/// Reads one picture as the disposable agent does: four chunks at a time,
/// within its four seconds.
#[cfg(feature = "operator-trial")]
fn picture(stream: UnixStream, path: &[u8]) -> Option<usize> {
    use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
    let end = Instant::now() + Duration::from_secs(4);
    let limits = PipelineLimits {
        msize: 8192,
        max_outstanding: 4,
        max_fids: 2,
        max_buffered_input: 32768,
        max_buffered_output: 8192,
    };
    let mut wire = Pipeline::over(stream, limits, Duration::from_secs(1)).ok()?;
    let (tag, root) = wire.attach(b"", b"").ok()?;
    wire.wait(tag, end).ok()?;
    let (tag, fid) = wire.walk(root, &[path]).ok()?;
    wire.wait(tag, end).ok()?;
    let tag = wire.lopen(fid, 0).ok()?;
    wire.wait(tag, end).ok()?;
    let tag = wire.read(fid, 0, 48).ok()?;
    let Reply::Read(header) = wire.wait(tag, end).ok()? else {
        return None;
    };
    let word = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
    let (serial, size) = (word(24), word(32) * word(36));
    let mut seen = 0;
    for offsets in (0..size).step_by(4096).collect::<Vec<_>>().chunks(4) {
        let tags: Vec<_> = offsets
            .iter()
            .map(|at| wire.read(fid, u64::from(serial) << 32 | u64::from(*at), 4096))
            .collect::<Result<_, _>>()
            .ok()?;
        for tag in tags {
            let Reply::Read(data) = wire.wait(tag, end).ok()? else {
                return None;
            };
            seen += data.len();
        }
    }
    Some(seen)
}

#[cfg(feature = "operator-trial")]
#[test]
fn two_quiet_windows_deliver_a_whole_picture_before_the_reader_gives_up() {
    use crate::live_session::operator_trial::FrameReader;
    let size = sophia_protocol::Size {
        width: 1280,
        height: 720,
    };
    let image = compose_live_cpu_display_list_frame(size, &[], None)
        .unwrap()
        .frame;
    let application = admission(1, 2);
    let [a, b] = [101, 102].map(|id| Target {
        surface: SurfaceId::new(id, 1),
        application,
    });
    let desktop = Desktop::with_windows(a, b);
    for (access, path) in [(Capture, &b"capture-v1"[..]), (Frames, b"frames-v1")] {
        let (mut owner, _indicator, grant) = grant(access);
        let (mut reader, streams) = FrameReader::open(grant, access, None, false).unwrap();
        let wake = sophia_wake::Wake::new().unwrap();
        let notifier = wake.notifier();
        reader.composed(std::slice::from_ref(&desktop.head), Some(&image));
        let client = std::thread::spawn(move || picture(streams.frames.unwrap(), path));
        while !client.is_finished() {
            wake.clear().unwrap();
            if reader
                .turn(
                    Some(desktop.scene()),
                    &mut owner.seat,
                    false,
                    Some(&notifier),
                )
                .is_err()
            {
                break; // The client closed its stream.
            }
            // With no application damage the owner loop turns this often.
            wake.wait(Some(Instant::now() + Duration::from_millis(25)))
                .unwrap();
        }
        assert_eq!(client.join().unwrap(), Some(1280 * 720 * 4), "{access:?}");
    }
}

fn heads() -> [Desktop; 2] {
    let mut a = Desktop::new(4);
    let mut b = Desktop::with_windows(
        Target {
            surface: SurfaceId::new(103, 1),
            application: admission(3, 6),
        },
        Target {
            surface: SurfaceId::new(104, 1),
            application: admission(4, 7),
        },
    );
    b.focus = InputFocusState::new();
    for (d, id, epoch) in [(&mut a, 1, 11), (&mut b, 2, 21)] {
        d.head.output = OutputId::from_raw(id);
        d.head.epoch = epoch;
        for layer in &mut d.head.layers {
            layer.output = Some(d.head.output);
        }
    }
    [a, b]
}

#[test]
#[ignore = "requires SOPHIA_DESKTOP_C and SOPHIA_DESKTOP_RUST"]
fn independent_desktop_peers() {
    let paths = ["SOPHIA_DESKTOP_C", "SOPHIA_DESKTOP_RUST"].map(|k| std::env::var_os(k).unwrap());
    for input in &paths {
        run(input, None);
        for stream in &paths {
            run(input, Some(stream));
        }
    }
}

fn run(input: &std::ffi::OsStr, stream: Option<&std::ffi::OsStr>) {
    use InputEventKind::*;
    let [a, b] = heads();
    let access = if stream.is_some() {
        InputAndFrames
    } else {
        Input
    };
    let (mut owner, _indicator, mut control, peers) = open(access);
    assert_eq!(peers.frames.is_some(), stream.is_some());
    let mut roles = vec![(input, "input", peers.input.unwrap())];
    if let Some(path) = stream {
        control.publish(1, &a.head, &frame(false)).unwrap();
        roles.push((path, "frames", peers.frames.unwrap()));
    }
    let (tx, rx) = mpsc::channel();
    let mut children: Vec<_> = roles
        .into_iter()
        .map(|(path, role, socket)| {
            let mut child = Command::new(path)
                .env_clear()
                .arg(role)
                .stdin(Stdio::from(OwnedFd::from(socket)))
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let out = child.stdout.take().unwrap();
            let sender = tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if sender.send(line).is_err() {
                        break;
                    }
                }
            });
            child
        })
        .collect();
    drop(tx);
    let expected = [
        (
            a.target,
            Key {
                keycode: 30,
                pressed: true,
            },
            0,
            0,
        ),
        (
            a.target,
            Key {
                keycode: 30,
                pressed: false,
            },
            0,
            0,
        ),
        (a.other, PointerMotion, 12, 34),
        (b.other, PointerMotion, 8, 10),
        (
            b.other,
            PointerAxis {
                horizontal_v120: 0,
                vertical_v120: 120,
            },
            8,
            10,
        ),
        (
            b.other,
            PointerButton {
                button: 272,
                pressed: true,
            },
            8,
            10,
        ),
        (b.other, PointerMotion, 10, 12),
        (
            b.other,
            PointerButton {
                button: 272,
                pressed: false,
            },
            10,
            12,
        ),
    ];
    let mut next = 0;
    let (mut acted, mut read, mut changed, mut done) = (false, false, false, false);
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && !done {
        if !changed {
            if let Some((serial, result)) = control.commit(&[a.scene(), b.scene()]).unwrap() {
                assert_eq!((serial, result), (next as u64 + 1, Outcome::Applied));
                let (target, event) = control.take().unwrap();
                assert_eq!((target, event.kind, event.x, event.y), expected[next]);
                next += 1;
            }
        } else {
            control.pump().unwrap();
        }
        for msg in rx.try_iter() {
            match msg.as_str() {
                "desktop_peer input pass" => {
                    acted = true;
                    done = stream.is_none();
                }
                "desktop_peer frames first" if stream.is_some() => read = true,
                "desktop_peer frames pass" if changed => done = true,
                _ => panic!("unexpected response"),
            }
        }
        if acted && read && !changed {
            control.publish(1, &a.head, &frame(false)).unwrap();
            control.resync(2).unwrap();
            let mut changed_head = b.head.clone();
            changed_head.epoch = 22;
            control.publish(2, &changed_head, &frame(true)).unwrap();
            changed = true;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    owner.seat.stop_current();
    assert!(control.pump().is_err());
    assert!(control.take().is_none());
    let statuses: Vec<_> = children
        .iter_mut()
        .map(|child| child.wait().unwrap())
        .collect();
    assert!(statuses.iter().all(|s| s.success()) && done);
    assert_eq!(next, 8);
}

#[test]
fn local_stop_releases_drag_and_discards_queued_motion_with_stalled_reader() {
    stalled_reader(Interruption::StopDrag);
}

#[test]
fn session_lock_releases_holds_and_discards_pending_input_across_unlock() {
    stalled_reader(Interruption::LockKey);
    stalled_reader(Interruption::LockDrag);
}

enum Interruption {
    StopDrag,
    LockKey,
    LockDrag,
}

fn stalled_reader(interruption: Interruption) {
    use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
    let key = matches!(interruption, Interruption::LockKey);
    let [a, b] = heads();
    let (mut owner, indicator, mut control, peers) = open(InputAndFrames);
    control.publish(1, &a.head, &frame(false)).unwrap();
    let end = Instant::now() + Duration::from_secs(6);
    let peer = std::thread::spawn(move || {
        let connect = |stream, name: &[u8], flags| {
            let limits = PipelineLimits {
                msize: 8192,
                max_outstanding: 2,
                max_fids: 2,
                max_buffered_input: 16384,
                max_buffered_output: 8192,
            };
            let mut p = Pipeline::over(stream, limits, Duration::from_secs(2)).unwrap();
            let (t, r) = p.attach(b"", b"").unwrap();
            assert!(matches!(p.wait(t, end).unwrap(), Reply::Attach(_)));
            let (t, f) = p.walk(r, &[name]).unwrap();
            assert!(matches!(p.wait(t,end).unwrap(),Reply::Walk(q) if q.len()==1));
            let t = p.lopen(f, flags).unwrap();
            assert!(matches!(p.wait(t, end).unwrap(), Reply::Lopen { .. }));
            (p, f)
        };
        let (mut frames, file) = connect(peers.frames.unwrap(), b"frames-v1", 0);
        let t = frames.read(file, 0, 48).unwrap();
        assert!(matches!(frames.wait(t,end).unwrap(),Reply::Read(h) if h.len()==48));
        // Leave the first frame pinned and both payload replies unread.
        frames.read(file, 1 << 32, 4096).unwrap();
        frames.read(file, (1 << 32) + 4096, 4096).unwrap();
        frames.poll().unwrap();

        let (mut input, f) = connect(peers.input.unwrap(), b"input-v1", 2);
        for press in [true, false] {
            let mut event = [0u8; 48];
            event[1] = u8::from(press);
            event[8] = 1;
            if key {
                event[0] = 1;
                event[4] = 30;
                event[16] = 11;
                event[24] = 1;
            } else {
                event[0] = if press { 2 } else { 3 };
                if press {
                    event[4..8].copy_from_slice(&272u32.to_le_bytes());
                }
                event[16] = 21;
                event[24] = 2;
                event[32] = if press { 10 } else { 11 };
                event[36] = 11;
            }
            let t = input.write(f, 0, &event).unwrap();
            assert!(matches!(input.wait(t, end).unwrap(), Reply::Write(48)));
            if press {
                let t = input.read(f, 0, 16).unwrap();
                assert!(
                    matches!(input.wait(t,end).unwrap(),Reply::Read(d) if d[8..]==[1,0,0,0,0,0,0,0])
                );
            }
        }
        (frames, input)
    });
    let scenes = [a.scene(), b.scene()];
    let expected = if key { a.target } else { b.other };
    let kind = |pressed| {
        if key {
            InputEventKind::Key {
                keycode: 30,
                pressed,
            }
        } else {
            InputEventKind::PointerButton {
                button: 272,
                pressed,
            }
        }
    };
    let mut pressed = false;
    while !peer.is_finished() && Instant::now() < end {
        if pressed {
            control.pump().unwrap();
        } else if let Some(result) = control.commit(&scenes).unwrap() {
            assert_eq!(result, (1, Outcome::Applied));
            let (target, down) = control.take().unwrap();
            assert_eq!((target, down.kind), (expected, kind(true)));
            pressed = true;
            let image = frame(false);
            for _ in 0..256 {
                control.publish(1, &a.head, &image).unwrap();
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let _held = peer.join().unwrap();
    assert!(pressed);
    match interruption {
        Interruption::StopDrag => assert!(owner.seat.stop_current()),
        _ => owner.lock_round_trip(&indicator, || {}),
    }
    assert!(control.commit(&scenes).is_err());
    let (target, up) = control.take().unwrap();
    assert_eq!((target, up.kind), (expected, kind(false)));
    assert_eq!((up.x, up.y), if key { (0, 0) } else { (10, 11) });
    assert!(control.take().is_none());
    assert!(control.pump().is_err());
    assert!(!owner.seat.needs_notice());
}

#[cfg(any(feature = "remote-login", feature = "operator-trial"))]
#[path = "operator_remote_view.rs"]
mod remote_view;

mod locked_repaint;
