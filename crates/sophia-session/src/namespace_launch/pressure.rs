//! A bad or expired sample must never pause a funded lane,
//! renew a validation deadline, or release a source or an image.
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

mod linux;

const PERIOD: Duration = Duration::from_millis(250);
const FRESH: Duration = Duration::from_secs(2);
const HEALTHY: u8 = 4;
const KIB: u64 = 1024;
// A paired bar adds a second destination pair, never a second source.
const EXTENT: u64 = (4 << 20) + 65536;
pub(crate) const NEW_LANE: u64 = 3 * EXTENT;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) const NEW_BAR: u64 = 5 * EXTENT;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) const SHELL_LAUNCH: u64 = if cfg!(feature = "native-pixel-popout") {
    NEW_BAR
} else {
    NEW_LANE
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Role {
    Native,
    Shell,
}
use Role::*;

impl Role {
    fn name(self) -> &'static str {
        match self {
            Native => "native",
            Shell => "shell",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum State {
    Normal,
    Restricted,
    Critical,
}
use State::*;

impl State {
    fn name(self) -> &'static str {
        match self {
            Normal => "normal",
            Restricted => "restricted",
            Critical => "critical",
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Sample {
    current: u64,
    limit: u64,
    high: u64,
    hard: [u64; 3],
}

fn percent(bytes: u64, pct: u64) -> u64 {
    (u128::from(bytes) * u128::from(pct) / 100) as u64
}

struct Gauge {
    state: State,
    previous: Option<Sample>,
    healthy: u8,
    measured_critical: bool,
}

impl Gauge {
    fn new() -> Self {
        Self {
            state: Normal,
            previous: None,
            healthy: 0,
            measured_critical: false,
        }
    }

    fn observe(&mut self, sample: Option<Sample>, tick: bool) -> (State, u64) {
        let Some(s) = sample else {
            self.healthy = 0;
            self.measured_critical = false;
            self.state = Critical;
            return (Critical, 0);
        };
        let last = self.previous.replace(s).unwrap_or(s);
        let warning = percent(s.limit, 85);
        let level =
            if s.current >= percent(s.limit, 95) || s.hard != last.hard || s.high < last.high {
                Critical
            } else if s.current >= warning || s.high != last.high {
                Restricted
            } else {
                Normal
            };
        // Notifications may tighten admission immediately. Only spaced
        // periodic ticks count towards recovery, even during an event storm.
        if level != Normal || s.current >= percent(s.limit, 75) {
            self.healthy = 0;
            self.state = self.state.max(level);
        } else if tick && self.state != Normal {
            self.healthy += 1;
            if self.healthy == HEALTHY {
                self.state = Normal;
                self.healthy = 0;
            }
        }
        // Lost observations close admission, but only measured pressure
        // may defer a new copy on an already funded channel.
        self.measured_critical =
            level == Critical || (self.measured_critical && self.state == Critical);
        (self.state, warning.saturating_sub(s.current))
    }
}

// One coherent wait-free read per admission. Milliseconds since startup fit
// for 34 years. Spare KiB round down and saturate at 16 GiB.
const MASK: u64 = (1 << 24) - 1;
#[derive(Default)]
struct Snapshot(AtomicU64);

impl Snapshot {
    fn publish(&self, at: Duration, headroom: u64) {
        let stamp = at.as_millis() as u64;
        self.0.store(
            (stamp << 24) | (headroom / KIB).min(MASK),
            Ordering::Release,
        );
    }

    fn accepts(&self, now: Duration, projected: u64) -> bool {
        let value = self.0.load(Ordering::Acquire);
        let stamp = Duration::from_millis(value >> 24);
        now.saturating_sub(stamp) <= FRESH && projected < (value & MASK) * KIB
    }
}

// A projection covers allocation in progress as well as jobs which have
// finished since the last usage sample. Never spend one observation twice.
// The byte ledger independently covers every actual allocation and reader.
#[derive(Default)]
struct Book {
    outstanding: u64,
    observed: u64,
    counters: [Option<[u64; 3]>; 2],
}

struct Monitor {
    roots: [PathBuf; 2],
    book: Mutex<Book>,
    completed: AtomicU64,
    critical: [Snapshot; 2],
    started: Instant,
    views: [Snapshot; 2],
}

impl Monitor {
    fn new(started: Instant, root: &Path) -> Self {
        Self {
            started,
            roots: [root.join("native"), root.join("shell")],
            book: Mutex::default(),
            completed: AtomicU64::default(),
            critical: Default::default(),
            views: Default::default(),
        }
    }

    // Only setup takes this lock. No file access, diagnostics, helper
    // creation or outstanding job holds it. Frame turns use snapshots.
    fn hold(&self, role: Role, bytes: u64) -> io::Result<Projection<'_>> {
        let mut book = self.book.lock().map_err(|_| suspended())?;
        let total = book.outstanding.checked_add(bytes).ok_or_else(suspended)?;
        if !self.views[role as usize].accepts(self.started.elapsed(), total) {
            return Err(suspended());
        }
        book.outstanding = total;
        Ok(Projection {
            monitor: self,
            bytes,
        })
    }

    fn baseline(&self, root: &Path) -> io::Result<Option<[u64; 3]>> {
        let Some(i) = self.roots.iter().position(|r| r == root) else {
            // A fixture with no matching monitored role must still satisfy
            // strict launch limits, including zero historical counters.
            return Ok(None);
        };
        let book = self.book.lock().map_err(|_| suspended())?;
        if !self.views[i].accepts(
            self.started.elapsed(),
            book.outstanding.saturating_add(NEW_LANE),
        ) {
            return Err(suspended());
        }
        book.counters[i].map(Some).ok_or_else(suspended)
    }
}

pub(crate) struct Projection<'a> {
    monitor: &'a Monitor,
    bytes: u64,
}

impl Drop for Projection<'_> {
    fn drop(&mut self) {
        self.monitor
            .completed
            .fetch_add(self.bytes, Ordering::Release);
    }
}

fn suspended() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "pixel admission suspended by memory pressure",
    )
}

pub(crate) fn project(role: Role, bytes: u64) -> io::Result<Option<Projection<'static>>> {
    match WATCH.get() {
        Some(Ok(m)) => m.hold(role, bytes).map(Some),
        None if cfg!(test) => Ok(None),
        _ => Err(suspended()),
    }
}

pub(super) fn baseline(root: &Path) -> io::Result<Option<[u64; 3]>> {
    match WATCH.get() {
        Some(Ok(m)) => m.baseline(root),
        None if cfg!(test) => Ok(None),
        _ => Err(suspended()),
    }
}

/// Already issued reads must continue to completion or their original
/// deadline. Only waiting, unrequested offers can be cancelled here.
pub(crate) fn stop_new_reads(role: Role) -> bool {
    match WATCH.get() {
        Some(Ok(m)) => m.critical[role as usize].accepts(m.started.elapsed(), 0),
        _ => false,
    }
}

// Exactly one login per Session process. The detached observer never owns
// a client, endpoint, credit, wake lease or display handle.
static WATCH: OnceLock<Result<Arc<Monitor>, String>> = OnceLock::new();

pub(super) fn initialize() -> io::Result<()> {
    if cfg!(test) && std::env::var_os("SOPHIA_INTAKE_CGROUP_ROOT").is_none() {
        return Ok(());
    }
    WATCH
        .get_or_init(|| linux::start().map_err(|e| e.to_string()))
        .as_ref()
        .map(|_| ())
        .map_err(|why| io::Error::other(why.clone()))
}

pub(crate) fn check(role: Role, projected: u64) -> io::Result<()> {
    match WATCH.get() {
        Some(Ok(m)) if m.views[role as usize].accepts(m.started.elapsed(), projected) => Ok(()),
        None if cfg!(test) => Ok(()),
        _ => Err(suspended()),
    }
}

#[path = "../../tests/support/pixel_pressure.rs"]
mod tests;
