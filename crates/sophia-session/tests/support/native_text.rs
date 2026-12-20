use super::{PersistentLiveLayout, add_surface, admission, event, projection};
use crate::native_text::{End, NativeTextSeat, Participant, TextScene};
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_engine::{InputFocusState, KeyRepeatConfig, PresentedKeyboardScope, TextKeyboard};
use sophia_protocol::{
    AuthorityRoutedInputOrigin::{self, Physical, Synthetic},
    CommittedSurfaceState, DeviceId, InputEventKind, SeatId, SurfaceId,
};
use sophia_text_client::{
    Client, KEYS, Kind, METHOD, REPEAT, REPLACE, Record, Role, Selection, TEXT,
};
#[path = "native_text/join.rs"]
mod join;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(10);
const SEAT: SeatId = SeatId::from_raw(1);

struct Scene {
    layout: PersistentLiveLayout,
    focus: InputFocusState,
    head: LivePresentedInputProjection,
    committed: Vec<CommittedSurfaceState>,
}

impl Scene {
    fn new() -> Self {
        let mut layout = PersistentLiveLayout::default();
        let surface = SurfaceId::new(101, 1);
        let layer = add_surface(&mut layout, surface, admission(1, 4), 0);
        let committed = vec![CommittedSurfaceState::from_layer_snapshot(&layer)];
        let mut focus = InputFocusState::new();
        focus.focus_surface(SEAT, surface, &committed);
        let mut head = projection(vec![layer]);
        head.frame_completed = true;
        Self {
            layout,
            focus,
            head,
            committed,
        }
    }
    fn view(&self) -> TextScene<'_> {
        TextScene {
            routes: &self.layout.client_routes,
            focused: &self.focus,
            committed: &self.committed,
            presented: Some(&self.head),
            output_generation: 1,
            security_epoch: Some(1),
            method: Some(admission(2, 5)),
        }
    }
}

fn seat(variant: &str) -> NativeTextSeat {
    let keyboard = TextKeyboard::new("", "", "us", variant, "", "C.UTF-8".as_ref()).unwrap();
    NativeTextSeat::new(SEAT, keyboard, KeyRepeatConfig::new(100, 10).unwrap())
}

fn endpoint(id: u64) -> (Participant, UnixStream) {
    let (stream, peer) = UnixStream::pair().unwrap();
    (
        Participant {
            stream,
            admission: admission(id, id + 3),
        },
        peer,
    )
}

fn stroke(
    seat: &mut NativeTextSeat,
    scene: &TextScene<'_>,
    now: u64,
    keycode: u32,
    pressed: bool,
    origin: AuthorityRoutedInputOrigin,
    consumed: bool,
) {
    seat.key(
        scene,
        event(now, InputEventKind::Key { keycode, pressed }, 0.),
        origin,
        consumed,
        now,
    );
}

fn attach(stream: UnixStream, role: Role, flags: u16) -> Client {
    let mut pipeline = Pipeline::over(
        stream,
        PipelineLimits {
            msize: 8192,
            ..Default::default()
        },
        WAIT,
    )
    .unwrap();
    let (tag, root) = pipeline.attach(b"", b"").unwrap();
    assert!(matches!(
        pipeline.wait(tag, Instant::now() + WAIT).unwrap(),
        Reply::Attach(_)
    ));
    Client::start(pipeline, root, role, flags).unwrap()
}

fn drive<T>(mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "text peer stopped making progress"
        );
        std::thread::yield_now();
    }
}

fn start(
    seat: &mut NativeTextSeat,
    scene: &TextScene<'_>,
    peer: UnixStream,
    role: Role,
    flags: u16,
    now: u64,
) -> Client {
    let thread = std::thread::spawn(move || attach(peer, role, flags));
    drive(|| {
        seat.turn(scene, now).unwrap();
        thread.is_finished().then_some(())
    });
    thread.join().unwrap()
}

fn next(seat: &mut NativeTextSeat, scene: &TextScene<'_>, client: &mut Client, now: u64) -> Record {
    drive(|| {
        seat.turn(scene, now).unwrap();
        client.poll().unwrap().cloned()
    })
}

fn ack(client: &mut Client, record: &Record) {
    client.answer(&Record::new(Kind::Ack, record.id)).unwrap();
}

fn settle(seat: &mut NativeTextSeat, scene: &TextScene<'_>, client: &mut Client, now: u64) {
    drive(|| {
        assert!(client.poll().unwrap().is_none());
        seat.turn(scene, now).unwrap();
        assert_eq!(seat.ended(), None);
        seat.receipt_deadline().is_none().then_some(())
    });
}

fn editor(seat: &mut NativeTextSeat, scene: &TextScene<'_>, keys: bool, now: u64) -> (Client, u64) {
    let (editor, stream) = endpoint(1);
    seat.present(scene, editor, keys, None, now).unwrap();
    let mut client = start(
        seat,
        scene,
        stream,
        Role::Editor,
        if keys { TEXT | KEYS } else { TEXT },
        now,
    );
    let focus = next(seat, scene, &mut client, now);
    assert_eq!(focus.kind, Kind::Focus);
    ack(&mut client, &focus);
    settle(seat, scene, &mut client, now);
    (client, focus.id.lease)
}

#[test]
fn native_text_pairs_physical_transitions_with_semantic_repeats() {
    let mut seat = seat("");
    let presenter = Scene::new();
    let scene = presenter.view();
    let (mut c, _) = editor(&mut seat, &scene, true, 1);
    for (key, down, code, symbol, mods, at) in [
        (42, true, 1, 0xffe1, 1, 2),
        (18, true, 1, 69, 1, 3),
        (18, true, 2, 69, 1, 103),
        (18, false, 3, 69, 1, 104),
        (42, false, 3, 0xffe1, 0, 105),
    ] {
        if code != 2 {
            stroke(&mut seat, &scene, at, key, down, Physical, false);
        }
        let p = next(&mut seat, &scene, &mut c, at);
        assert_eq!(p.kind, Kind::Key);
        assert_eq!(
            (p.keycode, p.keysym, p.device, p.modifiers, p.code),
            (key, symbol, 1, mods, code)
        );
        assert!(p.text.is_empty());
        ack(&mut c, &p);
        if key == 18 && down {
            let ins = next(&mut seat, &scene, &mut c, at);
            assert_eq!(ins.kind, Kind::Commit);
            assert_eq!(ins.text, "E");
            assert_eq!(ins.flags, if code == 2 { REPEAT } else { 0 });
            ack(&mut c, &ins);
        }
    }
    // A shortcut owns its release. A synthetic press or release starts no sequence.
    for (down, origin, used) in [
        (true, Physical, true),
        (false, Physical, false),
        (true, Synthetic, false),
        (false, Synthetic, false),
    ] {
        stroke(&mut seat, &scene, 200, 29, down, origin, used);
    }
    stroke(&mut seat, &scene, 201, 1, true, Physical, false);
    let esc = next(&mut seat, &scene, &mut c, 201);
    assert_eq!((esc.kind, esc.keycode), (Kind::Key, 1));
    ack(&mut c, &esc);
    let cancel = next(&mut seat, &scene, &mut c, 201);
    assert_eq!(cancel.kind, Kind::Cancel);
    ack(&mut c, &cancel);
    drive(|| {
        assert!(c.poll().unwrap().is_none());
        seat.turn(&scene, 500).unwrap();
        seat.receipt_deadline().is_none().then_some(())
    });
    seat.device_removed(DeviceId::from_raw(1));
    let end = next(&mut seat, &scene, &mut c, 500);
    assert_eq!((end.kind, end.code), (Kind::End, 6));
}

#[test]
fn native_text_needs_presented_ownership_and_a_fresh_interval() {
    let mut seat = seat("");
    let mut presenter = Scene::new();
    presenter.head.frame_completed = false;
    assert!(
        seat.present(&presenter.view(), endpoint(1).0, false, None, 0)
            .is_err()
    );
    presenter.head.frame_completed = true;
    presenter.head.presented_keyboard = PresentedKeyboardScope::Modal;
    assert!(
        seat.present(&presenter.view(), endpoint(1).0, false, None, 0)
            .is_err()
    );
    presenter.head.presented_keyboard = PresentedKeyboardScope::None;
    let mut scene = presenter.view();
    assert!(seat.present(&scene, endpoint(2).0, false, None, 0).is_err());
    assert!(
        seat.present(&scene, endpoint(1).0, false, Some(endpoint(3).0), 0)
            .is_err()
    );
    scene.method = Some(admission(1, 4));
    assert!(
        seat.present(&scene, endpoint(1).0, false, Some(endpoint(1).0), 0)
            .is_err()
    );
    let (mut c, first) = editor(&mut seat, &scene, true, 1);
    stroke(&mut seat, &scene, 2, 18, true, Physical, false);
    scene.security_epoch = Some(2);
    let end = next(&mut seat, &scene, &mut c, 2);
    assert_eq!((end.kind, end.code), (Kind::End, End::Revoked as u16));
    let (mut c, second) = editor(&mut seat, &scene, true, 3);
    assert_ne!(first, second);
    stroke(&mut seat, &scene, 4, 18, false, Physical, false);
    stroke(&mut seat, &scene, 5, 20, true, Physical, false);
    let key = next(&mut seat, &scene, &mut c, 5);
    assert_eq!((key.kind, key.code, key.keycode), (Kind::Key, 1, 20));
    ack(&mut c, &key);
    scene.output_generation += 1;
    seat.turn(&scene, 5).unwrap();
    assert_eq!(seat.ended(), Some(End::OutputLost));
}

#[test]
fn native_text_selection_repeat_pressure_and_replacement() {
    let mut seat = seat("intl");
    let presenter = Scene::new();
    let scene = presenter.view();
    let (mut old, _) = editor(&mut seat, &scene, false, 0);
    for (at, key, down) in [
        (1, 29, true),
        (2, 18, true),
        (3, 18, false),
        (4, 29, false),
        (5, 42, true),
        (6, 105, true),
    ] {
        stroke(&mut seat, &scene, at, key, down, Physical, false);
    }
    for (at, flags) in [(6, 0), (106, REPEAT)] {
        let left = next(&mut seat, &scene, &mut old, at);
        assert_eq!(
            (left.kind, left.code, left.modifiers, left.flags),
            (Kind::Edit, 1, 1, flags)
        );
        ack(&mut old, &left);
    }
    for (key, down) in [(105, false), (42, false), (40, true), (40, false)] {
        stroke(&mut seat, &scene, 107, key, down, Physical, false);
    }
    // The dead acute prefix stays with the previous editor.
    let (mut new, _) = editor(&mut seat, &scene, false, 108);
    stroke(&mut seat, &scene, 109, 18, true, Physical, false);
    let ins = next(&mut seat, &scene, &mut new, 109);
    assert_eq!(ins.text, "e");
    ack(&mut new, &ins);
    settle(&mut seat, &scene, &mut new, 109);
    drive(|| old.poll().is_err().then_some(()));
    for _ in 0..16 {
        stroke(&mut seat, &scene, 110, 20, true, Physical, false);
        stroke(&mut seat, &scene, 110, 20, false, Physical, false);
    }
    assert_eq!(seat.ended(), None);
    stroke(&mut seat, &scene, 110, 20, true, Physical, false);
    assert_eq!(seat.ended(), Some(End::Pressure));
    assert_eq!(seat.receipt_deadline(), None);
    assert_eq!(next(&mut seat, &scene, &mut new, 110).code, 5);
}

#[test]
fn native_text_compose_and_former_modifier_stay_with_the_original_lease() {
    let mut seat = seat("intl");
    let presenter = Scene::new();
    let scene = presenter.view();
    let (mut old, _) = editor(&mut seat, &scene, false, 0);
    for key in [40, 18] {
        for down in [true, false] {
            stroke(&mut seat, &scene, 1, key, down, Physical, false);
        }
    }
    let commit = next(&mut seat, &scene, &mut old, 1);
    assert_eq!(commit.text, "é");
    ack(&mut old, &commit);
    settle(&mut seat, &scene, &mut old, 1);
    stroke(&mut seat, &scene, 2, 29, true, Physical, false);
    let (mut new, _) = editor(&mut seat, &scene, false, 3);
    for (key, down) in [
        (18, true),
        (18, false),
        (29, false),
        (20, true),
        (20, false),
    ] {
        stroke(&mut seat, &scene, 4, key, down, Physical, false);
    }
    let commit = next(&mut seat, &scene, &mut new, 4);
    assert_eq!(commit.text, "t");
    // Queue the answer without flushing it before the fence changes.
    ack(&mut new, &commit);
    seat.retire(End::Revoked);
    let error = drive(|| {
        seat.turn(&scene, 5).unwrap();
        new.poll().err()
    });
    assert_eq!(
        error,
        sophia_text_client::Error::Remote(sophia_9p::Errno::ESTALE)
    );
}

#[test]
fn native_text_press_before_focus_stays_suppressed_until_release() {
    let mut seat = seat("");
    let presenter = Scene::new();
    let scene = presenter.view();
    stroke(&mut seat, &scene, 1, 18, true, Physical, false);
    check_fresh_editor(&mut seat, &scene, 0, 18);
}

#[test]
fn native_text_control_held_between_editors_cannot_turn_a_chord_into_text() {
    let mut seat = seat("");
    let presenter = Scene::new();
    let scene = presenter.view();
    let (_old, _) = editor(&mut seat, &scene, false, 0);
    let unfocused = InputFocusState::new();
    let mut gap = presenter.view();
    gap.focused = &unfocused;
    stroke(&mut seat, &gap, 1, 29, true, Physical, true);
    assert_eq!(seat.ended(), Some(End::Replaced));

    let (mut fresh, _) = editor(&mut seat, &scene, false, 2);
    // Ctrl+E spans the focus change. Only the following plain E can commit.
    for (key, down) in [(18, true), (18, false), (29, false)] {
        stroke(&mut seat, &scene, 3, key, down, Physical, false);
    }
    assert_eq!(seat.receipt_deadline(), None);
    stroke(&mut seat, &scene, 4, 18, true, Physical, false);
    let commit = next(&mut seat, &scene, &mut fresh, 4);
    assert_eq!((commit.kind, commit.text.as_str()), (Kind::Commit, "e"));
    ack(&mut fresh, &commit);
    settle(&mut seat, &scene, &mut fresh, 4);
}

#[test]
fn native_text_method_stall_does_not_block_another_lease() {
    let mut a = seat("");
    let second = SeatId::from_raw(2);
    let mut b = NativeTextSeat::new(
        second,
        TextKeyboard::new("", "", "us", "", "", "C.UTF-8".as_ref()).unwrap(),
        KeyRepeatConfig::new(100, 10).unwrap(),
    );
    let mut presenter = Scene::new();
    presenter
        .focus
        .focus_surface(second, presenter.committed[0].surface, &presenter.committed);
    let scene = presenter.view();
    let (peer, es) = endpoint(1);
    let (method, ms) = endpoint(2);
    a.present(&scene, peer, false, Some(method), 0).unwrap();
    let mut c = start(&mut a, &scene, es, Role::Editor, TEXT | METHOD, 0);
    let mut method = start(&mut a, &scene, ms, Role::Method, TEXT | METHOD, 0);
    let focus = next(&mut a, &scene, &mut c, 0);
    ack(&mut c, &focus);
    settle(&mut a, &scene, &mut c, 0);
    stroke(&mut a, &scene, 1, 18, true, Physical, false);
    assert_eq!(next(&mut a, &scene, &mut method, 1).kind, Kind::Compose);
    let (mut active, lease) = editor(&mut b, &scene, false, 1);
    assert_ne!(focus.id.lease, lease);
    let mut event = event(
        2,
        InputEventKind::Key {
            keycode: 20,
            pressed: true,
        },
        0.,
    );
    event.seat = second;
    b.key(&scene, event, Physical, false, 2);
    assert_eq!(next(&mut b, &scene, &mut active, 2).text, "t");
    a.turn(&scene, 2000).unwrap();
    assert_eq!(a.receipt_deadline(), Some(2001));
    assert_eq!(next(&mut a, &scene, &mut c, 2001).code, 4);
    assert_eq!(a.ended(), Some(End::Expired));
    presenter.focus.clear_focus(second);
    b.turn(&presenter.view(), 3).unwrap();
    assert_eq!(b.ended(), Some(End::Replaced));
}

#[test]
fn native_text_in_flight_composition_cannot_cross_a_lease_boundary() {
    for reason in [
        End::PeerLost,
        End::Revoked,
        End::Replaced,
        End::OutputLost,
        End::Pressure,
    ] {
        let mut seat = seat("");
        let presenter = Scene::new();
        let unfocused = InputFocusState::new();
        let mut scene = presenter.view();
        let (peer, es) = endpoint(1);
        let (provider, ms) = endpoint(2);
        seat.present(&scene, peer, false, Some(provider), 0)
            .unwrap();
        let mut editor = start(&mut seat, &scene, es, Role::Editor, TEXT | METHOD, 0);
        let mut method = start(&mut seat, &scene, ms, Role::Method, TEXT | METHOD, 0);
        let focus = next(&mut seat, &scene, &mut editor, 0);
        ack(&mut editor, &focus);
        settle(&mut seat, &scene, &mut editor, 0);
        stroke(&mut seat, &scene, 1, 18, true, Physical, false);
        let question = next(&mut seat, &scene, &mut method, 1);
        assert_eq!(question.kind, Kind::Compose);
        if reason == End::PeerLost {
            drop(method);
        } else {
            let mut late = Record::new(Kind::Commit, question.id);
            late.text = "late".into();
            method.answer(&late).unwrap();
            let _ = method.poll().unwrap();
            match reason {
                End::Revoked => scene.method = Some(admission(3, 6)),
                End::Replaced => scene.focused = &unfocused,
                End::OutputLost => scene.presented = None,
                End::Pressure => {
                    // The unanswered Compose occupies one of sixteen records.
                    for _ in 1..16 {
                        stroke(&mut seat, &scene, 2, 20, true, Physical, false);
                        stroke(&mut seat, &scene, 2, 20, false, Physical, false);
                    }
                    assert_eq!(seat.ended(), None);
                    stroke(&mut seat, &scene, 2, 20, true, Physical, false);
                }
                _ => unreachable!(),
            }
            seat.turn(&scene, 2).unwrap();
        }
        let end = next(&mut seat, &scene, &mut editor, 2);
        assert_eq!((end.kind, end.code), (Kind::End, reason as u16));
        assert_eq!(seat.receipt_deadline(), None);
        check_fresh_editor(&mut seat, &presenter.view(), focus.id.lease, 18);
    }
}

fn check_fresh_editor(seat: &mut NativeTextSeat, scene: &TextScene<'_>, old: u64, held: u32) {
    let (mut fresh, lease) = editor(seat, scene, true, 3);
    assert_ne!(lease, old);
    // The original press predates this lease, so ignore duplicate down and release.
    for down in [true, false] {
        stroke(seat, scene, 4, held, down, Physical, false);
    }
    stroke(seat, scene, 5, 30, true, Physical, false);
    let key = next(seat, scene, &mut fresh, 5);
    assert_eq!((key.kind, key.code, key.keycode), (Kind::Key, 1, 30));
    ack(&mut fresh, &key);
    let commit = next(seat, scene, &mut fresh, 5);
    assert_eq!((commit.kind, commit.text.as_str()), (Kind::Commit, "a"));
    ack(&mut fresh, &commit);
    settle(seat, scene, &mut fresh, 5);
}
