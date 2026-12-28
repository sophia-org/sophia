//! Commands that marked keys start while the session is locked (t430).
//!
//! They are those registered when the lock began: a profile taken meanwhile
//! changes them only for the next lock.

use super::*;

#[derive(Default)]
pub(super) struct LockedCommands(Vec<(u32, Arc<SessionApplicationSpec>)>);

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
                    Some((key, command(name)?))
                })
                .collect(),
        )
    }

    pub(super) fn keys(&self) -> Vec<u32> {
        self.0.iter().map(|(key, _)| *key).collect()
    }

    /// Starts the key's command, unless the one it started before still runs.
    pub(super) fn start(
        &self,
        key: u32,
        children: &mut Vec<ManagedSessionChild>,
        spawn: impl FnOnce(
            &SessionApplicationSpec,
        ) -> std::io::Result<crate::namespace_launch::ApplicationProcess>,
    ) {
        let Some((_, command)) = self.0.iter().find(|(known, _)| *known == key) else {
            return;
        };
        if children.iter().any(|child| child.locked_key == Some(key))
            || children.len() >= crate::session_actions::SESSION_ACTION_APPLICATION_CAPACITY
        {
            return;
        }
        match spawn(command) {
            Ok(process) => {
                let mut child = ManagedSessionChild::new(Some(command.id.clone()), process);
                child.locked_key = Some(key);
                children.push(child);
            }
            Err(error) => crate::session_eprintln!(
                "sophia_session_app schema=2 status=failed source=locked_key id={} reason=spawn error={error}",
                command.id,
            ),
        }
    }
}
