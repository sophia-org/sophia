//! The image worker's own accounting, read from outside its thread.
use std::collections::BTreeSet;
use std::fs;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Counters since the thread started, or a difference of two readings.
#[derive(Clone, Copy, Debug)]
pub struct WorkerUse {
    pub cpu_ns: u64,
    pub minor_faults: u64,
    /// Voluntary context switches: one for each time it blocked.
    pub switches: u64,
}

impl WorkerUse {
    pub fn since(self, before: Self) -> Self {
        Self {
            cpu_ns: self.cpu_ns - before.cpu_ns,
            minor_faults: self.minor_faults - before.minor_faults,
            switches: self.switches - before.switches,
        }
    }
}

pub struct Worker {
    task: String,
}

impl Worker {
    /// Runs `create` and finds the one named thread it started. Tests in
    /// one process share the thread name, so creation is serialised.
    pub fn of<T>(name: &str, create: impl FnOnce() -> T) -> (T, Self) {
        static CREATING: Mutex<()> = Mutex::new(());
        let _creating = CREATING.lock().unwrap_or_else(|held| held.into_inner());
        let before = workers(name);
        let owner = create();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            // The thread names itself, shortly after it starts.
            if let Some(task) = workers(name).difference(&before).next() {
                return (owner, Self { task: task.clone() });
            }
            assert!(Instant::now() < deadline, "no {name} thread");
            std::thread::yield_now();
        }
    }

    /// Waits until the thread is blocked: the kernel brings the CPU time in
    /// `schedstat` up to date only when a thread stops running.
    pub fn usage(&self) -> WorkerUse {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let stat = self.read("stat");
            let mut fields = stat.rsplit_once(") ").unwrap().1.split(' ');
            if fields.next() == Some("S") {
                let status = self.read("status");
                let switches = status
                    .lines()
                    .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))
                    .unwrap();
                let schedstat = self.read("schedstat");
                return WorkerUse {
                    cpu_ns: schedstat.split(' ').next().unwrap().parse().unwrap(),
                    minor_faults: fields.nth(6).unwrap().parse().unwrap(),
                    switches: switches.trim().parse().unwrap(),
                };
            }
            assert!(Instant::now() < deadline, "the worker never blocked");
            std::thread::yield_now();
        }
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(format!("{}/{file}", self.task)).unwrap()
    }
}

fn workers(wanted: &str) -> BTreeSet<String> {
    fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|entry| {
            let task = entry.unwrap().path().to_str().unwrap().to_owned();
            // A thread may end while the directory is read.
            let name = fs::read_to_string(format!("{task}/comm")).ok()?;
            (name.trim_end() == wanted).then_some(task)
        })
        .collect()
}
