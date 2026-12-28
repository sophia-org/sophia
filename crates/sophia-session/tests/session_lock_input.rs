//! t292: keys while locked. The VT and emergency recognizers still act; every
//! other key edits only the lock's secret; providers learn edits, never text.

use sophia_engine::{SessionLockChord, SessionLockKeyboard, SessionLockModifiers, TextKeyboard};
use sophia_protocol::DeviceId;
use sophia_session::emergency_input::EmergencyChordState;
use sophia_session::session_keyboard::VirtualTerminalChordState;
use sophia_session::session_lock_input::{
    SESSION_LOCK_SECRET_CAPACITY, SessionLockEdit, SessionLockInput, SessionLockKeyOutcome,
    SessionLockSecret, detach_input_source, session_lock_chords,
};

const A: u32 = 30;
const B: u32 = 48;
const ENTER: u32 = 28;
const BACKSPACE: u32 = 14;
const ESCAPE: u32 = 1;
const LEFT_CTRL: u32 = 29;
const LEFT_ALT: u32 = 56;
const LEFT_SHIFT: u32 = 42;
const F2: u32 = 60;

fn desktop() -> TextKeyboard {
    TextKeyboard::new("evdev", "pc105", "us", "", "", "C.UTF-8".as_ref()).unwrap()
}

struct Seat {
    lock: SessionLockInput,
    emergency: EmergencyChordState,
    terminal: VirtualTerminalChordState,
    device: DeviceId,
}

impl Seat {
    fn new() -> Self {
        let keyboard = SessionLockKeyboard::new(
            "evdev",
            "pc105",
            "us",
            "",
            "",
            std::ffi::OsStr::new("C.UTF-8"),
        )
        .unwrap();
        Self {
            lock: SessionLockInput::new(keyboard).unwrap(),
            emergency: EmergencyChordState::default(),
            terminal: VirtualTerminalChordState::default(),
            device: DeviceId::from_raw(3),
        }
    }

    fn key(&mut self, keycode: u32, pressed: bool) -> SessionLockKeyOutcome {
        self.lock.observe_key(
            self.device,
            keycode,
            pressed,
            0,
            &mut self.emergency,
            &mut self.terminal,
        )
    }

    fn tap(&mut self, keycode: u32) -> SessionLockKeyOutcome {
        let outcome = self.key(keycode, true);
        self.key(keycode, false);
        outcome
    }

    fn secret(&self) -> Option<String> {
        self.lock
            .submission()
            .map(|secret| secret.as_str().to_owned())
    }
}

#[test]
fn typing_edits_the_secret_and_reports_edits_without_text() {
    let mut seat = Seat::new();
    for key in [A, B, A] {
        assert_eq!(seat.tap(key), SessionLockKeyOutcome::Consumed);
    }
    assert_eq!(seat.tap(BACKSPACE), SessionLockKeyOutcome::Consumed);
    assert_eq!(
        seat.lock.take_edits(),
        vec![
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Delete, false),
        ]
    );
    assert_eq!(seat.secret(), None, "nothing is submitted yet");
    seat.tap(ENTER);
    assert_eq!(
        seat.lock.take_edits(),
        vec![(SessionLockEdit::Submit, false)]
    );
    assert_eq!(seat.secret().as_deref(), Some("ab"));
}

#[test]
fn an_empty_secret_is_never_submitted_and_a_submission_is_not_repeated() {
    let mut seat = Seat::new();
    seat.tap(ENTER);
    assert_eq!(seat.secret(), None);
    assert!(seat.lock.take_edits().is_empty());
    seat.tap(A);
    seat.tap(ENTER);
    seat.tap(ENTER);
    assert_eq!(
        seat.lock.take_edits(),
        vec![
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Submit, false)
        ]
    );
    seat.lock.settle_submission();
    assert_eq!(seat.secret(), None, "the verdict ends the submission");
    seat.tap(BACKSPACE);
    assert!(
        seat.lock.take_edits().is_empty(),
        "the settled secret was zeroed"
    );
}

#[test]
fn clearing_and_deleting_report_when_the_secret_becomes_empty() {
    let mut seat = Seat::new();
    seat.tap(A);
    seat.tap(A);
    seat.tap(ESCAPE);
    seat.tap(ESCAPE);
    seat.tap(A);
    seat.tap(BACKSPACE);
    seat.tap(BACKSPACE);
    assert_eq!(
        seat.lock.take_edits(),
        vec![
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Clear, true),
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Delete, true),
        ],
        "clearing or deleting nothing reports nothing"
    );
}

#[test]
fn a_vt_switch_still_acts_and_its_keys_edit_nothing() {
    let mut seat = Seat::new();
    seat.key(LEFT_CTRL, true);
    seat.key(LEFT_ALT, true);
    assert_eq!(
        seat.key(F2, true),
        SessionLockKeyOutcome::VirtualTerminal {
            terminal: 2,
            trigger: F2,
            modifiers: seat.terminal.pressed_modifier_keycodes_for(seat.device),
        }
    );
    seat.key(F2, false);
    seat.key(LEFT_ALT, false);
    seat.key(LEFT_CTRL, false);
    assert!(seat.lock.take_edits().is_empty());
    assert!(seat.lock.take_chords().is_empty());
}

#[test]
fn the_emergency_chord_still_ends_the_session() {
    let mut seat = Seat::new();
    let chord = |seat: &mut Seat| {
        seat.key(LEFT_CTRL, true);
        seat.key(LEFT_ALT, true);
        let outcome = seat.key(BACKSPACE, true);
        seat.key(BACKSPACE, false);
        seat.key(LEFT_ALT, false);
        seat.key(LEFT_CTRL, false);
        outcome
    };
    // The first complete chord arms; the second fires.
    assert_eq!(chord(&mut seat), SessionLockKeyOutcome::Consumed);
    assert_eq!(chord(&mut seat), SessionLockKeyOutcome::EmergencyExit);
}

#[test]
fn a_registered_chord_reaches_the_provider_and_not_the_secret() {
    let mut seat = Seat::new();
    let mut keyboard = SessionLockKeyboard::new(
        "evdev",
        "pc105",
        "us",
        "",
        "",
        std::ffi::OsStr::new("C.UTF-8"),
    )
    .unwrap();
    keyboard.set_chords(vec![SessionLockChord {
        keysym: 0x62,
        modifiers: SessionLockModifiers::for_chord(SessionLockModifiers::ALT.bits()).unwrap(),
    }]);
    seat.lock = SessionLockInput::new(keyboard).unwrap();
    seat.key(LEFT_ALT, true);
    seat.tap(B);
    seat.key(LEFT_ALT, false);
    assert_eq!(seat.lock.take_chords(), vec![0]);
    assert!(seat.lock.take_edits().is_empty());
}

#[test]
fn the_secret_refuses_text_past_its_capacity_whole() {
    let mut secret = SessionLockSecret::new().unwrap();
    assert!(secret.push_str(&"x".repeat(SESSION_LOCK_SECRET_CAPACITY - 1)));
    assert!(!secret.push_str("é"), "two bytes do not fit in one");
    assert!(secret.push_str("y"));
    assert_eq!(secret.as_str().len(), SESSION_LOCK_SECRET_CAPACITY);
    assert!(secret.pop_char());
    assert!(secret.as_str().ends_with('x'));
    secret.clear();
    assert!(secret.is_empty());
    assert_eq!(format!("{secret:?}"), "SessionLockSecret(..)");
}

#[test]
fn deleting_removes_a_whole_character() {
    let mut secret = SessionLockSecret::new().unwrap();
    assert!(secret.push_str("aé"));
    assert!(secret.pop_char());
    assert_eq!(secret.as_str(), "a");
}

#[test]
fn a_providers_granted_chords_fire_by_index_and_never_edit_the_secret() {
    use sophia_protocol::lock_files::LockChordRequest;
    const ALT: u16 = 0b0100;
    let granted = [
        LockChordRequest {
            keysym: 0x61, // a
            modifiers: ALT,
        },
        LockChordRequest {
            keysym: 0x62, // b
            modifiers: ALT,
        },
    ];
    let mut seat = Seat::new();
    seat.lock.set_chords(session_lock_chords(&granted));
    seat.key(LEFT_ALT, true);
    seat.tap(B);
    seat.key(LEFT_ALT, false);
    assert_eq!(seat.lock.take_chords(), [1], "Alt+b is the second grant");
    assert!(
        seat.lock.take_edits().is_empty(),
        "nothing reached the secret"
    );
    // A replacement provider's grants replace the old ones.
    seat.lock.set_chords(session_lock_chords(&granted[1..]));
    seat.key(LEFT_ALT, true);
    seat.tap(B);
    seat.key(LEFT_ALT, false);
    assert_eq!(seat.lock.take_chords(), [0]);
    // No provider: Alt+b is not a chord.
    seat.lock.set_chords(Vec::new());
    seat.key(LEFT_ALT, true);
    seat.tap(B);
    seat.key(LEFT_ALT, false);
    assert!(seat.lock.take_chords().is_empty());
}

#[test]
fn granted_chords_convert_all_or_none_so_ids_never_shift() {
    use sophia_protocol::lock_files::LockChordRequest;
    let good = LockChordRequest {
        keysym: 0x62,
        modifiers: 0b0100,
    };
    let shift_only = LockChordRequest {
        keysym: 0x61,
        modifiers: 0b0001,
    };
    assert_eq!(session_lock_chords(&[good, good]).len(), 2);
    assert!(session_lock_chords(&[good, shift_only]).is_empty());
}

#[test]
fn consumed_keys_name_their_devices_once_bounded_and_without_keys() {
    let mut seat = Seat::new();
    assert!(seat.lock.take_unreported_held_devices().is_empty());
    seat.tap(A);
    seat.tap(B);
    assert_eq!(
        seat.lock.take_unreported_held_devices(),
        [DeviceId::from_raw(3)]
    );
    // A device already reported is not reported again for the same lock.
    seat.tap(A);
    assert!(seat.lock.take_unreported_held_devices().is_empty());
    // A release alone holds nothing; a new device's press is new.
    seat.device = DeviceId::from_raw(4);
    seat.key(A, false);
    assert!(seat.lock.take_unreported_held_devices().is_empty());
    seat.tap(ENTER);
    assert_eq!(
        seat.lock.take_unreported_held_devices(),
        [DeviceId::from_raw(4)]
    );
    // At most eight devices, so a flood of identities stays bounded.
    for raw in 10..30 {
        seat.device = DeviceId::from_raw(raw);
        seat.tap(A);
    }
    assert_eq!(seat.lock.take_unreported_held_devices().len(), 6);
    assert!(seat.lock.take_unreported_held_devices().is_empty());
}

#[test]
fn a_vt_switch_still_acts_after_its_modifiers_hold_the_device() {
    let mut seat = Seat::new();
    // The modifiers are consumed by the lock before the chord fires, so they
    // hold the device once; the trigger still switches and adds nothing.
    seat.key(LEFT_CTRL, true);
    seat.key(LEFT_ALT, true);
    assert_eq!(
        seat.lock.take_unreported_held_devices(),
        [DeviceId::from_raw(3)]
    );
    assert!(matches!(
        seat.key(F2, true),
        SessionLockKeyOutcome::VirtualTerminal { .. }
    ));
    assert!(seat.lock.take_unreported_held_devices().is_empty());
}

/// The lock is typed into, the VT chord is held, and the input source goes.
fn seat_with_a_prefix_and_the_vt_chord_held() -> Seat {
    let mut seat = Seat::new();
    seat.tap(A);
    seat.key(LEFT_CTRL, true);
    seat.key(LEFT_ALT, true);
    assert!(matches!(
        seat.key(F2, true),
        SessionLockKeyOutcome::VirtualTerminal { terminal: 2, .. }
    ));
    seat
}

/// t297, 2026-11-19: Ctrl+Alt+F2 while locked took the seat with Ctrl and Alt
/// down. No release ever came, and every later key was read as a chord.
#[test]
fn keys_held_when_the_input_source_goes_do_not_block_the_secret() {
    let mut seat = seat_with_a_prefix_and_the_vt_chord_held();
    let mut source = Some(());
    detach_input_source(&mut source, Some(&mut seat.lock), &mut desktop());
    assert_eq!(source, None);
    // The seat returns with new devices; the owner resets its recognizers.
    seat.terminal = VirtualTerminalChordState::default();
    seat.emergency = EmergencyChordState::default();
    seat.device = DeviceId::from_raw(9);
    seat.tap(B);
    seat.tap(ENTER);
    assert_eq!(
        seat.lock.take_edits(),
        vec![
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Insert, false),
            (SessionLockEdit::Submit, false)
        ]
    );
    assert_eq!(
        seat.secret().as_deref(),
        Some("ab"),
        "text typed before the detachment stays in the same lock"
    );
}

/// A refused or failed VT switch reopens input with no suspend in between,
/// and a release poll may find no source left to take.
#[test]
fn a_reopened_source_keeps_its_keys_when_nothing_is_left_to_detach() {
    let mut seat = seat_with_a_prefix_and_the_vt_chord_held();
    let mut source = Some(());
    detach_input_source(&mut source, Some(&mut seat.lock), &mut desktop());
    seat.terminal = VirtualTerminalChordState::default();
    seat.key(LEFT_SHIFT, true);
    detach_input_source(&mut source, Some(&mut seat.lock), &mut desktop());
    seat.tap(B);
    seat.key(LEFT_SHIFT, false);
    seat.tap(ENTER);
    assert_eq!(seat.secret().as_deref(), Some("aB"));
}

/// t386: physical key 21 is Y on the US layout and Z on the German one. The
/// layout chosen in the launcher is the lock's, also after the input source
/// went, and neither a held Shift nor a dead key crosses.
#[test]
fn the_lock_types_with_the_layout_chosen_on_the_desktop() {
    const Z_OR_Y: u32 = 21;
    const DEAD_ACUTE: u32 = 13;
    const RIGHT_ALT: u32 = 100;
    let device = DeviceId::from_raw(3);
    let names = ("evdev", "pc105", "us,de", "", "grp:toggle");
    let mut desktop = TextKeyboard::new(
        names.0,
        names.1,
        names.2,
        names.3,
        names.4,
        "C.UTF-8".as_ref(),
    )
    .unwrap();
    let mut seat = Seat::new();
    let keyboard = SessionLockKeyboard::new(
        names.0,
        names.1,
        names.2,
        names.3,
        names.4,
        "C.UTF-8".as_ref(),
    )
    .unwrap();
    seat.lock = SessionLockInput::new(keyboard).unwrap();

    desktop.observe(device, RIGHT_ALT, true, true);
    desktop.observe(device, RIGHT_ALT, false, true);
    assert_eq!(
        desktop.observe(device, Z_OR_Y, true, true).0.as_deref(),
        Some("z")
    );
    desktop.observe(device, Z_OR_Y, false, true);
    assert_eq!(desktop.observe(device, DEAD_ACUTE, true, true).0, None);
    desktop.observe(device, LEFT_SHIFT, true, true);

    desktop.reset_pressed();
    seat.lock.select_group(desktop.locked_layout());
    seat.tap(Z_OR_Y);
    seat.key(LEFT_SHIFT, true);
    seat.tap(DEAD_ACUTE);
    let mut source = Some(());
    detach_input_source(&mut source, Some(&mut seat.lock), &mut desktop);
    seat.tap(Z_OR_Y);
    seat.tap(A);
    seat.tap(ENTER);
    assert_eq!(seat.secret().as_deref(), Some("zza"));

    assert_eq!(
        desktop.observe(device, Z_OR_Y, true, true).0.as_deref(),
        Some("z")
    );
}

#[test]
fn a_lost_input_source_releases_the_modifiers_of_the_desktop() {
    let mut desktop = desktop();
    desktop.observe(DeviceId::from_raw(3), LEFT_SHIFT, true, false);
    detach_input_source(&mut Some(()), None, &mut desktop);
    let text = desktop.observe(DeviceId::from_raw(4), A, true, true).0;
    assert_eq!(text.as_deref(), Some("a"));
}

#[test]
fn a_departed_keyboard_leaves_no_shift_in_the_lock() {
    let mut seat = Seat::new();
    seat.key(LEFT_SHIFT, true);
    seat.lock.remove_device(seat.device);
    seat.device = DeviceId::from_raw(9);
    seat.tap(A);
    seat.tap(ENTER);
    assert_eq!(seat.secret().as_deref(), Some("a"));
}

/// A key that starts a command is not part of the secret: neither the text nor
/// the edits nor the devices named for it show that it was pressed.
#[test]
fn a_command_key_leaves_the_secret_as_it_was() {
    const MUTE: u32 = 113;
    const VOLUME: u32 = 115;
    let type_secret = |seat: &mut Seat, command: bool| {
        for key in [A, B, BACKSPACE, B] {
            seat.tap(key);
            if command {
                assert_eq!(seat.tap(MUTE), SessionLockKeyOutcome::Consumed);
            }
        }
        seat.tap(ENTER);
        (
            seat.secret(),
            seat.lock.take_edits(),
            seat.lock.take_chords(),
        )
    };
    let mut seat = Seat::new();
    seat.lock.set_command_keys(vec![MUTE]);
    let marked = type_secret(&mut seat, true);
    assert_eq!(seat.lock.take_commands(), [MUTE; 4]);
    assert!(seat.lock.take_commands().is_empty());
    assert_eq!(marked, type_secret(&mut Seat::new(), false));
    assert_eq!(marked.0.as_deref(), Some("ab"));

    // The press alone names no device, and an unmarked key starts nothing.
    let mut seat = Seat::new();
    seat.lock.set_command_keys(vec![MUTE]);
    seat.tap(MUTE);
    assert!(seat.lock.take_unreported_held_devices().is_empty());
    seat.tap(VOLUME);
    assert_eq!(seat.lock.take_commands(), [MUTE]);
}

#[test]
fn a_command_key_does_nothing_with_a_modifier() {
    const MUTE: u32 = 113;
    const LEFT_SUPER: u32 = 125;
    for modifier in [LEFT_SHIFT, LEFT_CTRL, LEFT_ALT, LEFT_SUPER] {
        let mut seat = Seat::new();
        seat.lock.set_command_keys(vec![MUTE]);
        seat.key(modifier, true);
        assert_eq!(seat.tap(MUTE), SessionLockKeyOutcome::Consumed);
        assert!(seat.lock.take_commands().is_empty(), "{modifier}");
        seat.key(modifier, false);
        seat.tap(MUTE);
        assert_eq!(seat.lock.take_commands(), [MUTE], "{modifier}");
    }
}
