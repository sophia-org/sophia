//! A save requests the same transaction as the explicit reload action.
//! Only a published profile can replace the set of watched sources.
use sophia_config::{ConfigGeneration, ConfigWatcher, DesktopProfileGeneration};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::TryRecvError,
};

#[derive(Default)]
pub(super) struct ProfileWatch {
    generation: Option<ConfigGeneration>,
    paths: Vec<PathBuf>,
    group: Option<ConfigWatcher>,
}

impl ProfileWatch {
    pub(super) fn changed(
        &mut self,
        root: Option<&Path>,
        profile: &DesktopProfileGeneration,
    ) -> bool {
        let Some(root) = root else { return false };
        let mut dirty = false;
        if self.generation != Some(profile.generation) {
            self.generation = Some(profile.generation);
            let mut paths = profile.sources.clone();
            if !paths.iter().any(|p| p == root) {
                paths.push(root.to_owned());
            }
            if self.paths != paths {
                match ConfigWatcher::spawn_sources(&paths) {
                    Ok(group) => {
                        // An editor can save the new include between validation
                        // and subscription. Recheck once under the new watch.
                        dirty = self.group.is_some();
                        self.paths = paths;
                        self.group = Some(group);
                    }
                    Err(error) => crate::session_eprintln!(
                        "sophia_live_desktop_profile schema=2 status=not_watched detail={error}"
                    ),
                }
            }
        }
        if let Some(group) = self.group.as_ref() {
            loop {
                match group.try_recv() {
                    Ok(_) => dirty = true,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.group = None;
                        self.paths.clear();
                        self.generation = None;
                        dirty = true;
                        break;
                    }
                }
            }
        }
        dirty
    }
}

#[path = "../../tests/support/profile_watch.rs"]
mod tests;
