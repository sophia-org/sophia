//! Independent of the payload path. Run only inside the disposable guest.
use std::fs;

fn read(group: &str, field: &str) -> String {
    fs::read_to_string(format!("{group}/{field}"))
        .unwrap()
        .trim()
        .to_owned()
}

fn limits(group: &str, tasks: u32, memory: u64) {
    assert_eq!(read(group, "pids.max"), tasks.to_string());
    assert_eq!(read(group, "memory.max"), memory.to_string());
    assert_eq!(read(group, "memory.swap.max"), "0");
}
fn memory_peak(group: &str, limit: u64) -> u64 {
    let peak = read(group, "memory.peak").parse().unwrap();
    assert!((1..=limit).contains(&peak));
    assert_eq!(read(group, "memory.swap.current"), "0");
    for file in ["pids.events", "memory.events"] {
        assert!(read(group, file).lines().all(|s| s.ends_with(" 0")));
    }
    peak
}

pub fn parent_limits() {
    limits("/cg/lab", 64, 512 << 20);
    limits("/cg/lab/owner", 24, 256 << 20);
}

pub fn totals() {
    parent_limits();
    let owner = memory_peak("/cg/lab/owner", 256 << 20);
    let parent = memory_peak("/cg/lab", 512 << 20);
    println!("slot peaks owner={owner} parent={parent} events=0");
}
pub fn member(group: &str, pid: u32) {
    assert!(
        read(group, "cgroup.procs")
            .lines()
            .any(|s| s == pid.to_string())
    );
}

pub fn place(group: &str, monitor: u32) {
    limits(group, 6, 32 << 20);
    assert_eq!(read(group, "pids.current"), "0");
    fs::write(format!("{group}/cgroup.procs"), monitor.to_string()).unwrap();
    member(group, monitor);
    assert_eq!(read(group, "pids.current"), "1");
}
pub fn reaped(group: &str) -> (u32, u64) {
    limits(group, 6, 32 << 20);
    assert_eq!(read(group, "pids.current"), "0");
    assert!(
        read(group, "cgroup.events")
            .lines()
            .any(|s| s == "populated 0")
    );
    let peak: u32 = read(group, "pids.peak").parse().unwrap();
    assert!((2..=6).contains(&peak));
    let memory = memory_peak(group, 32 << 20);
    (peak, memory)
}
