use super::*;
use crate::live_session::held_command::{HeldCommand, repeating_key};
use crate::live_session::locked_commands::{LockedCommands, start_key_command};
use sophia_config::{
    DesktopSessionShortcut, DesktopShortcutBinding, DesktopShortcutBindingKind,
    DesktopShortcutChord, DesktopShortcutModifiers, DesktopShortcutTarget,
};
use sophia_protocol::{InputEventKind, InputEventPacket};

const MUTE: u32 = 113;
const VOLUME_DOWN: u32 = 114;

fn bind(
    trigger: &str,
    while_locked: bool,
    target: DesktopShortcutTarget,
) -> DesktopShortcutBinding {
    DesktopShortcutBinding {
        label: None,
        group: None,
        chord: DesktopShortcutChord {
            kind: DesktopShortcutBindingKind::Key,
            modifiers: DesktopShortcutModifiers::NONE,
            trigger: trigger.to_owned(),
        },
        steps: Vec::new(),
        hold_ms: None,
        while_locked,
        repeat: false,
        target,
    }
}

fn locked() -> LockedCommands {
    let launch = |name: &str| DesktopShortcutTarget::LaunchApplication(name.to_owned());
    let candidate = sophia_config::DesktopShortcutCandidate {
        generation: sophia_config::ConfigGeneration::INITIAL,
        digest: sophia_config::ConfigDigest::new([7; 32]),
        profile: "test".to_owned(),
        bindings: vec![
            bind("XF86AudioMute", true, launch("mute")),
            bind("XF86AudioLowerVolume", true, launch("lower")),
            bind("XF86AudioRaiseVolume", false, launch("mute")),
            bind("XF86AudioMicMute", true, launch("not-registered")),
            bind(
                "XF86MonBrightnessUp",
                true,
                DesktopShortcutTarget::Session(DesktopSessionShortcut::LaunchTerminal),
            ),
        ],
        leaders: Vec::new(),
        timing: sophia_config::DesktopShortcutTiming::default(),
    };
    LockedCommands::new(&candidate, |name| {
        ["mute", "lower"].contains(&name).then(|| {
            Arc::new(SessionApplicationSpec {
                id: name.to_owned(),
                executable: "/usr/bin/true".into(),
                arguments: Vec::new(),
                placement_classification: None,
            })
        })
    })
}

fn start(
    commands: &LockedCommands,
    key: u32,
    children: &mut Vec<ManagedSessionChild>,
    spawn: impl FnOnce(
        &SessionApplicationSpec,
    ) -> std::io::Result<crate::namespace_launch::ApplicationProcess>,
) -> bool {
    commands
        .get(key)
        .is_none_or(|locked| start_key_command(key, &locked.command, children, spawn))
}

/// In a group of its own, as Session starts its programs and ends them.
fn sleeper(
    _: &SessionApplicationSpec,
) -> std::io::Result<crate::namespace_launch::ApplicationProcess> {
    use std::os::unix::process::CommandExt;
    std::process::Command::new("sleep")
        .arg("60")
        .process_group(0)
        .spawn()
        .map(Into::into)
}

fn end(children: &mut Vec<ManagedSessionChild>) {
    for mut child in children.drain(..) {
        child.terminate(true).unwrap();
    }
}

#[test]
fn only_marked_binds_with_a_registered_command_work_while_locked() {
    assert_eq!(locked().keys(), [MUTE, VOLUME_DOWN]);
}

#[test]
fn a_locked_key_starts_its_command_once_until_it_ends() {
    let commands = locked();
    let mut children = Vec::new();
    start(&commands, MUTE, &mut children, sleeper);
    start(&commands, MUTE, &mut children, |_| panic!("it still runs"));
    start(&commands, 115, &mut children, |_| panic!("not marked"));
    start(&commands, VOLUME_DOWN, &mut children, sleeper);
    let started = |children: &[ManagedSessionChild]| {
        children
            .iter()
            .map(|child| (child.id.clone(), child.started_by_key))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        started(&children),
        [
            (Some("mute".to_owned()), Some(MUTE)),
            (Some("lower".to_owned()), Some(VOLUME_DOWN)),
        ]
    );
    end(&mut children);
    start(&commands, MUTE, &mut children, sleeper);
    assert_eq!(children.len(), 1);
    end(&mut children);
}

#[test]
fn a_failed_start_and_a_full_session_leave_the_children_as_they_were() {
    let commands = locked();
    let mut children = Vec::new();
    let started = start(&commands, MUTE, &mut children, |_| {
        Err(std::io::ErrorKind::NotFound.into())
    });
    assert!(!started);
    assert!(children.is_empty());
    let idle = SessionApplicationSpec {
        id: "idle".to_owned(),
        executable: "/usr/bin/true".into(),
        arguments: Vec::new(),
        placement_classification: None,
    };
    for _ in 0..crate::session_actions::SESSION_ACTION_APPLICATION_CAPACITY {
        children.push(ManagedSessionChild::new(None, sleeper(&idle).unwrap()));
    }
    start(&commands, MUTE, &mut children, |_| panic!("no room"));
    end(&mut children);
}

const KEYBOARD: DeviceId = DeviceId::from_raw(1);
const OTHER: DeviceId = DeviceId::from_raw(2);
const LETTER: u32 = 30;
const SHIFT: u32 = 42;
const TIMING: sophia_config::RepeatConfig = sophia_config::RepeatConfig {
    delay_msec: 400,
    interval_msec: 25,
};

fn event(device: DeviceId, kind: InputEventKind) -> InputEventPacket {
    InputEventPacket {
        serial: 1,
        seat: SeatId::from_raw(1),
        device,
        time_msec: 0,
        target_surface: None,
        global_position: None,
        local_position: None,
        kind,
    }
}

fn key(device: DeviceId, keycode: u32, pressed: bool) -> InputEventPacket {
    event(device, InputEventKind::Key { keycode, pressed })
}

/// The volume key pressed at 0, and its bind fired.
fn held() -> HeldCommand {
    let mut held = HeldCommand::default();
    held.observe(&[key(KEYBOARD, VOLUME_DOWN, true)]);
    fire(&mut held, VOLUME_DOWN, 0);
    held
}

fn fire(held: &mut HeldCommand, keycode: u32, now: u64) {
    let command = locked().get(MUTE).unwrap().command;
    held.fired(keycode, command, TIMING, now);
}

fn due(held: &mut HeldCommand, now: u64) -> Option<u32> {
    held.due(now).map(|(key, _)| key)
}

#[test]
fn a_held_key_repeats_ten_times_a_second_and_saves_nothing_up() {
    let mut held = held();
    assert_eq!(held.wait(150), Some(Duration::from_millis(250)));
    assert_eq!(due(&mut held, 399), None);
    assert_eq!(due(&mut held, 400), Some(VOLUME_DOWN));
    assert_eq!(due(&mut held, 499), None);
    assert_eq!(due(&mut held, 500), Some(VOLUME_DOWN));
    // The owner comes back three seconds late.
    assert_eq!(due(&mut held, 3500), Some(VOLUME_DOWN));
    assert_eq!(due(&mut held, 3500), None);
    assert_eq!(held.wait(3500), Some(Duration::from_millis(100)));
}

#[test]
fn nothing_is_waited_for_unless_a_marked_key_is_held() {
    let mut idle = HeldCommand::default();
    assert_eq!(idle.wait(0), None);
    idle.observe(&[key(KEYBOARD, LETTER, true)]);
    assert_eq!(idle.wait(0), None);
    // Down and up in one batch: the bind fires, and nothing is held.
    idle.observe(&[
        key(KEYBOARD, VOLUME_DOWN, true),
        key(KEYBOARD, VOLUME_DOWN, false),
    ]);
    fire(&mut idle, VOLUME_DOWN, 0);
    assert_eq!(idle.wait(0), None);
}

#[test]
fn release_modifier_departure_and_stop_end_the_repeat() {
    for end in [
        key(KEYBOARD, VOLUME_DOWN, false),
        key(KEYBOARD, SHIFT, true),
        key(OTHER, SHIFT, false),
        event(KEYBOARD, InputEventKind::DeviceRemoved),
    ] {
        let mut held = held();
        held.observe(std::slice::from_ref(&end));
        assert_eq!(held.wait(0), None, "{end:?}");
        assert_eq!(due(&mut held, 9000), None);
    }
    let mut held = held();
    held.stop();
    // Still down, as when the lock begins: only a new press counts.
    fire(&mut held, VOLUME_DOWN, 0);
    assert_eq!(held.wait(0), None);
}

#[test]
fn only_its_own_key_on_its_own_keyboard_ends_the_repeat() {
    let mut held = held();
    held.observe(&[
        key(KEYBOARD, LETTER, true),
        key(KEYBOARD, LETTER, false),
        key(OTHER, VOLUME_DOWN, false),
        event(OTHER, InputEventKind::DeviceRemoved),
    ]);
    assert_eq!(due(&mut held, 400), Some(VOLUME_DOWN));
}

#[test]
fn the_marked_key_pressed_last_takes_over() {
    let mut held = held();
    held.observe(&[key(KEYBOARD, 115, true)]);
    fire(&mut held, 115, 450);
    assert_eq!(due(&mut held, 849), None);
    assert_eq!(due(&mut held, 850), Some(115));
    held.observe(&[key(KEYBOARD, VOLUME_DOWN, false)]);
    assert_eq!(due(&mut held, 950), Some(115));
    held.observe(&[key(KEYBOARD, 115, false)]);
    assert_eq!(held.wait(950), None);
}

#[test]
fn only_a_marked_bind_of_its_own_application_starts_directly() {
    let launch = || DesktopShortcutTarget::LaunchApplication("volume".to_owned());
    let mut marked = bind("XF86AudioLowerVolume", false, launch());
    marked.repeat = true;
    let mut candidate = sophia_config::DesktopShortcutCandidate {
        generation: sophia_config::ConfigGeneration::INITIAL,
        digest: sophia_config::ConfigDigest::new([7; 32]),
        profile: "test".to_owned(),
        bindings: vec![marked, bind("XF86AudioMute", true, launch())],
        leaders: Vec::new(),
        timing: sophia_config::DesktopShortcutTiming::default(),
    };
    let of = |candidate: &_, name| repeating_key(candidate, |bound| bound == name);
    assert_eq!(of(&candidate, "volume"), None);
    candidate.bindings.pop();
    assert_eq!(of(&candidate, "volume"), Some(VOLUME_DOWN));
    assert_eq!(of(&candidate, "terminal"), None);
    candidate.bindings[0].repeat = false;
    assert_eq!(of(&candidate, "volume"), None);
}
