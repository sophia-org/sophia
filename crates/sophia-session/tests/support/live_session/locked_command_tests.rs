use super::*;
use crate::live_session::locked_commands::LockedCommands;
use sophia_config::{
    DesktopSessionShortcut, DesktopShortcutBinding, DesktopShortcutBindingKind,
    DesktopShortcutChord, DesktopShortcutModifiers, DesktopShortcutTarget,
};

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
    commands.start(MUTE, &mut children, sleeper);
    commands.start(MUTE, &mut children, |_| panic!("it still runs"));
    commands.start(115, &mut children, |_| panic!("not marked"));
    commands.start(VOLUME_DOWN, &mut children, sleeper);
    let started = |children: &[ManagedSessionChild]| {
        children
            .iter()
            .map(|child| (child.id.clone(), child.locked_key))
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
    commands.start(MUTE, &mut children, sleeper);
    assert_eq!(children.len(), 1);
    end(&mut children);
}

#[test]
fn a_failed_start_and_a_full_session_leave_the_children_as_they_were() {
    let commands = locked();
    let mut children = Vec::new();
    commands.start(MUTE, &mut children, |_| {
        Err(std::io::ErrorKind::NotFound.into())
    });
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
    commands.start(MUTE, &mut children, |_| panic!("no room"));
    end(&mut children);
}
