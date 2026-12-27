//! One keyboard state for a seat, with two layouts, Level 3 and two devices.
//! Expected symbols are read by a separate XKB state from the published text,
//! the group and the mask alone, as an application would.
use sophia_engine::{SeatKeySnapshot, SeatKeyboard};
use sophia_protocol::DeviceId;
use xkbcommon::xkb;

const Y: u32 = 21;
const Q: u32 = 16;
const LEFT_SHIFT: u32 = 42;
const RIGHT_ALT: u32 = 100;
const CAPS: u32 = 58;
const NUM: u32 = 69;
const LEFT_ALT: u32 = 56;
const CONTROL: u32 = 29;
const SHIFT: u8 = 1;
const CONTROL_ON: u8 = 1 << 1;
const CAPS_ON: u8 = 1 << 4;
const NUM_ON: u8 = 1 << 5;
const LEVEL_3: u8 = 1 << 6;
const LEVEL_5: u8 = 1 << 7;

fn one() -> DeviceId {
    DeviceId::from_raw(1)
}

fn two() -> DeviceId {
    DeviceId::from_raw(2)
}

fn seat() -> SeatKeyboard {
    SeatKeyboard::new("evdev", "pc105", "us,de", "", "grp:alt_shift_toggle").unwrap()
}

fn press(seat: &mut SeatKeyboard, key: u32) -> SeatKeySnapshot {
    seat.key(one(), key, true).unwrap().after
}

fn release(seat: &mut SeatKeyboard, key: u32) -> SeatKeySnapshot {
    seat.key(one(), key, false).unwrap().after
}

fn toggle_layout(seat: &mut SeatKeyboard) -> SeatKeySnapshot {
    press(seat, LEFT_ALT);
    press(seat, LEFT_SHIFT);
    release(seat, LEFT_SHIFT);
    release(seat, LEFT_ALT)
}

/// An application: it has the text, and for each key the mask and the group.
fn symbol(text: &str, at: SeatKeySnapshot, key: u32) -> String {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap = xkb::Keymap::new_from_string(
        &context,
        text.to_owned(),
        xkb::KEYMAP_FORMAT_TEXT_V1,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )
    .unwrap();
    let names = [
        "Shift", "Control", "Mod1", "Mod4", "Lock", "Mod2", "Mod5", "Mod3",
    ];
    let mask = (0..).zip(names).fold(0, |mask, (bit, name)| {
        mask | u32::from(at.modifiers >> bit & 1) << keymap.mod_get_index(name)
    });
    let mut state = xkb::State::new(&keymap);
    state.update_mask(mask, 0, 0, at.group, 0, 0);
    state.key_get_utf8(xkb::Keycode::new(key + 8))
}

#[test]
fn both_layouts_and_level_three_reach_an_application() {
    let mut seat = seat();
    let text = seat.keymap_text();
    assert_eq!(symbol(&text, seat.snapshot(), Y), "y");
    let german = toggle_layout(&mut seat);
    assert_eq!(
        german,
        SeatKeySnapshot {
            modifiers: 0,
            group: 1
        }
    );
    assert_eq!(symbol(&text, german, Y), "z");
    let level_3 = press(&mut seat, RIGHT_ALT);
    assert_eq!(level_3.modifiers, LEVEL_3);
    assert_eq!(symbol(&text, level_3, Q), "@");
    release(&mut seat, RIGHT_ALT);
    let shifted = press(&mut seat, LEFT_SHIFT);
    assert_eq!(symbol(&text, shifted, Y), "Z");
    release(&mut seat, LEFT_SHIFT);
    assert_eq!(toggle_layout(&mut seat).group, 0);
    assert_eq!(seat.keymap_text(), text, "a layout change is no new keymap");
}

#[test]
fn a_layout_with_a_fifth_level_reaches_an_application() {
    const N: u32 = 36;
    const LESS: u32 = 86;
    let mut seat = SeatKeyboard::new("evdev", "pc105", "us,de", ",neo", "grp:alt_shift_toggle");
    let seat = seat.as_mut().unwrap();
    let text = seat.keymap_text();
    let neo = toggle_layout(seat);
    assert_eq!(symbol(&text, neo, N), "n");
    let level_3 = press(seat, CAPS);
    assert_eq!(level_3.modifiers, LEVEL_3);
    assert_eq!(symbol(&text, level_3, N), "(");
    release(seat, CAPS);
    let level_5 = press(seat, LESS);
    assert_eq!(level_5.modifiers, LEVEL_5);
    assert_eq!(symbol(&text, level_5, N), "4");
    let both = press(seat, CAPS);
    assert_eq!(both.modifiers, LEVEL_3 | LEVEL_5);
    assert_eq!(symbol(&text, both, N), "\u{2115}");
}

#[test]
fn a_transition_states_what_held_before_and_after_it() {
    let mut seat = seat();
    let down = seat.key(one(), LEFT_SHIFT, true).unwrap();
    assert_eq!((down.before.modifiers, down.after.modifiers), (0, SHIFT));
    let up = seat.key(one(), LEFT_SHIFT, false).unwrap();
    assert_eq!((up.before.modifiers, up.after.modifiers), (SHIFT, 0));
    // The group can change while a key is held and no modifier differs after.
    press(&mut seat, Y);
    assert_eq!(toggle_layout(&mut seat).group, 1);
    assert_eq!(seat.key(one(), Y, false).unwrap().before.group, 1);
}

#[test]
fn a_key_held_on_two_devices_is_one_key() {
    let mut seat = seat();
    assert!(seat.key(one(), LEFT_SHIFT, true).is_some());
    assert_eq!(seat.key(two(), LEFT_SHIFT, true), None);
    assert_eq!(seat.key(one(), LEFT_SHIFT, true), None, "a repeat");
    assert_eq!(seat.key(one(), LEFT_SHIFT, false), None);
    assert_eq!(seat.key(one(), LEFT_SHIFT, false), None, "not held by it");
    assert_eq!(seat.snapshot().modifiers, SHIFT);
    assert!(seat.key(two(), LEFT_SHIFT, false).is_some());
    assert_eq!(seat.snapshot().modifiers, 0);
    // A lock turns once, however many devices press it together.
    for (device, pressed) in [(one(), true), (two(), true), (one(), false), (two(), false)] {
        seat.key(device, CAPS, pressed);
    }
    assert_eq!(seat.snapshot().modifiers, CAPS_ON);
}

#[test]
fn a_departed_device_gives_back_only_its_own_share() {
    let mut seat = seat();
    press(&mut seat, LEFT_SHIFT);
    press(&mut seat, CONTROL);
    seat.key(two(), LEFT_SHIFT, true);
    let released = seat.remove_device(one());
    let keys: Vec<_> = released.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, [CONTROL]);
    assert_eq!(released[0].1.before.modifiers, SHIFT | CONTROL_ON);
    assert_eq!(seat.snapshot().modifiers, SHIFT);
    assert!(seat.remove_device(one()).is_empty());
    assert_eq!(seat.remove_device(two()).len(), 1);
}

#[test]
fn a_lost_seat_keeps_its_locks_and_layout_and_forgets_its_keys() {
    let mut seat = seat();
    toggle_layout(&mut seat);
    for lock in [CAPS, NUM] {
        press(&mut seat, lock);
        release(&mut seat, lock);
    }
    press(&mut seat, LEFT_SHIFT);
    seat.release_all();
    let kept = SeatKeySnapshot {
        modifiers: CAPS_ON | NUM_ON,
        group: 1,
    };
    assert_eq!(seat.snapshot(), kept);
    assert_eq!(seat.key(one(), LEFT_SHIFT, false), None, "a late release");
    press(&mut seat, LEFT_SHIFT);
    assert_eq!(release(&mut seat, LEFT_SHIFT), kept);
}

#[test]
fn codes_outside_the_native_record_change_nothing() {
    let mut seat = seat();
    for key in [0, 768, u32::MAX] {
        assert_eq!(seat.key(one(), key, true), None);
        assert_eq!(seat.key(one(), key, false), None);
    }
    assert!(seat.remove_device(one()).is_empty());
    assert!(SeatKeyboard::new("evdev", "pc105", "no-such-layout", "", "").is_err());
}
