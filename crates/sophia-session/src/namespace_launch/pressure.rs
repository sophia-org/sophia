//! Admission only. A bad or expired sample must never pause a funded lane,
//! renew a validation deadline, or release a source or an image.
use std::{
    io,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

mod linux;

const PERIOD: Duration = Duration::from_millis(250);
const FRESH: Duration = Duration::from_secs(2);
const HEALTHY: u8 = 4;
const KIB: u64 = 1024;
// The maximum new lane needs one source and two destinations. Include a
// page allowance per extent. Budget admission still computes exact charges.
pub(crate) const NEW_LANE: u64 = 3 * ((4 << 20) + 65536);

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
}

impl Gauge {
    fn new() -> Self {
        Self {
            state: Normal,
            previous: None,
            healthy: 0,
        }
    }

    fn observe(&mut self, sample: Option<Sample>, tick: bool) -> (State, u64) {
        let Some(s) = sample else {
            self.healthy = 0;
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

struct Monitor {
    started: Instant,
    views: [Snapshot; 2],
}

// Exactly one login per Session process. The detached observer never owns
// a client, endpoint, credit, wake lease or display handle.
static WATCH: OnceLock<Result<Arc<Monitor>, String>> = OnceLock::new();

pub(super) fn initialize() -> io::Result<()> {
    #[cfg(test)]
    if std::env::var_os("SOPHIA_INTAKE_CGROUP_ROOT").is_none() {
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
        #[cfg(test)]
        None => Ok(()),
        _ => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "pixel admission suspended by memory pressure",
        )),
    }
}

#[path = "../../tests/support/pixel_pressure.rs"]
mod tests;
