//! One trusted launcher per preconfigured cgroup v2 delegation. The launcher
//! owns migration exclusively. Never expose the delegation to the payload.
//! The caller owns the exec gate, process identity, termination and wait.
use std::{
    fs::{self, File},
    io::{self, Write},
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::{Path, PathBuf},
    sync::Mutex,
};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Exact memory.max in bytes. Swap must be disabled.
    pub memory: u64,
    pub tasks: u32,
}

#[derive(Debug)]
struct Group {
    dir: File,
    limits: Limits,
}

fn require(ok: bool, why: &'static str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(why))
    }
}

fn no_events(text: &str, required: &[&str]) -> io::Result<()> {
    for line in text.lines() {
        require(line.ends_with(" 0"), "cgroup limit event")?;
    }
    for key in required {
        require(
            text.lines()
                .any(|line| line.strip_suffix(" 0") == Some(key)),
            "missing event counter",
        )?;
    }
    Ok(())
}

fn recovered_events(text: &str, baseline: [u64; 3]) -> io::Result<()> {
    let mut seen = [false; 4];
    for line in text.lines() {
        let (key, raw) = line
            .split_once(' ')
            .ok_or_else(|| io::Error::other("event counter"))?;
        let index = match key {
            "max" => 0,
            "oom" => 1,
            "oom_kill" => 2,
            "high" => 3,
            _ => {
                require(!key.is_empty() && raw == "0", "unexpected memory event")?;
                continue;
            }
        };
        require(!seen[index], "duplicate event counter")?;
        seen[index] = true;
        require(raw.bytes().all(|b| b.is_ascii_digit()), "event counter")?;
        let value = raw
            .parse::<u64>()
            .map_err(|_| io::Error::other("event counter"))?;
        if let Some(expected) = baseline.get(index) {
            require(value == *expected, "parent memory events changed")?;
        }
    }
    require(seen.into_iter().all(|v| v), "missing event counter")
}

impl Group {
    fn open(path: &Path, limits: Limits) -> io::Result<Self> {
        let dir = File::open(path)?;
        let mut info = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: dir stays open and fstatfs initializes the output on success.
        if unsafe { libc::fstatfs(dir.as_raw_fd(), info.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call succeeded.
        let info = unsafe { info.assume_init() };
        require(
            info.f_type == libc::CGROUP2_SUPER_MAGIC,
            "expected cgroup v2",
        )?;
        Ok(Self { dir, limits })
    }

    // Keep every lookup relative to the originally opened directory.
    fn path(&self, name: &str) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.dir.as_raw_fd())).join(name)
    }

    fn read(&self, name: &str) -> io::Result<String> {
        fs::read_to_string(self.path(name))
    }

    fn count(&self, name: &'static str) -> io::Result<u64> {
        self.read(name)?
            .trim()
            .parse()
            .map_err(|_| io::Error::other(name))
    }

    fn check_events(
        &self,
        file: &str,
        required: &[&str],
        recovered: Option<[u64; 3]>,
    ) -> io::Result<()> {
        let sample = self.read(file)?;
        let result = match recovered {
            Some(baseline) => recovered_events(&sample, baseline),
            None => no_events(&sample, required),
        };
        // The login removes these groups after reap. Keep the actual failing
        // sample, including the OOM counters alongside a memory.max hit.
        result.map_err(|err| {
            let path = fs::read_link(format!("/proc/self/fd/{}", self.dir.as_raw_fd())).ok();
            let group = path
                .as_deref()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .unwrap_or("unknown");
            let counters = sample.trim().replace('\n', ", ");
            io::Error::other(format!(
                "{err} group={group} file={file} counters=[{counters}]"
            ))
        })
    }

    fn check(&self, recovered: Option<[u64; 3]>) -> io::Result<()> {
        let Limits { memory, tasks } = self.limits;
        require(
            self.read("cgroup.type")?.trim() == "domain",
            "expected domain",
        )?;
        require(
            memory > 0 && self.count("memory.max")? == memory,
            "memory.max",
        )?;
        require(
            tasks > 0 && self.count("pids.max")? == u64::from(tasks),
            "pids.max",
        )?;
        require(
            self.count("memory.swap.max")? == 0 && self.count("memory.swap.current")? == 0,
            "swap",
        )?;
        require(
            self.count("pids.current")? <= u64::from(tasks)
                && self.count("pids.peak")? <= u64::from(tasks),
            "task limit",
        )?;
        require(
            self.count("memory.current")? <= memory && self.count("memory.peak")? <= memory,
            "memory limit",
        )?;
        // Hierarchical events include siblings. Check each limit at its owner.
        self.check_events(
            "memory.events.local",
            &["max", "oom", "oom_kill"],
            recovered,
        )?;
        self.check_events("memory.swap.events", &["max", "fail"], None)?;
        self.check_events("pids.events.local", &["max"], None)
    }
}

#[derive(Debug, PartialEq)]
enum Phase {
    Reserved,
    Attempted,
    Placed,
    Retired,
}

#[derive(Debug)]
#[must_use = "keep through child reap and explicit retirement"]
pub struct LaunchLimit {
    parent: Group,
    parent_events: Option<[u64; 3]>,
    leaf: Group,
    phase: Phase,
}

// Burn even unused reservations on cancellation or drop. Bound the inventory
// for this finite trial. A new launcher requires a newly provisioned tree.
static USED: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

impl LaunchLimit {
    pub fn reserve(
        parent: &Path,
        leaf: &str,
        parent_limits: Limits,
        leaf_limits: Limits,
    ) -> io::Result<Self> {
        Self::reserve_inner(parent, leaf, parent_limits, leaf_limits, None)
    }

    /// Session must first verify relief and supply the same parent sample's
    /// local [max, oom, oom_kill]. Only parent high is soft telemetry.
    pub fn reserve_recovered(
        parent: &Path,
        leaf: &str,
        parent_limits: Limits,
        leaf_limits: Limits,
        parent_events: [u64; 3],
    ) -> io::Result<Self> {
        Self::reserve_inner(
            parent,
            leaf,
            parent_limits,
            leaf_limits,
            Some(parent_events),
        )
    }

    fn reserve_inner(
        parent: &Path,
        leaf: &str,
        parent_limits: Limits,
        leaf_limits: Limits,
        parent_events: Option<[u64; 3]>,
    ) -> io::Result<Self> {
        require(
            parent.is_absolute() && parent.canonicalize()? == parent,
            "expected trusted parent",
        )?;
        require(
            Path::new(leaf).file_name().is_some_and(|n| n == leaf),
            "expected one leaf name",
        )?;
        require(
            leaf_limits.memory <= parent_limits.memory && leaf_limits.tasks <= parent_limits.tasks,
            "leaf exceeds parent",
        )?;
        let parent = Group::open(parent, parent_limits)?;
        let path = parent.path(leaf);
        require(
            fs::symlink_metadata(&path)?.is_dir(),
            "expected direct leaf",
        )?;
        let leaf = Group::open(&path, leaf_limits)?;
        Self {
            parent,
            parent_events,
            leaf,
            phase: Phase::Reserved,
        }
        .claim()
    }

    fn claim(self) -> io::Result<Self> {
        self.fresh()?;
        let meta = self.leaf.dir.metadata()?;
        require(
            meta.dev() == self.parent.dir.metadata()?.dev(),
            "foreign leaf",
        )?;
        let id = (meta.dev(), meta.ino());
        let mut used = USED
            .lock()
            .map_err(|_| io::Error::other("reservation lock"))?;
        require(
            used.len() < 1024 && !used.contains(&id),
            "spent cgroup inventory",
        )?;
        used.push(id);
        Ok(self)
    }

    fn check(&self) -> io::Result<()> {
        self.parent.check(self.parent_events)?;
        self.leaf.check(None)?;
        let stat = self.leaf.read("cgroup.stat")?;
        for field in ["nr_descendants 0", "nr_dying_descendants 0"] {
            require(
                stat.lines().any(|line| line == field),
                "expected childless leaf",
            )?;
        }
        Ok(())
    }

    fn empty(&self) -> io::Result<()> {
        if self.leaf.count("pids.current")? != 0
            || !self.leaf.read("cgroup.procs")?.is_empty()
            || !self
                .leaf
                .read("cgroup.events")?
                .lines()
                .any(|line| line == "populated 0")
        {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        Ok(())
    }

    fn fresh(&self) -> io::Result<()> {
        self.check()?;
        self.empty()?;
        require(
            self.leaf.count("pids.peak")? == 0
                && self.leaf.count("memory.peak")? == 0
                && self.leaf.count("memory.current")? == 0,
            "previously occupied leaf",
        )
    }

    /// Pass only the still-gated, unreaped direct child. A failed write or
    /// post-check burns this attempt. Cancel the gate and reap on any error.
    pub fn place(&mut self, wrapper: u32) -> io::Result<()> {
        require(self.phase == Phase::Reserved, "placement already attempted")?;
        self.phase = Phase::Attempted;
        self.fresh()?;
        require((2..=i32::MAX as u32).contains(&wrapper), "invalid wrapper")?;
        let status = fs::read_to_string(format!("/proc/{wrapper}/status"))?;
        let parent = format!("PPid:\t{}", std::process::id());
        require(
            status.lines().any(|line| line == parent)
                && status.lines().any(|line| line == "Threads:\t1"),
            "expected gated child",
        )?;
        let mut procs = File::options()
            .write(true)
            .open(self.leaf.path("cgroup.procs"))?;
        let pid = wrapper.to_string();
        require(procs.write(pid.as_bytes())? == pid.len(), "short migration")?;
        self.confirm_wrapper(&pid)
    }

    fn confirm_wrapper(&mut self, pid: &str) -> io::Result<()> {
        self.check()?;
        require(
            self.leaf.count("pids.current")? == 1 && self.leaf.read("cgroup.procs")?.trim() == pid,
            "wrapper placement",
        )?;
        self.phase = Phase::Placed;
        Ok(())
    }

    /// Supply the independently authenticated inner PID in the launcher's namespace.
    pub fn check_member(&self, inner: u32) -> io::Result<()> {
        require(
            self.phase == Phase::Placed && (2..=i32::MAX as u32).contains(&inner),
            "expected placed launch",
        )?;
        self.check()?;
        let pid = inner.to_string();
        require(
            self.leaf
                .read("cgroup.procs")?
                .lines()
                .any(|line| line == pid),
            "inner outside reservation",
        )
    }

    /// After supervisor reap (or no spawn). Empty does not prove reap or
    /// release of memory charges. Leave the group intact for independent audit.
    pub fn retire(&mut self) -> io::Result<()> {
        require(self.phase != Phase::Retired, "already retired")?;
        self.phase = Phase::Attempted;
        self.empty()?;
        self.check()?;
        self.phase = Phase::Retired;
        Ok(())
    }
}

#[cfg(all(target_os = "linux", test))]
#[path = "../tests/support/launch_limit.rs"]
mod tests;
