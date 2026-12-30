//! Disposable guest only. Keep a real writable source in a stopped
//! process above memory.high through helper exit and last-reader drop.
use super::*;
use std::os::unix::process::ExitStatusExt;

fn high() -> u64 {
    group("load", "memory.events")
        .lines()
        .find_map(|line| line.strip_prefix("high "))
        .unwrap()
        .parse()
        .unwrap()
}

// Trusted fixture. The parent moves us before permitting the first write.
// The source is stdin and the progress marker goes to stdout.
pub(super) fn producer() {
    let pid = std::process::id().to_string();
    until(|| group("load", "cgroup.procs").trim() == pid);
    let file = File::options()
        .read(true)
        .write(true)
        .open("/proc/self/fd/0")
        .unwrap();
    let n = file.metadata().unwrap().len();
    assert!(n == 184320 || n == 3932160);
    // Touch a fixed amount, then stay stopped. The kernel must report an
    // actual high event. No global or host pressure is requested.
    let load = vec![0x53_u8; 9 << 20];
    std::hint::black_box(&load);
    fallocate(
        &file,
        FallocateFlags::PUNCH_HOLE | FallocateFlags::KEEP_SIZE,
        n - 4096,
        4096,
    )
    .unwrap();
    file.write_all_at(&[0; 4096], n - 4096).unwrap();
    std::io::stdout().write_all(b"ready\n").unwrap();
    kill_process(rustix::process::getpid(), Signal::STOP).unwrap();
    std::hint::black_box(load);
    panic!("producer unexpectedly resumed");
}

pub(super) fn verify(id: u64, height: i32) {
    let mut lane = Lane::open(id, height);
    let writer = lane.rx.before_writer_handoff(1).unwrap();
    assert!(writer.before_copy().is_none());
    let held = lane.baseline();
    let expected = picture(height, 1);
    let before = high();
    let mut child = Command::new("/owner")
        .arg("pressure-producer")
        .stdin(lane.source.try_clone().unwrap())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    fs::write("/cg/lab/load/cgroup.procs", pid.to_string()).unwrap();
    let mut reports = child.stdout.take().unwrap();
    let mut ready = [0; 6];
    let mut fds = [PollFd::new(&reports, PollFlags::IN)];
    assert_eq!(
        poll(
            &mut fds,
            Some(&Timespec::try_from(Duration::from_secs(10)).unwrap())
        )
        .unwrap(),
        1
    );
    reports.read_exact(&mut ready).unwrap();
    assert_eq!(&ready, b"ready\n");
    let stopped = || {
        fs::read_to_string(format!("/proc/{pid}/status"))
            .unwrap()
            .lines()
            .any(|line| line.starts_with("State:\tT"))
    };
    until(stopped);
    let events = high().checked_sub(before).unwrap();
    assert!(events > 0);
    let used = group("load", "memory.current")
        .trim()
        .parse::<u64>()
        .unwrap();
    assert!(used > 8 << 20 && used <= 32 << 20);
    assert_eq!(group("load", "memory.swap.current").trim(), "0");

    let mut changed = expected.clone();
    changed[lane.g.capacity - 4096..].fill(0);
    let end = lane.start(2, full(height), full(height), Duration::from_secs(2));
    let next = lane.publish(end, 2);
    assert!(Instant::now() < end && stopped());
    assert_eq!(next.bytes(), changed);
    assert_eq!(held.bytes(), expected);
    drop(next);
    drop(lane.source);
    lane.rx.close();
    drop(lane.rx);
    let image = lane.g.queue_bytes;
    until(|| {
        lane.budget.check_disposals();
        lane.exit.reaped() && lane.budget.used() == 2 * image
    });
    assert_eq!(held.bytes(), expected);
    drop(held);
    until(|| {
        lane.budget.check_disposals();
        lane.budget.used() == image
    });
    assert!(stopped() && child.try_wait().unwrap().is_none());
    assert!(lane.budget.reserve(2 * image + 1).is_err());
    child.kill().unwrap();
    assert_eq!(child.wait().unwrap().signal(), Some(9));
    until(|| group("load", "pids.current").trim() == "0");
    for line in group("load", "memory.events").lines() {
        assert!(line.starts_with("high ") || line.ends_with(" 0"));
    }
    assert_eq!(group("load", "pids.events").trim(), "max 0");
    check(&lane.budget, image);
    writer.retired();
    check(&lane.budget, 0);
    println!(
        "pull pressure h={height} high={events} bytes={used} stopped=1 images=2 held={image} final=0"
    );
}
