use super::*;
use sophia_9p::Connection;
use sophia_protocol::{
    ClientAuthProvenance, ClientAuthenticationMethod,
    InputEventKind::{self, Key, PointerButton, PointerMotion},
    NamespaceCapabilities, NamespaceContext, NamespaceProfile,
};
use std::sync::{Arc, Mutex};

const NS: NamespaceId = NamespaceId::from_raw(3);
const DEVICE: DeviceId = DeviceId::from_raw(99);
const SEAT: SeatId = SeatId::from_raw(1);
const KEY: [u8; 16] = [16, 0, 1, 1, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const BUTTON: [u8; 16] = [16, 0, 2, 1, 16, 1, 0, 0, 12, 0, 0, 0, 34, 0, 0, 0];
const MOTION: [u8; 16] = [16, 0, 3, 0, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0];

fn admission(id: u64, ns: NamespaceId) -> ClientAdmissionContext {
    ClientAdmissionContext::new(
        ClientAdmissionId::from_raw(id),
        NamespaceContext::new(ns, NamespaceProfile::Confined, NamespaceCapabilities::NONE).unwrap(),
        ClientAuthProvenance::new(ClientAuthenticationMethod::PeerCredentials, 1).unwrap(),
    )
    .unwrap()
}

fn target() -> Target {
    Target {
        application: admission(1, NS),
        surface: SurfaceId::new(3, 1),
    }
}

#[derive(Default)]
struct Scene {
    no_focus: bool,
    covered: bool,
    protected: bool,
    /// The owner ends this grant while the scene is being consulted.
    ends: Option<Arc<Mutex<bool>>>,
}
impl Presented for Scene {
    fn keyboard(&self, _: SeatId) -> Option<Target> {
        (!self.no_focus).then(target)
    }
    fn protected(&self, _: Target, _: InputEventKind) -> bool {
        if let Some(live) = &self.ends {
            *live.lock().unwrap() = false;
        }
        self.protected
    }
    fn pointer(&self, t: Target, r: &RoutedInputRequest, captured: bool) -> Option<Point> {
        let p = r.local_position;
        (t == target() && (captured || (!self.covered && p.x >= 0.0 && p.y >= 0.0))).then_some(p)
    }
}

fn service() -> DriverService {
    let mut s = DriverService::new(SEAT, DEVICE, 1, 1, Duration::from_secs(5)).unwrap();
    s.set_active(true);
    s.allow(NS, true).unwrap();
    s.register(target()).unwrap();
    s
}

fn grant(s: &mut DriverService, id: u64) -> (Grant, UnixStream) {
    let (c, stream) = UnixStream::pair().unwrap();
    let driver = admission(id, NamespaceId::from_raw(id));
    (
        s.admit(driver, NS, Instant::now() + Duration::from_secs(10), stream)
            .unwrap(),
        c,
    )
}

fn window(s: &DriverService) -> Window {
    *s.0.export().windows.keys().next().unwrap()
}

fn write(s: &mut DriverService, g: Grant, bytes: &[u8]) -> Result<(), Errno> {
    let window = window(s);
    s.0.export_mut()
        .accept(g.connection, window, 1, Transition::decode(bytes))
}

fn apply(s: &mut DriverService, g: Grant, bytes: &[u8]) -> Outcome {
    write(s, g, bytes).unwrap();
    let result = s.commit_next(&Scene::default()).unwrap();
    let peer = s.0.export_mut().peers.get_mut(&g.connection).unwrap();
    assert_eq!(peer.cell.take().unwrap().result, Some(result));
    result
}

fn event(s: &mut DriverService) -> Transition {
    s.next_event(window(s)).unwrap()
}

#[test]
fn bounded_ingress_and_commit_time_eligibility() {
    let mut s = service();
    let (a, _a) = grant(&mut s, 10);
    let (b, _b) = grant(&mut s, 11);
    write(&mut s, a, &KEY).unwrap();
    assert_eq!(write(&mut s, b, &KEY), Err(Errno::EAGAIN));
    assert!(s.pending_matches(a, window(&s), &KEY));
    assert!(!s.pending_matches(b, window(&s), &KEY));
    assert!(!s.pending_matches(a, window(&s), &BUTTON));
    assert!(!s.pending_matches(a, window(&s), &KEY[..15]));
    let r = &s.0.export().pending[0].route;
    assert_eq!(r.origin, AuthorityRoutedInputOrigin::Synthetic);
    assert_eq!(r.request.device, DEVICE);
    assert_eq!(r.request.target_surface, target().surface);
    assert!(r.route_lease.is_none() && r.delivery.is_none());
    assert_eq!(
        s.commit_next(&Scene {
            no_focus: true,
            ..Scene::default()
        }),
        Some(Outcome::NotTargetable)
    );
    write(&mut s, b, &BUTTON).unwrap();
    assert_eq!(
        s.commit_next(&Scene {
            covered: true,
            ..Scene::default()
        }),
        Some(Outcome::NotTargetable)
    );
    assert!(s.next_event(window(&s)).is_none());
    assert_eq!(write(&mut s, a, &KEY), Err(Errno::EAGAIN));
    s.revoke(a);
    assert_eq!(
        s.journal()
            .1
            .filter(|j| matches!(j.decision, Decision::Finished { .. }))
            .count(),
        2
    );
}

#[test]
fn late_commit_and_expiry_each_decide_once() {
    for timer_first in [true, false] {
        let mut s = service();
        let (g, _c) = grant(&mut s, 10);
        write(&mut s, g, &KEY).unwrap();
        let f = s.0.export_mut();
        f.pending[0].deadline = Instant::now();
        if timer_first {
            f.advance(Instant::now());
        }
        assert_eq!(
            s.commit_next(&Scene::default()),
            (!timer_first).then_some(Outcome::Expired)
        );
        s.0.export_mut().advance(Instant::now());
        assert!(s.next_event(window(&s)).is_none());
        assert_eq!(s.journal().1.count(), 1);
        assert_eq!(
            s.journal().1.next().unwrap().decision,
            Decision::Finished {
                sequence: 1,
                outcome: Outcome::Expired
            }
        );
        assert_eq!(write(&mut s, g, &KEY), Err(Errno::EAGAIN));
    }
}

#[test]
fn drag_stays_with_its_press_and_cannot_cross_a_grant() {
    let mut s = service();
    let (a, _a) = grant(&mut s, 10);
    let (b, _b) = grant(&mut s, 11);
    assert_eq!(apply(&mut s, a, &BUTTON), Outcome::Applied);
    assert_eq!(apply(&mut s, b, &MOTION), Outcome::NotTargetable);
    assert_eq!(apply(&mut s, a, &MOTION), Outcome::Applied);
    let mut up = BUTTON;
    up[3] = 0;
    up[8..].copy_from_slice(&MOTION[8..]);
    assert_eq!(apply(&mut s, b, &up), Outcome::NotTargetable);
    assert_eq!(apply(&mut s, a, &up), Outcome::Applied);
    assert_eq!(apply(&mut s, a, &MOTION), Outcome::NotTargetable);
    assert!(matches!(
        event(&mut s).kind,
        PointerButton { pressed: true, .. }
    ));
    let m = event(&mut s);
    assert_eq!((m.kind, m.x, m.y), (PointerMotion, -1, 0));
    assert!(matches!(
        event(&mut s).kind,
        PointerButton { pressed: false, .. }
    ));
    assert!(s.next_event(window(&s)).is_none());
}

#[test]
fn release_is_reserved_even_under_pressure_and_only_the_last_source_releases() {
    let mut s = service();
    let (a, _a) = grant(&mut s, 10);
    let (b, _b) = grant(&mut s, 11);
    assert_eq!(apply(&mut s, a, &KEY), Outcome::Applied);
    assert_eq!(apply(&mut s, b, &KEY), Outcome::Applied);
    assert!(matches!(event(&mut s).kind, Key { pressed: true, .. }));
    s.revoke(a);
    assert!(s.next_event(window(&s)).is_none());
    assert_eq!(apply(&mut s, b, &BUTTON), Outcome::Applied);
    for _ in 0..125 {
        assert_eq!(apply(&mut s, b, &MOTION), Outcome::Applied);
    }
    assert_eq!(apply(&mut s, b, &MOTION), Outcome::Unavailable);
    write(&mut s, b, &MOTION).unwrap();
    s.lock();
    s.set_active(true);
    assert!(s.commit_next(&Scene::default()).is_none());
    assert_eq!(write(&mut s, b, &KEY), Err(Errno::ESTALE));
    for _ in 0..126 {
        event(&mut s);
    }
    assert!(matches!(event(&mut s).kind, Key { pressed: false, .. }));
    assert!(matches!(
        event(&mut s).kind,
        PointerButton { pressed: false, .. }
    ));
    assert!(s.next_event(window(&s)).is_none());
}

#[test]
fn physical_holds_survive_revocation_and_reserved_chords_never_commit() {
    let mut s = service();
    let (g, _c) = grant(&mut s, 10);
    write(&mut s, g, &KEY).unwrap();
    let mut physical = s.0.export().pending[0].route.clone();
    physical.origin = AuthorityRoutedInputOrigin::Physical;
    physical.request.device = DeviceId::from_raw(7);
    assert_eq!(s.commit_next(&Scene::default()), Some(Outcome::Applied));
    assert_eq!(s.physical(window(&s), &physical), Outcome::Applied);
    assert_eq!(event(&mut s).kind, physical.request.kind);
    s.revoke(g);
    assert!(s.next_event(window(&s)).is_none());
    physical.request.kind = Key {
        keycode: 30,
        pressed: false,
    };
    assert_eq!(s.physical(window(&s), &physical), Outcome::Applied);
    assert_eq!(event(&mut s).kind, physical.request.kind);
    let (b, _b) = grant(&mut s, 12);
    for code in [29, 56, 14, 59] {
        let mut key = KEY;
        key[4] = code;
        let expected = if code == 29 || code == 56 {
            Outcome::Applied
        } else {
            Outcome::Protected
        };
        assert_eq!(apply(&mut s, b, &key), expected);
    }
    s.focus_lost(window(&s));
    for pressed in [true, true, false, false] {
        assert!(matches!(event(&mut s).kind,Key{pressed:p,..} if p==pressed));
    }
    assert!(s.next_event(window(&s)).is_none());
}

#[test]
fn an_unsent_result_prefix_is_fenced_on_every_retry() {
    let mut s = service();
    let (g, _c) = grant(&mut s, 10);
    let mut c = Connection::new(g.connection, None, Limits::default());
    let mut walk = b"\x01\0\0\0\x02\0\0\0\x03\0\x06\0inject\x10\x00".to_vec();
    walk.extend(window(&s).name().bytes());
    walk.extend(b"\x05\0input");
    let mut write = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0].to_vec();
    write.extend(KEY);
    for (kind, body) in [
        (100, b"\0\x20\0\0\x08\x009P2000.L".as_slice()),
        (
            104,
            &[1, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0],
        ),
        (110, walk.as_slice()),
        (12, &[2, 0, 0, 0, 2, 0, 0, 0]),
        (118, &write),
        (116, &write[..16]),
    ] {
        let mut frame = ((body.len() + 7) as u32).to_le_bytes().to_vec();
        frame.extend([kind, 1, 0]);
        frame.extend(body);
        assert_eq!(c.receive(s.0.export_mut(), &frame).unwrap(), frame.len());
        if kind == 116 {
            assert!(c.output().is_empty());
            assert_eq!(s.commit_next(&Scene::default()), Some(Outcome::Applied));
            c.retry_waiting(s.0.export_mut()).unwrap();
            assert_eq!(&c.output()[11..], Outcome::Applied.encode(1));
            break;
        }
        assert_eq!(c.output()[4], kind + 1);
        c.sent(c.output().len());
    }
    c.sent(c.write_output(s.0.export_mut(), |_| 12).unwrap());
    s.revoke(g);
    assert_eq!(
        c.write_output(s.0.export_mut(), |_| panic!("continued after revoke")),
        Err::<(), _>(Errno::ESTALE)
    );
    assert_eq!(s.journal().1.count(), 1);
}

#[test]
fn replacement_service_rejects_old_handles_even_when_the_connection_number_repeats() {
    let mut first = service();
    let old = window(&first);
    let (grant_a, _a) = grant(&mut first, 10);
    assert_eq!(apply(&mut first, grant_a, &KEY), Outcome::Applied);
    let held = first.held_key().unwrap();
    drop(first);
    let mut second = service();
    let new = window(&second);
    let (grant_b, _b) = grant(&mut second, 10);
    assert_eq!(grant_a.connection, grant_b.connection);
    assert_ne!(grant_a.generation, grant_b.generation);
    assert_ne!(old.name(), new.name());
    second.revoke(grant_a);
    second.retire(old);
    assert_eq!(apply(&mut second, grant_b, &KEY), Outcome::Applied);
    assert!(!second.repeat(held, &Scene::default()));
    assert!(second.next_event(old).is_none());
    assert!(!second.next_event(new).unwrap().repeat);
    assert!(second.next_event(new).is_none());
}

#[test]
fn repeats_require_the_original_held_press_and_current_focus() {
    let mut s = service();
    let (g, _c) = grant(&mut s, 10);
    assert_eq!(apply(&mut s, g, &KEY), Outcome::Applied);
    let first = s.held_key().unwrap();
    assert!(s.repeat(first, &Scene::default()));
    assert!(!event(&mut s).repeat);
    assert!(event(&mut s).repeat);
    assert!(!s.repeat(
        first,
        &Scene {
            no_focus: true,
            ..Scene::default()
        }
    ));
    assert!(matches!(event(&mut s).kind, Key { pressed: false, .. }));
    assert_eq!(apply(&mut s, g, &KEY), Outcome::Applied);
    assert!(!s.repeat(first, &Scene::default()));
    let next = s.held_key().unwrap();
    s.revoke(g);
    assert!(!s.repeat(next, &Scene::default()));
    assert!(matches!(event(&mut s).kind, Key { pressed: true, .. }));
    assert!(matches!(event(&mut s).kind, Key { pressed: false, .. }));
    assert!(s.next_event(window(&s)).is_none());
}

struct Fence(Arc<Mutex<bool>>);

#[derive(Default)]
struct Recipient {
    reserved: bool,
    result: Option<Outcome>,
    cleanup_busy: bool,
    releases: usize,
}

struct Output(Arc<Mutex<Recipient>>);

impl WindowOutput for Output {
    fn submit(&mut self, route: AuthorityRoutedInput, deadline: Instant) -> Result<(), Errno> {
        assert_eq!(route.origin, AuthorityRoutedInputOrigin::Synthetic);
        assert_eq!(route.request.target_surface, target().surface);
        assert!(deadline > Instant::now());
        let mut recipient = self.0.lock().unwrap();
        assert!(!recipient.reserved);
        if recipient.cleanup_busy {
            return Err(Errno::EAGAIN);
        }
        recipient.reserved = true;
        Ok(())
    }

    fn commit(&mut self, _: Point) -> Option<Outcome> {
        let recipient = self.0.lock().unwrap();
        assert!(recipient.reserved);
        recipient.result
    }

    fn finish(&mut self) {
        assert!(std::mem::take(&mut self.0.lock().unwrap().reserved));
    }

    fn release(&mut self, kind: InputEventKind, _: u64) -> bool {
        assert!(matches!(kind, Key { pressed: false, .. }));
        let mut recipient = self.0.lock().unwrap();
        if recipient.cleanup_busy {
            return false;
        }
        recipient.releases += 1;
        true
    }
}

#[test]
fn exclusive_output_rechecks_before_commit_and_drains_even_after_revocation() {
    let mut s = service();
    let recipient = Arc::new(Mutex::new(Recipient::default()));
    s.retire(window(&s));
    let w = s
        .register_output(target(), Box::new(Output(recipient.clone())))
        .unwrap();
    let (broad, _peer) = grant(&mut s, 11);
    assert_eq!(write(&mut s, broad, &KEY), Err(Errno::ESTALE));
    let (g, live, _stream) = window_grant(&mut s, NS, w, true);
    let g = g.unwrap();
    assert!(window_grant(&mut s, NS, w, true).0.is_err());
    recipient.lock().unwrap().cleanup_busy = true;
    assert_eq!(write(&mut s, g, &KEY), Err(Errno::EAGAIN));
    recipient.lock().unwrap().cleanup_busy = false;
    write(&mut s, g, &KEY).unwrap();
    assert_eq!(s.commit_next(&Scene::default()), None);
    assert!(s.pending() && recipient.lock().unwrap().reserved);
    assert_eq!(
        s.commit_next(&Scene {
            no_focus: true,
            ..Scene::default()
        }),
        Some(Outcome::NotTargetable)
    );
    assert!(!recipient.lock().unwrap().reserved);
    let peer = s.0.export_mut().peers.get_mut(&g.connection).unwrap();
    assert_eq!(peer.cell.take().unwrap().sequence, 1);
    recipient.lock().unwrap().result = Some(Outcome::Unavailable);
    assert_eq!(apply(&mut s, g, &KEY), Outcome::Unavailable);
    recipient.lock().unwrap().result = Some(Outcome::Applied);
    assert_eq!(apply(&mut s, g, &KEY), Outcome::Applied);
    assert!(s.next_event(w).is_none() && s.held_key().is_none());
    recipient.lock().unwrap().result = None;
    write(&mut s, g, &BUTTON).unwrap();
    assert_eq!(s.commit_next(&Scene::default()), None);
    *live.lock().unwrap() = false;
    recipient.lock().unwrap().cleanup_busy = true;
    s.turn().unwrap();
    assert!(!recipient.lock().unwrap().reserved);
    assert!(s.pending() && s.next_event(w).is_none());
    recipient.lock().unwrap().cleanup_busy = false;
    s.turn().unwrap();
    assert!(!s.pending());
    assert_eq!(recipient.lock().unwrap().releases, 1);
    assert_eq!(write(&mut s, g, &KEY), Err(Errno::ESTALE));
}

#[test]
fn output_expiry_and_recipient_loss_end_the_exact_ticket() {
    let mut s = service();
    let recipient = Arc::new(Mutex::new(Recipient::default()));
    s.retire(window(&s));
    let w = s
        .register_output(target(), Box::new(Output(recipient.clone())))
        .unwrap();
    let (g, _live, _stream) = window_grant(&mut s, NS, w, true);
    let g = g.unwrap();
    write(&mut s, g, &KEY).unwrap();
    let deadline = s.deadline().unwrap();
    s.0.export_mut().advance(deadline);
    assert!(!recipient.lock().unwrap().reserved);
    assert_eq!(
        s.0.export_mut()
            .peers
            .get_mut(&g.connection)
            .unwrap()
            .cell
            .take()
            .unwrap()
            .result,
        Some(Outcome::Expired)
    );
    recipient.lock().unwrap().result = Some(Outcome::TargetRetired);
    write(&mut s, g, &KEY).unwrap();
    assert_eq!(
        s.commit_next(&Scene::default()),
        Some(Outcome::TargetRetired)
    );
    assert!(!recipient.lock().unwrap().reserved);
    assert_eq!(
        s.0.export_mut()
            .accept(g.connection, w, 1, Transition::decode(&KEY)),
        Err(Errno::ESTALE)
    );
}
impl DriverFence for Fence {
    fn with_live(&self, action: &mut dyn FnMut()) {
        // A nested call, or the scene consulted under the fence, fails here.
        let guard = self.0.try_lock().expect("fence already held");
        if *guard {
            action();
        }
    }
}

fn window_grant(
    s: &mut DriverService,
    ns: NamespaceId,
    window: Window,
    live: bool,
) -> (io::Result<Grant>, Arc<Mutex<bool>>, UnixStream) {
    let (c, stream) = UnixStream::pair().unwrap();
    let live = Arc::new(Mutex::new(live));
    let g = s.admit_window(
        admission(10, NamespaceId::from_raw(10)),
        ns,
        window,
        Instant::now() + Duration::from_secs(10),
        stream,
        Box::new(Fence(live.clone())),
    );
    (g, live, c)
}

fn native_service() -> (DriverService, Window) {
    let mut s = service();
    s.retire(window(&s));
    let w = s.register_native(target()).unwrap();
    (s, w)
}

#[test]
fn native_window_requires_exclusive_admission_and_the_original_frontend() {
    let (mut s, w) = native_service();
    let (broad, _b) = grant(&mut s, 11);
    assert_eq!(write(&mut s, broad, &KEY), Err(Errno::ESTALE));
    let (grant, _live, _c) = window_grant(&mut s, NS, w, true);
    assert!(window_grant(&mut s, NS, w, true).0.is_err());
    write(&mut s, grant.unwrap(), &KEY).unwrap();
    assert_eq!(
        s.commit_next(&Scene::default()),
        Some(Outcome::NotTargetable)
    );
    assert!(s.next_event(w).is_none());
}

#[test]
fn native_commit_pins_the_frontend_and_only_holds_after_enqueue() {
    for retry in [true, false] {
        let (mut s, w) = native_service();
        let (grant, live, _peer) = window_grant(&mut s, NS, w, true);
        let grant = grant.unwrap();
        write(&mut s, grant, &BUTTON).unwrap();
        let scene = Scene::default();
        assert_eq!(
            s.commit_native(&scene, w, target(), |_| {
                assert!(live.try_lock().is_err());
                Err(io::ErrorKind::WouldBlock.into())
            }),
            None
        );
        assert!(s.pending() && s.next_event(w).is_none());
        if retry {
            assert_eq!(
                s.commit_native(&scene, w, target(), |event| {
                    assert!(matches!(event.kind, PointerButton { pressed: true, .. }));
                    assert_eq!((event.x, event.y), (12, 34));
                    Ok(())
                }),
                Some(Outcome::Applied)
            );
            assert!(s.next_event(w).is_none());
            s.revoke(grant);
            assert!(matches!(
                event(&mut s).kind,
                PointerButton { pressed: false, .. }
            ));
        } else {
            let replacement = Target {
                application: admission(2, NS),
                ..target()
            };
            assert_eq!(
                s.commit_native(&scene, w, replacement, |_| panic!("retargeted")),
                Some(Outcome::NotTargetable)
            );
            s.revoke(grant);
        }
        assert!(s.next_event(w).is_none());
    }
}

#[test]
fn native_aggregate_press_never_resends_a_physical_edge() {
    let (mut s, w) = native_service();
    let (grant, _live, _peer) = window_grant(&mut s, NS, w, true);
    let grant = grant.unwrap();
    write(&mut s, grant, &KEY).unwrap();
    let mut physical = s.0.export().pending[0].route.clone();
    physical.origin = AuthorityRoutedInputOrigin::Physical;
    physical.request.device = DeviceId::from_raw(7);
    assert_eq!(s.physical(w, &physical), Outcome::Applied);
    let commit = |s: &mut DriverService| {
        s.commit_native(&Scene::default(), w, target(), |_| panic!("duplicate edge"))
    };
    assert_eq!(commit(&mut s), None);
    assert_eq!(event(&mut s).kind, physical.request.kind);
    assert_eq!(commit(&mut s), Some(Outcome::Applied));
    s.device_removed(physical.request.device);
    assert!(s.next_event(w).is_none());
    s.revoke(grant);
    assert!(matches!(event(&mut s).kind, Key { pressed: false, .. }));
}

#[test]
fn a_window_grant_needs_its_window_and_fence_and_never_widens() {
    let mut s = service();
    let w = window(&s);
    let sibling = Target {
        surface: SurfaceId::new(4, 1),
        ..target()
    };
    let sibling = s.register(sibling).unwrap();
    let foreign = Target {
        application: admission(2, NamespaceId::from_raw(4)),
        surface: SurfaceId::new(5, 1),
    };
    let foreign = s.register(foreign).unwrap();
    assert!(
        window_grant(&mut s, NS, Window(u64::MAX >> 3), true)
            .0
            .is_err()
    );
    assert!(window_grant(&mut s, NS, foreign, true).0.is_err());
    assert!(window_grant(&mut s, NS, w, false).0.is_err());
    let (g, _live, _c) = window_grant(&mut s, NS, w, true);
    let g = g.unwrap();
    let sees = |s: &DriverService, window: Window| {
        let f = s.0.export();
        f.visible(&f.peers[&g.connection], window)
    };
    assert!(sees(&s, w) && !sees(&s, sibling) && !sees(&s, foreign));
    let key = Transition::decode(&KEY);
    let f = s.0.export_mut();
    assert_eq!(f.accept(g.connection, sibling, 1, key), Err(Errno::ESTALE));
    assert_eq!(apply(&mut s, g, &KEY), Outcome::Applied);
    assert!(matches!(event(&mut s).kind, Key { pressed: true, .. }));
    let held = s.held_key().unwrap();
    let mut release = KEY;
    release[3] = 0;
    write(&mut s, g, &release).unwrap();
    s.retire(w);
    let replacement = s.register(target()).unwrap();
    assert!(!sees(&s, replacement));
    assert!(s.held_key().is_none() && !s.repeat(held, &Scene::default()));
    assert!(s.commit_next(&Scene::default()).is_none());
    assert!(s.next_event(replacement).is_none());
    assert_eq!(
        s.journal().1.last().unwrap().decision,
        Decision::Finished {
            sequence: 2,
            outcome: Outcome::TargetRetired,
        }
    );
    let f = s.0.export_mut();
    assert!(f.peers[&g.connection].slot.is_none());
    assert_eq!(
        f.accept(g.connection, replacement, 1, key),
        Err(Errno::ESTALE)
    );
    // A namespace grant is unchanged: it still reaches the replacement.
    let (all, _all) = grant(&mut s, 11);
    let f = s.0.export();
    assert!(f.visible(&f.peers[&all.connection], replacement));
}

#[test]
fn fence_loss_in_the_scene_or_before_a_turn_ends_the_grant_and_its_holds() {
    for step in 0..3 {
        let mut s = service();
        let w = window(&s);
        let (g, live, _c) = window_grant(&mut s, NS, w, true);
        let g = g.unwrap();
        let ends = Scene {
            ends: Some(live.clone()),
            ..Scene::default()
        };
        if step == 0 {
            write(&mut s, g, &KEY).unwrap();
            assert_eq!(s.commit_next(&ends), Some(Outcome::GrantEnded));
        } else {
            assert_eq!(apply(&mut s, g, &KEY), Outcome::Applied);
            assert!(matches!(event(&mut s).kind, Key { pressed: true, .. }));
            if step == 1 {
                let held = s.held_key().unwrap();
                assert!(!s.repeat(held, &ends));
            } else {
                *live.lock().unwrap() = false;
                s.0.export_mut().advance(Instant::now());
            }
            assert!(matches!(event(&mut s).kind, Key { pressed: false, .. }));
        }
        assert!(s.next_event(w).is_none());
        assert!(s.held_key().is_none());
        assert!(s.0.export().peers[&g.connection].slot.is_none());
        drop(ends);
        // Revocation dropped the fence. Only the test's handle remains.
        assert_eq!(Arc::strong_count(&live), 1);
        assert_eq!(write(&mut s, g, &KEY), Err(Errno::ESTALE));
    }
}

fn other() -> Target {
    Target {
        application: admission(2, NS),
        surface: SurfaceId::new(4, 1),
    }
}

#[derive(Default)]
struct Sink {
    refuse: Option<Errno>,
    result: Option<Outcome>,
    /// Releases accepted before the writer reports busy.
    accept: usize,
    submitted: Vec<(SurfaceId, u64)>,
    commits: usize,
    finished: usize,
    released: Vec<(InputEventKind, u64)>,
}

struct Bound(Arc<Mutex<Sink>>);

impl WindowOutput for Bound {
    fn submit(&mut self, route: AuthorityRoutedInput, _: Instant) -> Result<(), Errno> {
        let mut sink = self.0.lock().unwrap();
        if let Some(errno) = sink.refuse.take() {
            return Err(errno);
        }
        sink.submitted
            .push((route.request.target_surface, route.request.serial));
        Ok(())
    }

    fn commit(&mut self, _: Point) -> Option<Outcome> {
        let mut sink = self.0.lock().unwrap();
        sink.commits += 1;
        sink.result
    }

    fn finish(&mut self) {
        self.0.lock().unwrap().finished += 1;
    }

    fn release(&mut self, kind: InputEventKind, time_msec: u64) -> bool {
        let mut sink = self.0.lock().unwrap();
        if sink.accept == 0 {
            return false;
        }
        sink.accept -= 1;
        sink.released.push((kind, time_msec));
        true
    }
}

fn bound() -> (DesktopMailbox, Arc<Mutex<Sink>>, Arc<Mutex<Sink>>) {
    let sink = || {
        Arc::new(Mutex::new(Sink {
            result: Some(Outcome::Applied),
            accept: usize::MAX,
            ..Sink::default()
        }))
    };
    let (a, b) = (sink(), sink());
    let mut m = DesktopMailbox::default();
    m.bind(vec![
        (
            target(),
            Box::new(Bound(a.clone())) as Box<dyn WindowOutput>,
        ),
        (other(), Box::new(Bound(b.clone()))),
    ])
    .unwrap();
    (m, a, b)
}

fn route(t: Target, serial: u64, kind: InputEventKind, x: f64) -> AuthorityRoutedInput {
    AuthorityRoutedInput {
        origin: AuthorityRoutedInputOrigin::Synthetic,
        mode: AuthorityRoutedInputMode::Deliver,
        route_lease: None,
        delivery: None,
        request: RoutedInputRequest {
            serial,
            seat: SEAT,
            device: DEVICE,
            time_msec: 0,
            target_surface: t.surface,
            global_position: Point::default(),
            local_position: Point { x, y: 6.0 },
            kind,
        },
    }
}

fn far() -> Instant {
    Instant::now() + Duration::from_secs(5)
}

/// Submit, return through the owner, commit and close the ticket.
fn settle(m: &mut DesktopMailbox, serial: u64, kind: InputEventKind) -> Outcome {
    assert_eq!(
        m.deliver(target(), route(target(), serial, kind, 5.0), far()),
        None
    );
    let outcome = m.deliver(target(), route(target(), serial, kind, 5.0), far());
    m.finish();
    outcome.unwrap()
}

fn key(keycode: u32, pressed: bool) -> InputEventKind {
    Key { keycode, pressed }
}

/// A touch contact is backend-to-session only (t122). Routed to a native
/// window anyway, it is refused before the writer sees it and leaves no hold
/// to release; a key on the same window is the control that both happen.
#[test]
fn a_touch_contact_routed_to_a_native_window_is_refused_and_holds_nothing() {
    let (mut m, a, _b) = bound();
    let contact = InputEventKind::TouchContact {
        contact: 1,
        phase: sophia_protocol::TouchPhase::Down,
        x: 1,
        y: 1,
    };
    assert_eq!(
        m.deliver(target(), route(target(), 1, contact, 5.0), far()),
        Some(Outcome::Unavailable)
    );
    assert!(a.lock().unwrap().submitted.is_empty());
    // Releasing everything held writes nothing: the contact held nothing.
    assert!(m.release(9));
    assert!(a.lock().unwrap().released.is_empty());

    assert_eq!(settle(&mut m, 2, key(30, true)), Outcome::Applied);
    assert_eq!(a.lock().unwrap().submitted, [(target().surface, 2)]);
    assert!(m.release(9));
    assert_eq!(a.lock().unwrap().released, [(key(30, false), 9)]);
}

#[test]
fn a_bound_ticket_stays_pinned_to_its_serial_target_and_point() {
    let (mut m, a, b) = bound();
    let press = key(30, true);
    assert_eq!(
        m.deliver(target(), route(target(), 7, press, 5.0), far()),
        None
    );
    for (t, serial, x) in [(target(), 8, 5.0), (other(), 7, 5.0), (target(), 7, 9.0)] {
        assert_eq!(
            m.deliver(t, route(t, serial, press, x), far()),
            Some(Outcome::EpochChanged)
        );
    }
    assert_eq!(a.lock().unwrap().submitted, [(target().surface, 7)]);
    assert_eq!(
        m.deliver(target(), route(target(), 7, key(31, true), 5.0), far()),
        Some(Outcome::EpochChanged)
    );
    assert_eq!(a.lock().unwrap().commits, 0);
    assert!(b.lock().unwrap().submitted.is_empty());
    a.lock().unwrap().result = None;
    assert_eq!(
        m.deliver(target(), route(target(), 7, press, 5.0), far()),
        None
    );
    a.lock().unwrap().result = Some(Outcome::Applied);
    assert_eq!(
        m.deliver(target(), route(target(), 7, press, 5.0), far()),
        Some(Outcome::Applied)
    );
    assert_eq!(a.lock().unwrap().commits, 2);
    // The decided ticket still owns the output until the owner closes it.
    assert_eq!(
        m.deliver(target(), route(target(), 8, key(30, false), 5.0), far()),
        Some(Outcome::EpochChanged)
    );
    assert_eq!(a.lock().unwrap().finished, 0);
    m.finish();
    m.finish();
    assert_eq!(a.lock().unwrap().finished, 1);
    // A held control keeps every later input on its target.
    assert_eq!(
        m.deliver(other(), route(other(), 8, key(31, true), 5.0), far()),
        Some(Outcome::NotTargetable)
    );
    assert_eq!(settle(&mut m, 8, key(30, false)), Outcome::Applied);
    let unbound = Target {
        application: admission(3, NS),
        surface: SurfaceId::new(5, 1),
    };
    assert_eq!(
        m.deliver(unbound, route(unbound, 9, press, 5.0), far()),
        Some(Outcome::TargetRetired)
    );
    assert_eq!(a.lock().unwrap().submitted.len(), 2);
    assert!(b.lock().unwrap().submitted.is_empty());
    assert_eq!(b.lock().unwrap().finished, 0);
}

#[test]
fn bound_pressure_leaves_no_ticket_or_hold_and_keeps_room_for_every_release() {
    let (mut m, a, _b) = bound();
    for (errno, outcome) in [
        (Errno::EAGAIN, Outcome::Unavailable),
        (Errno::ESTALE, Outcome::TargetRetired),
        (Errno::EACCES, Outcome::Protected),
    ] {
        a.lock().unwrap().refuse = Some(errno);
        assert_eq!(
            m.deliver(target(), route(target(), 1, key(30, true), 5.0), far()),
            Some(outcome)
        );
    }
    a.lock().unwrap().result = Some(Outcome::Unavailable);
    assert_eq!(settle(&mut m, 2, key(30, true)), Outcome::Unavailable);
    // No refusal left a press behind. Its release has nothing to end.
    assert_eq!(
        m.deliver(target(), route(target(), 3, key(30, false), 5.0), far()),
        Some(Outcome::NotTargetable)
    );
    assert!(a.lock().unwrap().released.is_empty());
    assert_eq!(a.lock().unwrap().submitted, [(target().surface, 2)]);
    assert_eq!(a.lock().unwrap().finished, 1);
    a.lock().unwrap().result = Some(Outcome::Applied);
    for code in 200..327 {
        assert_eq!(
            settle(&mut m, u64::from(code), key(code, true)),
            Outcome::Applied
        );
    }
    // One more press would take the room owed to a release. It never reaches the writer.
    assert_eq!(
        m.deliver(target(), route(target(), 400, key(327, true), 5.0), far()),
        Some(Outcome::Unavailable)
    );
    assert_eq!(a.lock().unwrap().submitted.len(), 128);
    assert!(m.release(9));
    let released = std::mem::take(&mut a.lock().unwrap().released);
    assert!(
        released
            .iter()
            .copied()
            .eq((200..327).map(|code| (key(code, false), 9)))
    );
    assert_eq!(settle(&mut m, 401, key(327, true)), Outcome::Applied);
}

#[test]
fn an_owed_release_is_retried_in_order_before_any_other_input() {
    let (mut m, a, b) = bound();
    let button = |pressed| PointerButton {
        button: 272,
        pressed,
    };
    assert_eq!(settle(&mut m, 1, key(30, true)), Outcome::Applied);
    assert_eq!(settle(&mut m, 2, button(true)), Outcome::Applied);
    assert_eq!(m.captured(), Some(target()));
    assert!(!m.drag_motion_pending());
    // An undecided ticket is discarded. It never held anything.
    assert_eq!(
        m.deliver(
            target(),
            route(target(), 3, InputEventKind::PointerMotion, 5.0),
            far()
        ),
        None
    );
    assert!(m.drag_motion_pending());
    a.lock().unwrap().accept = 0;
    assert!(!m.release(40));
    assert!(!m.drag_motion_pending());
    assert_eq!(a.lock().unwrap().finished, 3);
    assert_eq!(m.captured(), None);
    for t in [target(), other()] {
        assert_eq!(
            m.deliver(t, route(t, 4, key(32, true), 5.0), far()),
            Some(Outcome::Unavailable)
        );
    }
    // Only the bound writer may receive the owed releases.
    assert!(m.take().is_none());
    a.lock().unwrap().accept = 1;
    assert!(!m.release(41));
    assert_eq!(a.lock().unwrap().released, [(key(30, false), 41)]);
    a.lock().unwrap().accept = usize::MAX;
    assert!(m.release(42));
    assert!(m.release(43));
    assert_eq!(
        a.lock().unwrap().released,
        [(key(30, false), 41), (button(false), 42)]
    );
    assert_eq!(a.lock().unwrap().submitted.len(), 3);
    assert_eq!(a.lock().unwrap().finished, 3);
    assert!(b.lock().unwrap().released.is_empty() && b.lock().unwrap().submitted.is_empty());
    assert_eq!(settle(&mut m, 5, key(32, true)), Outcome::Applied);
}
