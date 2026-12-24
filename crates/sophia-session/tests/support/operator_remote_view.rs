//! The locked holder's view on a private X server and socket pairs.
//! Grants come from the disposable trial owner. No lock or display runs here.
use super::*;
use op::remote::View;
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;
use std::num::NonZeroU64;

const WAIT: Duration = Duration::from_secs(5);

/// One preassigned stream, driven from its own thread.
struct Wire(Pipeline, Fid);

impl Wire {
    fn open(stream: UnixStream, name: &[u8], flags: u32) -> Self {
        let limits = PipelineLimits {
            msize: 8192,
            max_outstanding: 2,
            max_fids: 2,
            max_buffered_output: 8192,
            max_buffered_input: 8192,
        };
        let mut wire = Pipeline::over(stream, limits, WAIT).unwrap();
        let end = Instant::now() + WAIT;
        let (tag, root) = wire.attach(b"", b"").unwrap();
        assert!(matches!(wire.wait(tag, end).unwrap(), Reply::Attach(_)));
        let (tag, file) = wire.walk(root, &[name]).unwrap();
        assert!(matches!(wire.wait(tag, end).unwrap(), Reply::Walk(q) if q.len() == 1));
        let tag = wire.lopen(file, flags).unwrap();
        assert!(matches!(wire.wait(tag, end).unwrap(), Reply::Lopen { .. }));
        Self(wire, file)
    }

    fn read(&mut self, offset: u64, count: u32) -> Vec<u8> {
        let tag = self.0.read(self.1, offset, count).unwrap();
        match self.0.wait(tag, Instant::now() + WAIT).unwrap() {
            Reply::Read(data) => data,
            _ => panic!("read refused"),
        }
    }

    /// Submit on topology 1, scene 5 and output 1, as every fixture uses.
    fn submit(&mut self, kind: u8, pressed: bool, code: u32, x: i32, y: i32) {
        let mut record = vec![kind, u8::from(pressed), 0, 0];
        record.extend(code.to_le_bytes());
        for id in [1u64, 5, 1] {
            record.extend(id.to_le_bytes());
        }
        for n in [x, y, 0, 0] {
            record.extend(n.to_le_bytes());
        }
        let tag = self.0.write(self.1, 0, &record).unwrap();
        let reply = self.0.wait(tag, Instant::now() + WAIT).unwrap();
        assert!(matches!(reply, Reply::Write(48)));
    }

    fn applied(&mut self, serial: u64) {
        let result = self.read(0, 16);
        assert_eq!(result[..8], serial.to_le_bytes());
        assert_eq!(result[8..], [1, 0, 0, 0, 0, 0, 0, 0]);
    }
}

fn topology(n: u64) -> NonZeroU64 {
    NonZeroU64::new(n).unwrap()
}

/// Publish once, then serve the cached view until the peer finishes.
fn serve(
    view: &mut View,
    control: &mut op::DesktopControl,
    desktop: &Desktop,
    peer: impl FnOnce() -> Wire + Send + 'static,
) {
    let image = frame(false);
    view.turn(control, topology(1), desktop.scene(), Some(&image))
        .unwrap();
    let peer = std::thread::spawn(peer);
    let end = Instant::now() + 2 * WAIT;
    while !peer.is_finished() {
        assert!(Instant::now() < end, "peer stalled");
        view.turn(control, topology(1), desktop.scene(), None)
            .unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
    // Keep the peer socket open through the last owner turn, even after the thread exits.
    let _wire = peer.join().unwrap();
    assert!(
        view.turn(control, topology(1), desktop.scene(), None)
            .unwrap()
            .is_none()
    );
}

#[test]
fn frames_need_no_window_binding() {
    let desktop = Desktop::new(4);
    let (_owner, _indicator, mut control, peers) = open(Frames);
    assert!(peers.input.is_none());
    let stream = peers.frames.unwrap();
    serve(&mut View::new(None), &mut control, &desktop, || {
        let mut wire = Wire::open(stream, b"frames-v1", 0);
        let header = wire.read(0, 48);
        assert_eq!(header[..8], 1u64.to_le_bytes());
        assert_eq!(header[8..16], 5u64.to_le_bytes());
        assert_eq!(header[28..32], 64u32.to_le_bytes());
        let serial = u32::from_le_bytes(header[24..28].try_into().unwrap());
        // The cached turns published nothing newer.
        assert_eq!(serial, 1);
        let pixels = wire.read(u64::from(serial) << 32, 8);
        assert_eq!(pixels, [0x11, 0x22, 0x33, 255, 0x11, 0x22, 0x33, 255]);
        wire
    });
}

#[test]
fn input_without_an_ingress_reaches_nothing() {
    let (app, _windows) = x_fixture::Fixture::start(true);
    let desktop = Desktop::with_windows(app.target, app.other);
    let (_owner, _indicator, mut control, peers) = open(InputAndFrames);
    let stream = peers.input.unwrap();
    let _frames = peers.frames;
    serve(&mut View::new(None), &mut control, &desktop, || {
        let mut wire = Wire::open(stream, b"input-v1", 2);
        wire.submit(1, true, 30, 0, 0);
        std::thread::sleep(Duration::from_millis(50));
        wire
    });
    app.verify(Case::Grab);
}

#[test]
fn input_reaches_the_pinned_window_and_stop_releases_it() {
    let (app, windows) = x_fixture::Fixture::start(true);
    let (mut windows, epoch) = windows.unwrap();
    let desktop = Desktop::with_windows(app.target, app.other);
    let (_owner, _indicator, mut control, peers) = open(InputAndFrames);
    let stream = peers.input.unwrap();
    let _frames = peers.frames;
    let mut view = View::new(Some(windows.take(epoch).unwrap()));
    serve(&mut view, &mut control, &desktop, || {
        let mut wire = Wire::open(stream, b"input-v1", 2);
        wire.submit(1, true, 30, 0, 0);
        wire.applied(1);
        wire.submit(1, false, 30, 0, 0);
        wire.applied(2);
        wire.submit(2, true, 272, 112, 34);
        wire.applied(3);
        wire
    });
    let end = Instant::now() + WAIT;
    while !control.stop() {
        assert!(Instant::now() < end, "release stuck");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        view.turn(&mut control, topology(1), desktop.scene(), None)
            .is_err()
    );
    // The key pair, the press and only the release that stop owed.
    app.verify(Case::LockDrag);
}

#[test]
fn a_session_grab_ends_input_but_not_frames() {
    for pointer in [false, true] {
        let (app, windows) = x_fixture::Fixture::start(true);
        let (mut windows, epoch) = windows.unwrap();
        let desktop = Desktop::with_windows(app.target, app.other);
        let image = frame(false);
        let grabbed = || {
            let mut scene = desktop.scene();
            if pointer {
                scene.pointer_grab = Some(app.target.surface);
            } else {
                scene.keyboard_grab = Some(app.target.surface);
            }
            scene
        };
        let (_owner, _indicator, mut control, _peers) = open(InputAndFrames);
        let mut view = View::new(Some(windows.take(epoch).unwrap()));
        view.turn(&mut control, topology(1), desktop.scene(), Some(&image))
            .unwrap();
        assert!(
            view.turn(&mut control, topology(1), grabbed(), None)
                .is_err()
        );
        assert!(control.pump().is_err());
        app.verify(Case::Grab);

        let (_owner, _indicator, mut control, _peers) = open(Frames);
        View::new(None)
            .turn(&mut control, topology(1), grabbed(), Some(&image))
            .unwrap();
    }
}

#[test]
fn an_unclear_scene_ends_the_holder() {
    type Change = fn(&mut Desktop);
    let cases: [(&str, Change); 17] = [
        ("second namespace", |d| *d = Desktop::new(6)),
        ("unrouted", |d| d.layout.client_routes = Default::default()),
        ("hidden window", |d| {
            d.head.layers.pop();
        }),
        ("uncommitted layer", |d| {
            d.committed.pop();
        }),
        ("repeated layer", |d| {
            d.head.layers[1] = d.head.layers[0].clone()
        }),
        ("repeated window", |d| {
            d.committed[1] = d.committed[0].clone()
        }),
        ("empty", |d| {
            d.head.layers.clear();
            d.committed.clear();
        }),
        ("layer namespace", |d| d.head.layers[1].namespace = None),
        ("other output", |d| {
            d.head.layers[1].output = Some(OutputId::from_raw(2))
        }),
        ("translucent", |d| d.head.layers[1].opacity = 0.5),
        ("moved", |d| d.head.layers[1].geometry.x += 1),
        ("cropped", |d| {
            d.head.layers[1].crop = Some(d.head.layers[1].geometry)
        }),
        ("chrome", |d| {
            d.head.chrome_occlusion = Some(d.head.layers[0].geometry)
        }),
        ("policy", |d| d.head.policy_visible = true),
        ("keyboard scope", |d| {
            d.head.presented_keyboard = PresentedKeyboardScope::Modal
        }),
        ("incomplete", |d| d.head.frame_completed = false),
        ("no epoch", |d| d.head.epoch = 0),
    ];
    let image = frame(false);
    for (name, change) in cases {
        let mut desktop = Desktop::new(4);
        change(&mut desktop);
        let (_owner, _indicator, mut control, _peers) = open(Frames);
        let turn = View::new(None).turn(&mut control, topology(1), desktop.scene(), Some(&image));
        assert!(turn.is_err() && control.pump().is_err(), "{name}");
    }
    let (_owner, _indicator, mut control, _peers) = open(Frames);
    let turn = View::new(None).turn(&mut control, topology(1), Desktop::new(4).scene(), None);
    assert!(turn.is_err() && control.pump().is_err(), "no image yet");
}

#[test]
fn repaints_keep_the_route_epoch_and_layout_changes_need_a_new_one() {
    // Whether the turn brings an image, on which topology, and if it holds.
    type Change = fn(&mut Desktop);
    let cases: [(&str, Change, bool, u64, bool); 14] = [
        ("cached", |_| (), false, 1, true),
        (
            "application repainted after a press",
            |d| {
                let layer = &mut d.head.layers[0];
                layer.generation += 1;
                layer.damage = sophia_protocol::Region::single(layer.geometry);
                layer.source = sophia_protocol::BufferSource::CpuBuffer { handle: 3 };
                d.committed[0] = CommittedSurfaceState::from_layer_snapshot(layer);
            },
            true,
            1,
            true,
        ),
        (
            "repaint without an image",
            |d| d.head.layers[0].generation += 1,
            false,
            1,
            false,
        ),
        (
            "changed input region on old epoch",
            |d| d.head.layers[0].input_region = Some(Default::default()),
            true,
            1,
            false,
        ),
        (
            "restacked on old epoch",
            |d| d.head.layers.swap(0, 1),
            true,
            1,
            false,
        ),
        (
            "restacked, moved and refocused",
            |d| {
                d.head.epoch += 1;
                d.head.layers.swap(0, 1);
                d.head.layers[0].geometry.x = 30;
                d.committed[1].geometry.x = 30;
                d.focus.focus_surface(SEAT, d.other.surface, &d.committed);
            },
            true,
            1,
            true,
        ),
        (
            "changed without image",
            |d| d.head.epoch += 1,
            false,
            1,
            false,
        ),
        ("older scene", |d| d.head.epoch -= 1, true, 1, false),
        ("topology", |_| (), true, 2, false),
        (
            "output",
            |d| {
                d.head.output = OutputId::from_raw(2);
                for layer in &mut d.head.layers {
                    layer.output = None;
                }
            },
            true,
            1,
            false,
        ),
        (
            "removed",
            |d| {
                d.head.layers.pop();
                d.committed.pop();
            },
            true,
            1,
            false,
        ),
        (
            "replaced",
            |d| {
                let next = Target {
                    surface: SurfaceId::new(102, 2),
                    ..d.other
                };
                *d = Desktop::with_windows(d.target, next);
            },
            true,
            1,
            false,
        ),
        (
            "admitted again",
            |d| {
                let next = Target {
                    application: admission(3, 4),
                    ..d.other
                };
                *d = Desktop::with_windows(d.target, next);
            },
            true,
            1,
            false,
        ),
        (
            "added",
            |d| {
                let layer = add_surface(
                    &mut d.layout,
                    SurfaceId::new(103, 1),
                    d.target.application,
                    200,
                );
                d.committed
                    .push(CommittedSurfaceState::from_layer_snapshot(&layer));
                d.head.layers.push(layer);
            },
            true,
            1,
            false,
        ),
    ];
    let image = frame(false);
    for (name, change, fresh, on, holds) in cases {
        let mut desktop = Desktop::new(4);
        let (_owner, _indicator, mut control, _peers) = open(Frames);
        let mut view = View::new(None);
        view.turn(&mut control, topology(1), desktop.scene(), Some(&image))
            .unwrap();
        change(&mut desktop);
        let turn = view.turn(
            &mut control,
            topology(on),
            desktop.scene(),
            fresh.then_some(&image),
        );
        assert_eq!(
            (turn.is_ok(), control.pump().is_ok()),
            (holds, holds),
            "{name}"
        );
    }
}
