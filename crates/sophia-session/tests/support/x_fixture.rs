//! Two top-level windows on a disposable X frontend with a private socket.
use super::Case;
use sophia_9p_authority::driver::Target;
use sophia_protocol::{ClientAdmissionContext, LayoutNodeKind, SurfaceId};
use sophia_x_authority::*;
use std::os::unix::{fs::DirBuilderExt, net::UnixStream};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc,
};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, EventMask, InputFocus, WindowClass};
use x11rb::rust_connection::{DefaultStream, RustConnection};

const WAIT: Duration = Duration::from_secs(5);

/// (core event code, detail, event_x, event_y, state) in SDK order: key 30
/// down and up, then a left-button drag from (12, 34) to (-1, 0).
const EVENTS: [(u8, u8, i16, i16, u16); 5] = [
    (2, 38, 0, 0, 0),
    (3, 38, 0, 0, 0),
    (4, 1, 12, 34, 0),
    (6, 0, -1, 0, 256),
    (5, 1, -1, 0, 256),
];

/// Admits the fixture's own connection and nothing after it.
struct AdmitOnce(ClientAdmissionContext, AtomicBool);

impl XServerFrontendAdmissionPolicy for AdmitOnce {
    fn admit(
        &self,
        request: XServerFrontendAdmissionRequest,
    ) -> Result<ClientAdmissionContext, XServerFrontendAdmissionError> {
        if request
            .peer_credentials
            .is_none_or(|peer| peer.process_id != std::process::id())
            || self.1.swap(true, Ordering::AcqRel)
        {
            return Err(XServerFrontendAdmissionError::Denied);
        }
        Ok(self.0)
    }

    fn revoke(&self, _: ClientAdmissionContext) -> Result<(), XServerFrontendAdmissionError> {
        Ok(())
    }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Server {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            if !std::thread::panicking() {
                result.unwrap();
            }
        }
    }
}

// Fields drop in this order: the client closes, the server stops and joins,
// then the socket directory goes.
pub(super) struct Fixture {
    x: RustConnection<DefaultStream>,
    window: u32,
    pub(super) target: Target,
    pub(super) other: Target,
    pub(super) ingress: Option<XWindowIngress>,
    timer: Option<(mpsc::Sender<()>, std::thread::JoinHandle<()>)>,
    _server: Server,
    _scratch: Scratch,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some((done, timer)) = self.timer.take() {
            drop(done);
            let _ = timer.join();
        }
    }
}

impl Fixture {
    pub(super) fn new() -> Self {
        Self::start(false).0
    }

    pub(super) fn start(locked: bool) -> (Self, Option<(XOffscreenWindows, u64)>) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let directory = std::env::temp_dir().join(format!(
            "swd-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .unwrap();
        let scratch = Scratch(directory);
        let socket = scratch.0.join("x");
        let application = super::super::admission(1, 4);
        let mut frontend = XServerFrontend::bind_exclusive(
            XServerFrontendConfig::new_with_namespace_context(&socket, application.namespace)
                .unwrap()
                .with_admission_policy(Arc::new(AdmitOnce(application, AtomicBool::new(false)))),
        )
        .unwrap();
        let (found, surfaces) = mpsc::sync_channel(1);
        let observer: Arc<X11CoreTraceObserver> = Arc::new(move |trace| {
            if let Some(batch) = observed_batch_from_dispatch_observation(&trace) {
                for fact in &batch.surface_presentations {
                    if fact.mapped
                        && fact.kind == LayoutNodeKind::Toplevel
                        && batch
                            .surface_routes
                            .iter()
                            .any(|r| r.surface == fact.surface && r.admission == Some(application))
                    {
                        let _ = found.try_send(fact.surface);
                    }
                }
            }
            Ok(None)
        });
        let (ready, ingress) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let server = Server {
            stop,
            thread: Some(std::thread::spawn(move || {
                let mut broker =
                    XServerFrontendRouteBroker::new(std::num::NonZeroUsize::new(8).unwrap());
                // The owner holds the ingress before any client is admitted.
                let windows = locked.then(|| {
                    let sender = broker.routed_input_sender();
                    sender.set_synthetic_admitted(false);
                    (broker.offscreen_windows(), sender.control_epoch())
                });
                ready.send((broker.window_ingress(), windows)).unwrap();
                let served = (|| -> Result<(), String> {
                    while !stopping.load(Ordering::Acquire) {
                        frontend
                            .try_serve_next_concurrently_routed_traced(&broker, observer.clone())
                            .map_err(|e| e.to_string())?;
                        broker.route_pending().map_err(|e| e.to_string())?;
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Ok(())
                })();
                // Close the client's socket before reporting, so a failed
                // server ends the client's wait instead of hanging it.
                let _ = frontend.shutdown_all_client_workers();
                let _ = frontend.wait_for_clients();
                served.unwrap();
            })),
        };
        let (ingress, windows) = ingress.recv_timeout(WAIT).unwrap();

        let socket = UnixStream::connect(&socket).unwrap();
        let guard = socket.try_clone().unwrap();
        let (done, wait) = mpsc::channel::<()>();
        let timer = std::thread::spawn(move || {
            if matches!(
                wait.recv_timeout(4 * WAIT),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                let _ = guard.shutdown(std::net::Shutdown::Both);
            }
        });
        let (stream, _) = DefaultStream::from_unix_stream(socket).unwrap();
        let x = RustConnection::connect_to_stream(stream, 0).unwrap();
        let create = |left| {
            let window = x.generate_id().unwrap();
            x.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                x.setup().roots[0].root,
                left,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(
                    EventMask::KEY_PRESS
                        | EventMask::KEY_RELEASE
                        | EventMask::BUTTON_PRESS
                        | EventMask::BUTTON_RELEASE
                        | EventMask::BUTTON1_MOTION,
                ),
            )
            .unwrap()
            .check()
            .unwrap();
            x.map_window(window).unwrap().check().unwrap();
            let surface: SurfaceId = surfaces.recv_timeout(WAIT).unwrap();
            (
                window,
                Target {
                    application,
                    surface,
                },
            )
        };
        let (_, other) = create(0);
        let (window, target) = create(100);
        assert_ne!(target.surface, other.surface);
        x.set_input_focus(InputFocus::POINTER_ROOT, window, x11rb::CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
        assert_eq!(x.get_input_focus().unwrap().reply().unwrap().focus, window);
        (
            Self {
                x,
                window,
                target,
                other,
                ingress: (!locked).then_some(ingress),
                timer: Some((done, timer)),
                _server: server,
                _scratch: scratch,
            },
            windows,
        )
    }

    pub(super) fn verify(&self, case: Case) {
        let expected = match case {
            Case::Success => &EVENTS[..],
            // The interruption cases already checked the cleanup release.
            Case::Grab | Case::InterruptKey(_) | Case::InterruptDrag(_) => &[],
            Case::Covered | Case::WithdrawKey | Case::Expire => &EVENTS[..2],
            Case::LockDrag | Case::DisplayLost => {
                &[EVENTS[0], EVENTS[1], EVENTS[2], (5, 1, 12, 34, 256)][..]
            }
        };
        self.verify_events(expected);
    }

    #[cfg(feature = "operator-trial")]
    pub(super) fn verify_keys(&self) {
        self.verify_events(&EVENTS[..2]);
    }

    pub(super) fn verify_held(&self, key: bool) {
        self.verify_events(&EVENTS[..if key { 1 } else { 3 }]);
    }

    pub(super) fn verify_release(&self, key: bool) {
        let up = if key { EVENTS[1] } else { (5, 1, 12, 34, 256) };
        self.verify_events(&[up]);
    }

    fn verify_events(&self, expected: &[(u8, u8, i16, i16, u16)]) {
        // Drain the writer at each checkpoint, including events on the sibling.
        let mapping = self.x.get_keyboard_mapping(38, 1).unwrap().reply().unwrap();
        let mut seen = Vec::new();
        let mut text = String::new();
        loop {
            let (window, row) = match self.x.poll_for_event().unwrap() {
                Some(Event::KeyPress(e)) => {
                    assert!(e.detail == 38 && e.response_type == 2);
                    text.push(char::from_u32(mapping.keysyms[0]).unwrap());
                    (
                        e.event,
                        (2, e.detail, e.event_x, e.event_y, u16::from(e.state)),
                    )
                }
                Some(Event::KeyRelease(e)) => (
                    e.event,
                    (3, e.detail, e.event_x, e.event_y, u16::from(e.state)),
                ),
                Some(Event::ButtonPress(e)) => (
                    e.event,
                    (4, e.detail, e.event_x, e.event_y, u16::from(e.state)),
                ),
                Some(Event::ButtonRelease(e)) => (
                    e.event,
                    (5, e.detail, e.event_x, e.event_y, u16::from(e.state)),
                ),
                Some(Event::MotionNotify(e)) => {
                    (e.event, (6, 0, e.event_x, e.event_y, u16::from(e.state)))
                }
                Some(Event::Error(_)) => panic!("X error on the fixture client"),
                Some(_) => continue,
                None => break,
            };
            assert!(window == self.window, "event for another window");
            assert!(seen.len() < EVENTS.len());
            seen.push(row);
        }
        assert!(seen == expected, "unexpected core events");
        let expected_text = if expected.contains(&EVENTS[0]) {
            "a"
        } else {
            ""
        };
        assert!(text == expected_text);
    }
}
