//! Commands that marked keys start while the session is locked (t430).
//!
//! They are those registered when the lock began: a profile taken meanwhile
//! changes them only for the next lock.

use super::*;

#[derive(Clone)]
pub(super) struct LockedCommand {
    key: u32,
    pub(super) command: Arc<SessionApplicationSpec>,
    pub(super) repeat: bool,
}

#[derive(Default)]
pub(super) struct LockedCommands(Vec<LockedCommand>);

impl LockedCommands {
    pub(super) fn new(
        shortcuts: &sophia_config::DesktopShortcutCandidate,
        command: impl Fn(&str) -> Option<Arc<SessionApplicationSpec>>,
    ) -> Self {
        Self(
            shortcuts
                .bindings
                .iter()
                .filter(|binding| binding.while_locked)
                .filter_map(|binding| {
                    let sophia_config::DesktopShortcutTarget::LaunchApplication(name) =
                        &binding.target
                    else {
                        return None;
                    };
                    let key =
                        sophia_config::desktop_shortcut_evdev_keycode(&binding.chord.trigger)?;
                    Some(LockedCommand {
                        key,
                        command: command(name)?,
                        repeat: binding.repeat,
                    })
                })
                .collect(),
        )
    }

    pub(super) fn keys(&self) -> Vec<u32> {
        self.0.iter().map(|locked| locked.key).collect()
    }

    pub(super) fn get(&self, key: u32) -> Option<LockedCommand> {
        self.0.iter().find(|locked| locked.key == key).cloned()
    }
}

/// Starts the command of a marked key, unless the one the key started before
/// still runs or the session is full. False if it could not be started.
pub(super) fn start_key_command(
    key: u32,
    command: &SessionApplicationSpec,
    children: &mut Vec<ManagedSessionChild>,
    spawn: impl FnOnce(
        &SessionApplicationSpec,
    ) -> std::io::Result<crate::namespace_launch::ApplicationProcess>,
) -> bool {
    if children
        .iter()
        .any(|child| child.started_by_key == Some(key))
        || children.len() >= crate::session_actions::SESSION_ACTION_APPLICATION_CAPACITY
    {
        return true;
    }
    match spawn(command) {
        Ok(process) => {
            let mut child = ManagedSessionChild::new(Some(command.id.clone()), process);
            child.started_by_key = Some(key);
            children.push(child);
            true
        }
        Err(error) => {
            crate::session_eprintln!(
                "sophia_session_app schema=2 status=failed source=key id={} reason=spawn error={error}",
                command.id,
            );
            false
        }
    }
}
