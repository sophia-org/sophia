//! Stock guest only. The real helper sits alone in a group whose memory.high
//! is zero, so its next page-table or socket charge sleeps in the kernel.
//! The receiver, a held image, a hostile source alias and a sibling lane
//! must not depend on when, or whether, that helper wakes.
use super::*;
use rustix::{fs::ftruncate, io::Errno};
use sophia_runtime::private_transfer::Writer;
use std::sync::atomic::{AtomicU32, Ordering};

const H: i32 = 512;
const NEAR: Duration = Duration::from_millis(100);

const LEAVES: u32 = 32;
static NEXT: AtomicU32 = AtomicU32::new(0);
/// The live leaf. One helper is pressed at a time, each in an unused group.
fn leaf() -> String {
    format!("pressed{}", NEXT.load(Ordering::Relaxed) - 1)
}
fn events(leaf: &str, key: &str) -> u64 {
    group(leaf, "memory.events")
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
        .unwrap()
        .parse()
        .unwrap()
}
fn stall_us(leaf: &str) -> u64 {
    group(leaf, "memory.pressure")
        .lines()
        .find(|l| l.starts_with("some "))
        .and_then(|l| l.rsplit_once("total="))
        .unwrap()
        .1
        .parse()
        .unwrap()
}
/// None once the exact child has been waited for.
fn state(pid: u32) -> Option<char> {
    fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("State:\t"))?
        .chars()
        .next()
}
#[track_caller]
fn wait(limit: Duration, mut f: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < limit, "pressed wait expired");
        thread::sleep(TICK);
    }
    start.elapsed()
}

fn facts(lane: &Lane) -> String {
    let leaf = leaf();
    format!(
        "state={:?} tables={:?} current={} events={:?} psi={:?}",
        state(lane.pid),
        tables(lane.pid),
        group(&leaf, "memory.current").trim(),
        group(&leaf, "memory.events"),
        group(&leaf, "memory.pressure"),
    )
}

fn tables(pid: u32) -> Option<String> {
    let s = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    Some(
        s.lines()
            .find_map(|l| l.strip_prefix("VmPTE:"))?
            .trim()
            .into(),
    )
}

/// Open a lane, hold frame 1, then start a full copy of `next` with its
/// helper in a group that throttles any new charge. The first charge can fall
/// before the report or on sending it. In the second case the copy already
/// succeeded and nothing is stalled, so retire that lane and take another.
fn press(id: u64, next: &[u8], limit: Duration) -> (Lane, WindowImageRef, Instant, Writer) {
    for _ in 0..12 {
        let mut lane = Lane::open(id, H);
        // A receipt is refused once the first transfer has begun.
        let writer = lane.rx.before_writer_handoff(1).unwrap();
        let held = lane.baseline();
        lane.source.write_all_at(next, 0).unwrap();
        assert!(NEXT.fetch_add(1, Ordering::Relaxed) < LEAVES);
        let leaf = leaf();
        assert_eq!(group(&leaf, "memory.current").trim(), "0");
        fs::write(format!("/cg/lab/{leaf}/cgroup.procs"), lane.pid.to_string()).unwrap();
        assert_eq!(group(&leaf, "cgroup.procs").trim(), lane.pid.to_string());
        let before = tables(lane.pid);
        let end = lane.start(2, full(H), full(H), limit);
        let at = Instant::now();
        while events(&leaf, "high") == 0 || state(lane.pid) != Some('D') {
            assert!(at.elapsed() < LIMIT, "never throttled: {}", facts(&lane));
            thread::sleep(TICK);
        }
        thread::sleep(Duration::from_millis(20));
        assert_eq!(state(lane.pid), Some('D'), "helper was not throttled");
        match lane.rx.turn(lane.g.scope, Instant::now()).unwrap() {
            Step::Waiting => return (lane, held, end, writer),
            Step::Complete => println!(
                "pull press after_report=1 tables={:?}->{:?}",
                before.unwrap(),
                tables(lane.pid).unwrap()
            ),
            step => panic!("unexpected {step:?}"),
        }
        writer.retired();
        lane.finish(held, &picture(H, 1));
    }
    panic!("no helper was throttled during its copy");
}

// Every operation a holder of the source handle has. Resizing must fail.
// Linux allows a hole; the private destinations must not notice it.
pub(super) fn alias() {
    let file = File::options()
        .read(true)
        .write(true)
        .open("/proc/self/fd/0")
        .unwrap();
    let len = file.metadata().unwrap().len();
    let hole = FallocateFlags::PUNCH_HOLE | FallocateFlags::KEEP_SIZE;
    let black = [0, 0, 0, 255u8].repeat(len as usize / 4);
    loop {
        for size in [0, len - 4096, len + 4096] {
            assert_eq!(ftruncate(&file, size), Err(Errno::PERM));
        }
        assert_eq!(
            fallocate(&file, FallocateFlags::empty(), len, 4096),
            Err(Errno::PERM)
        );
        fallocate(&file, hole, 0, len).unwrap();
        file.write_all_at(&black, 0).unwrap();
        std::io::stdout().write_all(b"x\n").unwrap();
        thread::sleep(TICK);
    }
}

struct Alias(std::process::Child);
impl Alias {
    fn start(source: &File) -> Self {
        let mut child = Command::new("/owner")
            .arg("alias")
            .stdin(source.try_clone().unwrap())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self::beat(&mut child);
        Self(child)
    }
    fn beat(child: &mut std::process::Child) {
        let pipe = child.stdout.as_mut().unwrap();
        let mut fds = [PollFd::new(&*pipe, PollFlags::IN)];
        let limit = Timespec::try_from(LIMIT).unwrap();
        assert_eq!(poll(&mut fds, Some(&limit)).unwrap(), 1);
        let mut buf = [0; 2];
        pipe.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"x\n");
    }
    fn alive(&mut self) {
        assert!(self.0.try_wait().unwrap().is_none());
        Self::beat(&mut self.0);
    }
    fn stop(mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

fn pressure_expires() {
    let mut near = Lane::open(22, 24);
    let old = picture(H, 1);
    let (mut lane, held, end, writer) = press(21, &old, Duration::from_millis(900));
    let image = lane.g.queue_bytes;
    let mut alias = Alias::start(&lane.source);

    // The neighbour meets its own short deadlines on every frame, and no
    // owner turn on the stalled lane waits for the helper or the alias.
    let (mut worst, mut turn) = (Duration::ZERO, Duration::ZERO);
    let begun = Instant::now();
    let mut last = None;
    for i in 0..24 {
        thread::sleep(
            (begun + Duration::from_nanos(i * 1_000_000_000 / 60))
                .saturating_duration_since(Instant::now()),
        );
        near.source.write_all_at(&picture(24, i as u8), 0).unwrap();
        let at = Instant::now();
        let limit = near.start(i + 1, full(24), full(24), NEAR);
        let shown = near.publish(limit, i + 1);
        worst = worst.max(at.elapsed());
        assert_eq!(shown.bytes(), picture(24, i as u8));
        last = Some(shown);
        let at = Instant::now();
        let step = lane.rx.turn(lane.g.scope, at);
        assert_eq!(
            step,
            Ok(Step::Waiting),
            "stalled lane, frame {i}: {}",
            facts(&lane)
        );
        turn = turn.max(at.elapsed());
    }
    assert!(worst < NEAR && turn < Duration::from_millis(50));
    assert_eq!(lane.rx.publish(lane.g.scope), Err(Failure::Incomplete));
    assert_eq!(
        state(lane.pid),
        Some('D'),
        "helper woke before the deadline"
    );
    assert!(Instant::now() < end);
    check(&lane.budget, 3 * image);

    // The deadline is exact in the owner's clock, on both sides.
    let tick = Duration::from_nanos(1);
    assert_eq!(lane.rx.turn(lane.g.scope, end - tick), Ok(Step::Waiting));
    assert_eq!(lane.rx.turn(lane.g.scope, end), Err(Failure::Deadline));
    assert_eq!(lane.rx.publish(lane.g.scope), Err(Failure::Closed));
    let scope = lane.g.scope;
    drop(lane.rx);
    // No byte returns while the writer to both destinations still exists.
    // Longer than one sleep, so a missing kill fails the bound below.
    let reap = wait(Duration::from_secs(10), || {
        let used = lane.budget.used();
        let gone = state(lane.pid).is_none();
        assert!(used == 3 * image || gone, "refund before reap");
        lane.exit.reaped()
    });
    assert!(
        reap < Duration::from_millis(500),
        "kill waited out the throttle"
    );
    wait(LIMIT, || {
        lane.budget.check_disposals();
        lane.budget.used() == 2 * image
    });
    alias.alive();
    assert_eq!(held.bytes(), old);
    assert_eq!(
        lane.source.metadata().unwrap().len(),
        lane.g.capacity as u64
    );

    // Recovery on a separate account is immediate. The old account still
    // refuses while the held image and the surviving alias are charged.
    let mut fresh = Lane::open(23, H);
    fresh.source.write_all_at(&picture(H, 7), 0).unwrap();
    let at = Instant::now();
    let limit = fresh.start(1, full(H), full(H), Duration::from_millis(250));
    let shown = fresh.publish(limit, 1);
    let recovered = at.elapsed();
    assert_eq!(shown.bytes(), picture(H, 7));
    fresh.finish(shown, &picture(H, 7));
    let next = Grant {
        scope: Scope {
            channel: 24,
            ..scope
        },
        ..lane.g
    };
    let refused =
        |b: &ImageBudget| matches!(Receiver::<Pull>::pull(next, b, || {}), Err(Failure::Budget));
    assert!(refused(&lane.budget));
    drop(held);
    wait(LIMIT, || {
        lane.budget.check_disposals();
        lane.budget.used() == image
    });
    assert!(refused(&lane.budget), "live alias lost its charge");
    drop(lane.source);
    alias.alive();
    alias.stop();
    check(&lane.budget, image);
    writer.retired();
    check(&lane.budget, 0);
    // The same account admits a whole new lane after the last receipt.
    let mut again = Lane::open_on(next, lane.budget);
    let shown = again.baseline();
    again.finish(shown, &old);
    near.finish(last.unwrap(), &picture(24, 23));
    println!(
        "pull pressed expired=1 sibling=24 worst_us={} turn_us={} reap_us={} recovery_us={} alias=1 final=0",
        worst.as_micros(),
        turn.as_micros(),
        reap.as_micros(),
        recovered.as_micros()
    );
}

fn pressure_resumes() {
    let next = picture(H, 2);
    let (mut lane, held, end, writer) = press(25, &next, Duration::from_secs(10));
    writer.retired();
    let at = Instant::now();
    let shown = lane.publish(end, 2);
    let waited = at.elapsed();
    assert!(waited > Duration::from_millis(500) && Instant::now() < end);
    assert_eq!(shown.bytes(), next);
    assert_eq!(held.bytes(), picture(H, 1));
    // PSI totals settle on a two second period. Each leaf starts at zero.
    wait(Duration::from_secs(5), || stall_us(&leaf()) > 500_000);
    drop(held);
    lane.finish(shown, &next);
    println!("pull pressed resumed=1 waited_us={}", waited.as_micros());
}

// The helper alone decides whether it met the deadline. An owner that
// arrives late, or passes an early clock, cannot publish a late copy.
fn late_report() {
    let (mut lane, held, end, writer) = press(26, &picture(H, 1), Duration::from_millis(300));
    writer.retired();
    wait(Duration::from_secs(10), || state(lane.pid) == Some('Z'));
    assert!(Instant::now() > end);
    let early = end - Duration::from_millis(1);
    assert_eq!(lane.rx.turn(lane.g.scope, early), Err(Failure::Deadline));
    assert_eq!(lane.rx.publish(lane.g.scope), Err(Failure::Closed));
    lane.finish(held, &picture(H, 1));
    println!("pull pressed late=1 published=0");
}

// Stands in for an out-of-memory kill. Its death must wake the owner before
// the deadline and end the lane, with no byte refunded before the reap.
fn killed() {
    let (mut lane, held, end, writer) = press(27, &picture(H, 1), Duration::from_millis(500));
    writer.retired();
    death_wakes(&lane, end);
    let now = Instant::now();
    assert!(now < end);
    assert_eq!(lane.rx.turn(lane.g.scope, now), Err(Failure::Link));
    assert_eq!(lane.rx.publish(lane.g.scope), Err(Failure::Closed));
    lane.finish(held, &picture(H, 1));

    // An idle helper has no deadline running, so only the wake reports it.
    let mut lane = Lane::open(28, H);
    let held = lane.baseline();
    death_wakes(&lane, Instant::now() + LIMIT);
    let now = Instant::now();
    let next = offer(H, 2, full(H), now + LIMIT);
    lane.rx.begin(lane.g.scope, next, now).unwrap();
    assert_eq!(lane.rx.dispatch_pull(lane.g.scope), Err(Failure::Link));
    assert_eq!(lane.rx.publish(lane.g.scope), Err(Failure::Closed));
    lane.finish(held, &picture(H, 1));
    println!("pull pressed killed=1 idle=1 seen=link");
}

fn death_wakes(lane: &Lane, end: Instant) {
    let ready = |left: Duration| {
        let mut fds = [PollFd::from_borrowed_fd(lane.rx.pull_fd(), PollFlags::IN)];
        poll(&mut fds, Some(&Timespec::try_from(left).unwrap())).unwrap()
    };
    assert_eq!(ready(Duration::ZERO), 0);
    kill_process(Pid::from_raw(lane.pid as i32).unwrap(), Signal::KILL).unwrap();
    let left = end.saturating_duration_since(Instant::now());
    assert_eq!(ready(left), 1, "helper death did not wake the owner");
    wait(LIMIT, || state(lane.pid) == Some('Z'));
    check(&lane.budget, 3 * lane.g.queue_bytes);
}

pub(super) fn run() {
    pressure_expires();
    pressure_resumes();
    late_report();
    killed();
    for name in (0..LEAVES).map(|i| format!("pressed{i}")) {
        let name = name.as_str();
        for line in group(name, "memory.events").lines() {
            assert!(line.starts_with("high ") || line.ends_with(" 0"), "{line}");
        }
        assert_eq!(group(name, "pids.events").trim(), "max 0");
        wait(LIMIT, || group(name, "pids.current").trim() == "0");
    }
}

/// With placement the child joins the shared helper leaf before exec. Record
/// what a caller of pull() and a warm neighbour in that leaf experience.
pub(super) fn placed() {
    let at = Instant::now();
    let mut warm = Lane::open(31, 24);
    let open = at.elapsed();
    // Fault both destinations and settle the reply path before any pressure.
    for i in 1..=4 {
        drop(warm.frame(i, &picture(24, i as u8), full(24), full(24)));
    }
    fs::write("/cg/lab/owner/intake/memory.high", "0").unwrap();
    let at = Instant::now();
    let mut lane = Lane::open(32, H);
    let blocked = at.elapsed();
    let at = Instant::now();
    lane.source.write_all_at(&picture(H, 1), 0).unwrap();
    let end = lane.start(1, full(H), full(H), Duration::from_secs(20));
    let mut missed = 0;
    let mut last = None;
    for i in 5..29 {
        warm.source.write_all_at(&picture(24, i as u8), 0).unwrap();
        let begun = Instant::now();
        let limit = warm.start(i, full(24), full(24), Duration::from_secs(5));
        last = Some(warm.publish(limit, i));
        missed += u32::from(begun.elapsed() >= NEAR);
    }
    let held = lane.publish(end, 1);
    let frame = at.elapsed();
    lane.finish(held, &picture(H, 1));
    warm.finish(last.unwrap(), &picture(24, 28));
    println!(
        "pull placed open_us={} pressed_open_us={} pressed_frame_us={} warm=24 warm_missed={missed} final=0",
        open.as_micros(),
        blocked.as_micros(),
        frame.as_micros()
    );
}
