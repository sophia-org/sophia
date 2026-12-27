//! Synthetic pointer input stays in the injector's namespace (t473).
//!
//! Two X clients in two namespaces, each with one window, behind the injection
//! policy and the pointer scene a live session uses.
use super::*;
use crate::live_session::x_frontend::xtest::{
    LiveXTestEvidence, LiveXTestInjectionPolicy, LiveXTestPointerScene, startup_switch,
};
use sophia_protocol::{ClientAdmissionId, NamespaceContext, NamespaceId};
use sophia_x_authority::*;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask, InputFocus,
    WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::{DefaultStream, RustConnection};

const WAIT: Duration = Duration::from_secs(5);
/// Inside the injector's own window, the other namespace's, and neither.
const HOME: i16 = 50;
const ABROAD: i16 = 150;
const BARE: i16 = 250;
const MOTION: u8 = 6;
const PRESS: u8 = 4;
const RELEASE: u8 = 5;
const KEY: u8 = 2;

struct InOrder([ClientAdmissionContext; 2], AtomicUsize);

impl XServerFrontendAdmissionPolicy for InOrder {
    fn admit(
        &self,
        _: XServerFrontendAdmissionRequest,
    ) -> Result<ClientAdmissionContext, XServerFrontendAdmissionError> {
        self.0
            .get(self.1.fetch_add(1, Ordering::AcqRel))
            .copied()
            .ok_or(XServerFrontendAdmissionError::Denied)
    }

    fn revoke(&self, _: ClientAdmissionContext) -> Result<(), XServerFrontendAdmissionError> {
        Ok(())
    }
}

/// The event, whether at the own window, and the root x.
type Heard = (u8, bool, i16);
type Step = (u8, u8, i16);

struct Peer {
    x: RustConnection<DefaultStream>,
    root: u32,
    window: u32,
}

impl Peer {
    fn sync(&self) {
        self.x.get_input_focus().unwrap().reply().unwrap();
    }

    fn fake(&self, kind: u8, detail: u8, x: i16) {
        self.x
            .xtest_fake_input(kind, detail, 0, self.root, x, 10, 0)
            .unwrap()
            .check()
            .unwrap();
    }

    fn pointer(&self) -> i16 {
        self.x
            .query_pointer(self.root)
            .unwrap()
            .reply()
            .unwrap()
            .root_x
    }

    fn heard(&self) -> Vec<Heard> {
        self.sync();
        let mut heard = Vec::new();
        while let Some(event) = self.x.poll_for_event().unwrap() {
            let (code, window, x) = match event {
                Event::KeyPress(e) | Event::KeyRelease(e) => (e.response_type, e.event, e.root_x),
                Event::ButtonPress(e) | Event::ButtonRelease(e) => {
                    (e.response_type, e.event, e.root_x)
                }
                Event::MotionNotify(e) => (e.response_type, e.event, e.root_x),
                Event::EnterNotify(e) | Event::LeaveNotify(e) => {
                    (e.response_type, e.event, e.root_x)
                }
                Event::Error(error) => panic!("X error: {error:?}"),
                _ => continue,
            };
            heard.push((code, window == self.window, x));
        }
        heard
    }
}

struct Desk {
    home: Peer,
    abroad: Peer,
    stop: mpsc::SyncSender<XServerFrontendServiceCommand>,
    server: Option<std::thread::JoinHandle<()>>,
    path: std::path::PathBuf,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self
            .stop
            .send(XServerFrontendServiceCommand::StopAndDisconnect);
        let ended = self.server.take().map(std::thread::JoinHandle::join);
        let _ = std::fs::remove_file(&self.path);
        if !std::thread::panicking() {
            ended.unwrap().unwrap();
        }
    }
}

impl Desk {
    fn new(profiles: [NamespaceProfile; 2]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "sxn-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let who = [(1, 4, profiles[0]), (2, 6, profiles[1])].map(|(client, id, profile)| {
            ClientAdmissionContext::new(
                ClientAdmissionId::from_raw(client),
                NamespaceContext::new(
                    NamespaceId::from_raw(id),
                    profile,
                    NamespaceCapabilities::NONE,
                )
                .unwrap(),
                admission(client, id).auth_provenance,
            )
            .unwrap()
        });
        let seat = sophia_protocol::SeatId::from_raw(1);
        let namespace = who[0].namespace.id;
        let scene = Arc::new(LiveXTestPointerScene::default());
        let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(32).unwrap());
        let mut standalone = None;
        let policy = LiveXTestInjectionPolicy {
            switch: startup_switch(seat, namespace, None, &mut standalone).unwrap(),
            namespace,
            seat,
            device: sophia_protocol::DeviceId::from_raw(9),
            sender: broker.routed_input_sender(),
            evidence: Arc::new(LiveXTestEvidence::default()),
            scene: scene.clone(),
        };
        let config = policy.install(
            XServerFrontendConfig::new_with_namespace_context(&path, who[0].namespace)
                .unwrap()
                .with_admission_policy(Arc::new(InOrder(who, AtomicUsize::new(0)))),
        );
        let (transactions, batches) = mpsc::sync_channel(128);
        let (stop, stopped) = mpsc::sync_channel(1);
        let server = std::thread::spawn(move || {
            // The injection seat ends its slots when it goes.
            let _standalone = standalone;
            run_x_server_frontend_routed_until_stopped(config, transactions, broker, stopped)
                .unwrap();
        });
        let end = std::time::Instant::now() + WAIT;
        let connect = || loop {
            match std::os::unix::net::UnixStream::connect(&path) {
                Ok(socket) => return socket,
                Err(error) => assert!(std::time::Instant::now() < end, "{error}"),
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        let mut layout = PersistentLiveLayout::default();
        let mut layers = Vec::new();
        let [home, abroad] = [0, 1].map(|at| {
            let left = i16::try_from(at * 100).unwrap();
            let (stream, _) = DefaultStream::from_unix_stream(connect()).unwrap();
            let x = RustConnection::connect_to_stream(stream, 0).unwrap();
            let root = x.setup().roots[0].root;
            let window = x.generate_id().unwrap();
            let mask = EventMask::KEY_PRESS
                | EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::POINTER_MOTION
                | EventMask::ENTER_WINDOW
                | EventMask::LEAVE_WINDOW;
            x.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                root,
                left,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(mask),
            )
            .unwrap()
            .check()
            .unwrap();
            x.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(mask))
                .unwrap()
                .check()
                .unwrap();
            x.map_window(window).unwrap().check().unwrap();
            let surface = loop {
                let batch = batches.recv_timeout(WAIT).unwrap();
                let fact = batch.surface_presentations.iter().find(|fact| fact.mapped);
                if let Some(fact) = fact {
                    break fact.surface;
                }
            };
            layers.push(add_surface(&mut layout, surface, who[at], i32::from(left)));
            Peer { x, root, window }
        });
        assert_ne!(layers[0].surface, layers[1].surface);
        let bounds = Rect {
            x: 0,
            y: 0,
            width: 300,
            height: 100,
        };
        scene.publish(&[(OutputId::from_raw(1), bounds)], &[projection(layers)]);
        Self {
            home,
            abroad,
            stop,
            server: Some(server),
            path,
        }
    }

    fn focus(&self, window: u32) {
        self.home
            .x
            .set_input_focus(InputFocus::POINTER_ROOT, window, x11rb::CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
        self.home.heard();
    }

    /// Plays `steps`, then: what home heard, what was heard abroad, and where
    /// the pointer is for each.
    fn play(&self, steps: &[Step]) -> [(Vec<Heard>, i16); 2] {
        for &(kind, detail, x) in steps {
            self.home.fake(kind, detail, x);
        }
        self.home.sync();
        // Nothing orders another connection's events before this.
        std::thread::sleep(Duration::from_millis(30));
        [&self.home, &self.abroad].map(|peer| (peer.heard(), peer.pointer()))
    }
}

/// Over a window of another namespace the pointer is over the bare root of its
/// own: the same is heard at home, the position is kept, and nothing arrives
/// abroad. A button that is down keeps its window until the release.
#[test]
fn synthetic_pointer_input_reaches_only_the_injectors_namespace() {
    use NamespaceProfile::{ClassicShared, Confined};
    let drag = |to| {
        vec![
            (MOTION, 0, HOME),
            (PRESS, 1, 0),
            (MOTION, 0, to),
            (RELEASE, 1, 0),
        ]
    };
    let click = [(PRESS, 1, 0), (RELEASE, 1, 0)];
    type Script<'a> = (&'a str, &'a dyn Fn(i16) -> Vec<Step>);
    let scripts: [Script; 5] = [
        ("motion", &|to| vec![(MOTION, 0, to)]),
        ("key", &|to| vec![(MOTION, 0, to), (KEY, 38, 0)]),
        ("click", &|to| [&[(MOTION, 0, to)], &click[..]].concat()),
        ("drag", &drag),
        ("click after a drag", &|to| [&drag(to), &click[..]].concat()),
    ];
    for profiles in [
        [Confined, Confined],
        [ClassicShared, Confined],
        [Confined, ClassicShared],
    ] {
        for on_root in [false, true] {
            for (name, script) in &scripts {
                let case = format!("{name}, {profiles:?}, focus on the root: {on_root}");
                let [over_root, over_abroad] = [BARE, ABROAD].map(|to| {
                    let desk = Desk::new(profiles);
                    desk.focus(if on_root {
                        desk.home.root
                    } else {
                        desk.home.window
                    });
                    let [(mut home, pointer), abroad] = desk.play(&script(to));
                    assert_eq!(abroad, (vec![], 0), "abroad: {case}");
                    assert_eq!(pointer, to, "position: {case}");
                    for (_, _, x) in &mut home {
                        *x -= if *x == to { to } else { 0 };
                    }
                    home
                });
                assert!(!over_root.is_empty(), "{case}");
                assert_eq!(over_abroad, over_root, "{case}");
                if *name == "drag" && !on_root {
                    let buttons: Vec<_> = over_abroad
                        .into_iter()
                        .filter(|(code, ..)| [PRESS, RELEASE].contains(code))
                        .collect();
                    assert_eq!(buttons, [(PRESS, true, HOME), (RELEASE, true, 0)], "{case}");
                }
            }
        }
    }
}

/// A window of another namespace, or of none, is not clicked through.
#[test]
fn a_window_above_covers_the_injectors_own() {
    let (seat, device) = (
        sophia_protocol::SeatId::from_raw(1),
        sophia_protocol::DeviceId::from_raw(9),
    );
    let mut layout = PersistentLiveLayout::default();
    let (own, above) = (SurfaceId::new(201, 1), SurfaceId::new(202, 1));
    let below = add_surface(&mut layout, own, admission(1, 4), 0);
    let mut cover = add_surface(&mut layout, above, admission(2, 6), 0);
    let at = Point { x: 10.0, y: 10.0 };
    for (namespace, target) in [
        (Some(NamespaceId::from_raw(6)), ROOT_POINTER_SURFACE),
        (None, ROOT_POINTER_SURFACE),
        (Some(NamespaceId::from_raw(4)), above),
    ] {
        cover.namespace = namespace;
        let scene = LiveXTestPointerScene::default();
        let bounds = Rect {
            x: 0,
            y: 0,
            width: 300,
            height: 100,
        };
        let layers = vec![below.clone(), cover.clone()];
        scene.publish(&[(OutputId::from_raw(1), bounds)], &[projection(layers)]);
        let own = NamespaceId::from_raw(4);
        let hit = scene.route_motion(seat, device, own, ROOT_POINTER_SURFACE, at, at);
        assert_eq!(hit, (target, at), "{namespace:?}");
        let pressed = scene.route_button(seat, device, own, ROOT_POINTER_SURFACE, 1, true, at, at);
        assert_eq!(pressed, (target, at), "{namespace:?}");
    }
}
