//! Linux cgroup v2 adapter. All recurring filesystem and poll work stays
//! on one observer thread, outside the launch, input and display loops.
use super::*;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    fs::File,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    thread,
};

struct Group {
    name: &'static str,
    path: PathBuf,
    role: Option<Role>,
    gauge: Gauge,
    files: Option<Files>,
}

struct Files {
    usage: File,
    max: File,
    high: File,
    events: File,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn read<'a>(file: &File, buf: &'a mut [u8; 1024]) -> io::Result<&'a str> {
    let n = file.read_at(buf, 0)?;
    if n == buf.len() || n == 0 {
        return Err(invalid());
    }
    std::str::from_utf8(&buf[..n])
        .map(str::trim)
        .map_err(|_| invalid())
}

fn number(s: &str) -> io::Result<u64> {
    s.parse().map_err(|_| invalid())
}

fn counters(s: &str) -> io::Result<[u64; 4]> {
    let mut values = [None; 4];
    for line in s.lines() {
        let (name, value) = line.split_once(' ').ok_or_else(invalid)?;
        if let Some(i) = ["high", "max", "oom", "oom_kill"]
            .iter()
            .position(|&key| key == name)
            && values[i].replace(number(value)?).is_some()
        {
            return Err(invalid());
        }
    }
    match values {
        [Some(a), Some(b), Some(c), Some(d)] => Ok([a, b, c, d]),
        _ => Err(invalid()),
    }
}

impl Files {
    fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            usage: File::open(path.join("memory.current"))?,
            max: File::open(path.join("memory.max"))?,
            high: File::open(path.join("memory.high"))?,
            events: File::open(path.join("memory.events.local"))?,
        })
    }

    fn sample(&self, login: bool) -> io::Result<Sample> {
        let mut buf = [0; 1024];
        let current = number(read(&self.usage, &mut buf)?)?;
        let max = match read(&self.max, &mut buf)? {
            "max" if login => None,
            s => Some(number(s)?),
        };
        let (current, limit) = match (max, read(&self.high, &mut buf)?) {
            // With neither ceiling, login usage includes ordinary apps but
            // cannot spend a child's headroom. Keep observing local events.
            (None, "max") => (0, u64::MAX),
            (Some(max), "max") => (current, max),
            (max, s) => (current, number(s)?.min(max.unwrap_or(u64::MAX))),
        };
        let [high, hits, oom, killed] = counters(read(&self.events, &mut buf)?)?;
        Ok(Sample {
            current,
            limit,
            high,
            hard: [hits, oom, killed],
        })
    }
}

impl Group {
    fn new(name: &'static str, path: PathBuf, role: Option<Role>) -> Self {
        Self {
            name,
            path,
            role,
            gauge: Gauge::new(),
            files: None,
        }
    }

    fn sample(&mut self) -> io::Result<Sample> {
        if self.files.is_none() {
            self.files = Some(Files::open(&self.path)?);
        }
        let sample = self
            .files
            .as_ref()
            .ok_or_else(invalid)?
            .sample(self.name == "login");
        if sample.is_err() {
            self.files = None;
        }
        sample
    }
}

struct Observer {
    monitor: Arc<Monitor>,
    groups: Vec<Group>,
    previous: [Option<(State, bool)>; 2],
    last_sample: Duration,
}

impl Observer {
    fn refresh(&mut self, tick: bool) {
        let at = self.monitor.started.elapsed();
        let stale = at.saturating_sub(self.last_sample) > FRESH;
        self.last_sample = at;
        let mut roles = [(Normal, u64::MAX); 2];
        let completed = self.monitor.completed.load(Ordering::Acquire);
        let mut counters = [None; 2];
        let mut pause = [false; 2];
        let mut group = ["none"; 2];
        for g in &mut self.groups {
            if stale {
                g.gauge.observe(None, false);
            }
            let sample = g.sample().ok();
            if let Some(role) = g.role {
                counters[role as usize] = sample.map(|s| s.hard);
            }
            let (level, space) = g.gauge.observe(sample, tick);
            for role in [Native, Shell] {
                if g.role.is_none_or(|r| r == role) {
                    let i = role as usize;
                    let (state, headroom) = &mut roles[i];
                    // Report an active copy restriction ahead of a group
                    // still waiting for admission to recover.
                    if level > *state || (g.gauge.measured_critical && !pause[i]) {
                        group[i] = g.name;
                    }
                    pause[i] |= g.gauge.measured_critical;
                    *state = (*state).max(level);
                    *headroom = (*headroom).min(space);
                }
            }
        }
        // No filesystem work or diagnostic output under the admission lock.
        {
            let Ok(mut book) = self.monitor.book.lock() else {
                return;
            };
            book.outstanding -= completed.wrapping_sub(book.observed);
            book.observed = completed;
            book.counters = counters;
            for (i, (state, space)) in roles.into_iter().enumerate() {
                self.monitor.critical[i].publish(at, if pause[i] { KIB } else { 0 });
                self.monitor.views[i].publish(at, if state == Normal { space } else { 0 });
            }
        }
        for role in [Native, Shell] {
            let i = role as usize;
            let (state, space) = roles[i];

            let decision = (state, pause[i]);
            if self.previous[i].replace(decision) != Some(decision) {
                crate::session_println!(
                    "sophia_pixel_pressure role={} state={} headroom_bytes={space} group={} funded_reads={}",
                    role.name(),
                    state.name(),
                    group[i],
                    if pause[i] { "paused" } else { "allowed" }
                );
            }
        }
    }

    fn run(mut self) {
        let mut next = Instant::now() + PERIOD;
        loop {
            let mut fds: Vec<_> = self
                .groups
                .iter()
                .filter_map(|g| g.files.as_ref())
                .map(|f| PollFd::new(&f.events, PollFlags::PRI))
                .collect();
            let timeout =
                Timespec::try_from(next.saturating_duration_since(Instant::now())).unwrap();
            let result = poll(&mut fds, Some(&timeout));
            if result.is_err() {
                for group in &mut self.groups {
                    group.files = None;
                }
            }
            // Bound rescans even on persistent errors or continuous pressure.
            thread::sleep(
                Duration::from_millis(10).min(next.saturating_duration_since(Instant::now())),
            );
            let tick = Instant::now() >= next;
            if tick {
                next = Instant::now() + PERIOD;
            }
            self.refresh(tick);
        }
    }
}

pub(super) fn start() -> io::Result<Arc<Monitor>> {
    let intake = PathBuf::from(std::env::var_os("SOPHIA_INTAKE_CGROUP_ROOT").ok_or_else(invalid)?);
    let owner = intake.parent().ok_or_else(invalid)?;
    let login = owner.parent().ok_or_else(invalid)?;
    if !intake.is_absolute() || login.join("owner/intake") != intake {
        return Err(invalid());
    }
    let mut groups = vec![
        Group::new("login", login.into(), None),
        Group::new("owner", owner.into(), None),
        Group::new("session", owner.join("session"), None),
        Group::new("intake", intake.clone(), None),
    ];
    // The single-role fixtures put their pN leaves directly under /cg/lab.
    if !(cfg!(test) && login == Path::new("/cg/lab")) {
        for role in [Native, Shell] {
            groups.push(Group::new(role.name(), login.join(role.name()), Some(role)));
        }
    }
    let monitor = Arc::new(Monitor::new(Instant::now(), login));
    let mut observer = Observer {
        monitor: monitor.clone(),
        groups,
        previous: [None; 2],
        last_sample: Duration::ZERO,
    };
    observer.refresh(false);
    thread::Builder::new()
        .name("pixel-pressure".into())
        .spawn(move || observer.run())?;
    Ok(monitor)
}

#[path = "../../../tests/support/pixel_pressure_linux.rs"]
mod tests;
