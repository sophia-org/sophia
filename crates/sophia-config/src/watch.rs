use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::thread;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigWatchEvent {
    Changed,
    Overflow,
}

#[derive(Debug)]
pub enum ConfigWatchError {
    MissingParent,
    MissingFilename,
    Initialize(String),
    AddWatch(String),
}

impl fmt::Display for ConfigWatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingParent => formatter.write_str("configuration path has no parent"),
            Self::MissingFilename => formatter.write_str("configuration path has no filename"),
            Self::Initialize(error) => write!(formatter, "initialize config watcher: {error}"),
            Self::AddWatch(error) => write!(formatter, "watch config directory: {error}"),
        }
    }
}

impl std::error::Error for ConfigWatchError {}

pub struct ConfigWatcher {
    receiver: Receiver<ConfigWatchEvent>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum WatchMode {
    Parent,
    Sources,
}

impl ConfigWatcher {
    pub fn spawn(path: &Path) -> Result<Self, ConfigWatchError> {
        if path
            .parent()
            .is_none_or(|parent| parent.as_os_str().is_empty())
        {
            return Err(ConfigWatchError::MissingParent);
        }
        if path.file_name().is_none() {
            return Err(ConfigWatchError::MissingFilename);
        }
        Self::start(vec![path.to_owned()], WatchMode::Parent)
    }

    /// Follow the personal profile through first creation and directory replacement.
    pub fn spawn_user_profile(path: &Path) -> Result<Self, ConfigWatchError> {
        Self::spawn_sources(&[path.to_owned()])
    }

    /// Watch the selected path and its resolved sources together. Both events
    /// mean to reread the group. Replace the watcher if the include set changes.
    pub fn spawn_sources(paths: &[PathBuf]) -> Result<Self, ConfigWatchError> {
        if paths.is_empty() || paths.len() > crate::DESKTOP_PROFILE_MAX_FILES + 1 {
            return Err(ConfigWatchError::Initialize(
                "invalid profile source count".into(),
            ));
        }
        let mut sources = Vec::with_capacity(paths.len());
        for path in paths {
            if path.file_name().is_none() {
                return Err(ConfigWatchError::MissingFilename);
            }
            let path = std::path::absolute(path)
                .map_err(|error| ConfigWatchError::Initialize(error.to_string()))?;
            if !sources.contains(&path) {
                sources.push(path);
            }
        }
        Self::start(sources, WatchMode::Sources)
    }

    fn start(paths: Vec<PathBuf>, mode: WatchMode) -> Result<Self, ConfigWatchError> {
        let (sender, receiver) = sync_channel(match mode {
            WatchMode::Parent => 8,
            WatchMode::Sources => 1,
        });
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = spawn_platform_watcher(paths, mode, sender, worker_stop)?;
        Ok(Self {
            receiver,
            stop,
            worker: Some(worker),
        })
    }

    pub fn try_recv(&self) -> Result<ConfigWatchEvent, TryRecvError> {
        self.receiver.try_recv()
    }
}

impl Drop for ConfigWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(target_os = "linux")]
use std::collections::BTreeMap;

#[cfg(target_os = "linux")]
struct LinuxWatches {
    fd: rustix::fd::OwnedFd,
    // Different paths can share a directory or even name the same inode.
    names: BTreeMap<i32, BTreeMap<std::ffi::OsString, LinuxWatchObservation>>,
}

#[cfg(target_os = "linux")]
impl LinuxWatches {
    fn arm(paths: &[PathBuf], mode: WatchMode) -> Result<Self, ConfigWatchError> {
        use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
        use rustix::io::Errno;

        let fd = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)
            .map_err(|error| ConfigWatchError::Initialize(error.to_string()))?;
        let mut watches = Self {
            fd,
            names: BTreeMap::new(),
        };
        let mut flags = WatchFlags::ATTRIB
            | WatchFlags::CLOSE_WRITE
            | WatchFlags::CREATE
            | WatchFlags::DELETE
            | WatchFlags::MOVED_FROM
            | WatchFlags::MOVED_TO;
        if mode == WatchMode::Sources {
            flags |= WatchFlags::ONLYDIR | WatchFlags::MOVE_SELF | WatchFlags::DELETE_SELF;
        }
        for path in paths {
            // Arm each directory before trying the next one. A concurrent
            // mkdir is either visible to add_watch or queued on its parent.
            let mut children = vec![path.as_path()];
            if mode == WatchMode::Sources {
                children.extend(path.ancestors().skip(1).filter(|p| p.file_name().is_some()));
            }
            for child in children.into_iter().rev() {
                let dir = child.parent().ok_or(ConfigWatchError::MissingParent)?;
                let name = child.file_name().ok_or(ConfigWatchError::MissingFilename)?;
                let wd = match inotify::add_watch(&watches.fd, dir, flags) {
                    Ok(wd) => wd,
                    Err(Errno::NOENT | Errno::NOTDIR) if mode == WatchMode::Sources => break,
                    Err(error) => return Err(ConfigWatchError::AddWatch(error.to_string())),
                };
                let entries = watches.names.entry(wd).or_default();
                if child == path {
                    entries
                        .entry(name.to_owned())
                        .or_insert(LinuxWatchObservation::Changed);
                } else {
                    entries.insert(name.to_owned(), LinuxWatchObservation::Rearm);
                }
            }
        }
        Ok(watches)
    }
}

#[cfg(target_os = "linux")]
fn spawn_platform_watcher(
    paths: Vec<PathBuf>,
    mode: WatchMode,
    sender: SyncSender<ConfigWatchEvent>,
    stop: Arc<AtomicBool>,
) -> Result<thread::JoinHandle<()>, ConfigWatchError> {
    use std::time::{Duration, Instant};

    const POLL_INTERVAL: Duration = Duration::from_millis(25);
    const QUIET_DEBOUNCE: Duration = Duration::from_millis(100);
    const MAX_DEBOUNCE: Duration = Duration::from_secs(1);

    let mut watches = LinuxWatches::arm(&paths, mode)?;

    Ok(thread::spawn(move || {
        let mut first_change = None;
        let mut last_change = None;
        while !stop.load(Ordering::Acquire) {
            let observed = drain_linux_events(&watches, mode);
            if mode == WatchMode::Sources
                && matches!(
                    observed,
                    LinuxWatchObservation::Rearm | LinuxWatchObservation::Overflow
                )
            {
                // Subscribe before notifying the reader. Its reread covers
                // the entire group, including changes during replacement.
                let Ok(next) = LinuxWatches::arm(&paths, mode) else {
                    let _ = sender.try_send(ConfigWatchEvent::Overflow);
                    return;
                };
                watches = next;
            }
            let now = Instant::now();
            match observed {
                LinuxWatchObservation::Changed | LinuxWatchObservation::Rearm => {
                    first_change.get_or_insert(now);
                    last_change = Some(now);
                }
                LinuxWatchObservation::Overflow => {
                    let _ = sender.try_send(ConfigWatchEvent::Overflow);
                    first_change = None;
                    last_change = None;
                }
                LinuxWatchObservation::Idle => {}
            }
            if first_change.is_some_and(|first| now.duration_since(first) >= MAX_DEBOUNCE)
                || last_change.is_some_and(|last| now.duration_since(last) >= QUIET_DEBOUNCE)
            {
                let _ = sender.try_send(ConfigWatchEvent::Changed);
                first_change = None;
                last_change = None;
            }
            thread::sleep(POLL_INTERVAL);
        }
    }))
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LinuxWatchObservation {
    Idle,
    Changed,
    Rearm,
    Overflow,
}

#[cfg(target_os = "linux")]
fn drain_linux_events(watches: &LinuxWatches, mode: WatchMode) -> LinuxWatchObservation {
    use rustix::fs::inotify::{ReadFlags, Reader};
    use rustix::io::Errno;
    use std::ffi::OsStr;
    use std::mem::MaybeUninit;
    use std::os::unix::ffi::OsStrExt;

    let mut buffer = [MaybeUninit::uninit(); 16_384];
    let mut reader = Reader::new(&watches.fd, &mut buffer);
    let mut observation = LinuxWatchObservation::Idle;
    loop {
        match reader.next() {
            Ok(event) if event.events().contains(ReadFlags::QUEUE_OVERFLOW) => {
                return LinuxWatchObservation::Overflow;
            }
            Ok(event) => {
                if mode == WatchMode::Sources
                    && event.events().intersects(
                        ReadFlags::MOVE_SELF
                            | ReadFlags::DELETE_SELF
                            | ReadFlags::IGNORED
                            | ReadFlags::UNMOUNT,
                    )
                {
                    return LinuxWatchObservation::Rearm;
                }
                if let Some(name) = event.file_name()
                    && let Some(entries) = watches.names.get(&event.wd())
                    && let Some(&change) = entries.get(OsStr::from_bytes(name.to_bytes()))
                {
                    if change == LinuxWatchObservation::Rearm {
                        return change;
                    }
                    observation = change;
                }
            }
            Err(Errno::AGAIN) => return observation,
            Err(_) => return LinuxWatchObservation::Overflow,
        }
        // A busy directory must not starve the debounce deadline or shutdown.
        if reader.is_buffer_empty() {
            return observation;
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn spawn_platform_watcher(
    _paths: Vec<PathBuf>,
    _mode: WatchMode,
    _sender: SyncSender<ConfigWatchEvent>,
    _stop: Arc<AtomicBool>,
) -> Result<thread::JoinHandle<()>, ConfigWatchError> {
    Err(ConfigWatchError::Initialize(
        "hot reload currently requires Linux inotify".to_owned(),
    ))
}
