//! A selected profile may delegate wallpaper choice to the user. No other
//! setting, include or command from that file is ever followed here.
use sophia_config::{ConfigWatcher, DesktopWallpaper, parse_wallpaper_settings, read_config_file};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
};

type Rules = Arc<[DesktopWallpaper]>;
type ReadResult = Result<Rules, &'static str>;

#[derive(Default)]
pub(super) struct Personal {
    path: Option<PathBuf>,
    watch: Option<ConfigWatcher>,
    reading: Option<mpsc::Receiver<ReadResult>>,
    dirty: bool,
    pub(super) rules: Rules,
}

impl Personal {
    pub(super) fn configure(&mut self, enabled: bool, selected: Option<&Path>) {
        let path = enabled
            .then(sophia_config::default_user_config_root)
            .flatten()
            .map(|root| root.join("sophia/desktop.kdl"))
            .filter(|p| Some(p.as_path()) != selected);
        if self.path != path {
            *self = path.map(Self::start).unwrap_or_default();
        }
    }

    fn start(path: PathBuf) -> Self {
        let watch = ConfigWatcher::spawn_user_profile(&path)
            .map_err(|error| {
                crate::session_eprintln!(
                    "sophia_wallpaper schema=1 source=personal status=not_watched detail={error}"
                );
            })
            .ok();
        Self {
            path: Some(path),
            watch,
            dirty: true,
            ..Self::default()
        }
    }

    pub(super) fn refresh(&mut self) {
        self.dirty = self.path.is_some();
    }

    /// Coalesce a burst into at most one running read and one follow-up.
    /// Never let a superseded result overwrite a later observation.
    pub(super) fn poll(&mut self, wake: impl FnOnce() -> sophia_wake::Notifier) -> bool {
        let Some(path) = self.path.as_ref() else {
            return false;
        };
        if let Some(watch) = self.watch.as_ref() {
            while watch.try_recv().is_ok() {
                self.dirty = true;
            }
        }
        if let Some(worker) = self.reading.as_ref() {
            let result = match worker.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => Err("reader-stopped"),
                Ok(result) => result,
            };
            self.reading = None;
            if !self.dirty {
                match result {
                    Ok(next) if next != self.rules => {
                        self.rules = next;
                        return true;
                    }
                    Err(reason) => refused(reason),
                    Ok(_) => {}
                }
            }
        }
        if std::mem::take(&mut self.dirty) {
            let path = path.clone();
            let (send, receive) = mpsc::sync_channel(1);
            let notify = wake();
            let start = std::thread::Builder::new()
                .name("wallpaper-settings".into())
                .spawn(move || {
                    if send.send(read(&path)).is_ok() {
                        notify.notify();
                    }
                });
            if start.is_ok() {
                self.reading = Some(receive);
            } else {
                refused("reader-start");
            }
        }
        false
    }
}

fn refused(reason: &str) {
    crate::session_eprintln!(
        "sophia_wallpaper schema=1 source=personal status=refused reason={reason}"
    );
}

fn read(path: &Path) -> ReadResult {
    match path.symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Arc::default()),
        Err(_) => return Err("unreadable"),
        Ok(meta) if !meta.is_file() => return Err("not-regular"),
        Ok(_) => {}
    }
    let bytes = read_config_file(path).map_err(|e| match e {
        sophia_config::ConfigIoError::UnsafeMode => "unsafe-mode",
        sophia_config::ConfigIoError::UnsafeOwner => "unsafe-owner",
        sophia_config::ConfigIoError::TooLarge { .. } => "too-large",
        _ => "unreadable",
    })?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "invalid")?;
    parse_wallpaper_settings(text)
        .map(Arc::from)
        .map_err(|_| "invalid")
}

#[path = "../../../tests/support/background_personal.rs"]
mod tests;
