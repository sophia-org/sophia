//! Receiver settlement only. No shell, scheduling guarantee or display claim.
use super::*;
use rustix::time::{ClockId, clock_gettime};
#[path = "../../../../../crates/sophia-runtime/tests/support/ring_workload/pixels.rs"]
mod pixels;

const WARM: u64 = 120;
const N: u64 = 2000;
const VALIDATE: Duration = Duration::from_secs(2);

fn thread_ns() -> u64 {
    let t = clock_gettime(ClockId::ThreadCPUTime);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

fn sleeping(lane: &Lane) {
    until(|| {
        fs::read_to_string(format!("/proc/{}/status", lane.pid))
            .unwrap()
            .lines()
            .any(|s| s.starts_with("State:\tS"))
    });
    assert_eq!(
        group("helpers", "cgroup.procs").trim(),
        lane.pid.to_string()
    );
}

fn idle(lane: &Lane, h: i32, hz: u64) {
    sleeping(lane);
    let counts = lane.rx.pull_counts();
    let mut set = [PollFd::from_borrowed_fd(lane.rx.pull_fd(), PollFlags::IN)];
    let timeout = Timespec::try_from(Duration::from_millis(250)).unwrap();
    let helper = cpu("helpers");
    let start = Instant::now();
    let owner = thread_ns();
    for _ in 0..4 {
        assert_eq!(poll(&mut set, Some(&timeout)).unwrap(), 0);
        assert!(set[0].revents().is_empty());
    }
    let owner = thread_ns() - owner;
    let wall = start.elapsed().as_micros();
    let helper = cpu("helpers") - helper;
    assert!(wall >= 1_000_000);
    assert_eq!(helper, 0);
    assert_eq!(lane.rx.pull_counts(), counts);
    sleeping(lane);
    println!(
        "pull idle h={h} hz={hz} polls=4 wakes=0 wall_us={wall} owner_ns={owner} helper_us={helper}"
    );
}

fn period(i: u64) -> Duration {
    Duration::from_nanos(i * 1_000_000_000 / 60)
}

fn sample(id: u64, h: i32, hz: u64) {
    let mut g = grant(id, h);
    g.scope.target = Target::Component(SurfaceId::new(id as u32, 1));
    let mut lane = Lane::open_grant(g);
    let area = full(h);
    let mut bytes = vec![0; g.capacity];
    let reads = g.capacity.div_ceil(1 << 20) as u64;
    let counts = |n| (n, n, n * g.capacity as u64, n * reads);
    let mut owner_ns = 0;
    let mut missed = 0;
    let mut late_start = 0;
    let mut late_check = 0;
    let mut last = None;
    for (first, count) in [(1, WARM), (WARM + 1, N)] {
        let measured = first > 1;
        if measured {
            sleeping(&lane);
        }
        let helper_start = cpu("helpers");
        let origin = Instant::now();
        for i in 0..count {
            let frame = first + i;
            let due = origin + period(i + 1);
            if hz != 0 {
                let at = origin + period(i);
                thread::sleep(at.saturating_duration_since(Instant::now()));
                if measured && Instant::now() >= due {
                    late_start += 1;
                }
            }
            pixels::paint(frame, &mut bytes);
            lane.source.write_all_at(&bytes, 0).unwrap();
            let now = Instant::now();
            let end = now + VALIDATE;
            let req = lane
                .rx
                .begin(g.scope, offer(h, frame, area, end), now)
                .unwrap();
            assert_eq!((req.area, req.bytes), (area, g.capacity));
            let start = thread_ns();
            lane.rx.dispatch_pull(g.scope).unwrap();
            lane.receive(end).unwrap();
            lane.rx.publish(g.scope).unwrap();
            let cost = thread_ns() - start;
            if measured {
                owner_ns += cost;
                if hz != 0 && Instant::now() >= due {
                    missed += 1;
                }
            }
            let image = lane.rx.reference(g.scope, lane.engine).unwrap();
            assert_eq!(image.id().frame, frame);
            pixels::check_pixels(frame, h as u32, image.bytes()).unwrap();
            assert_eq!(lane.rx.pull_counts(), counts(frame));
            if measured && hz != 0 && Instant::now() >= due {
                late_check += 1;
            }
            if frame == WARM + N {
                last = Some(image);
            }
        }
        if measured {
            let wall = origin.elapsed().as_micros();
            sleeping(&lane);
            let helper_us = cpu("helpers") - helper_start;
            let combined_ns = owner_ns + helper_us * 1000;
            let (jobs, complete, copied, preads) = counts(count);
            println!(
                "pull timing h={h} hz={hz} target=component warm={WARM} measured={count} jobs={jobs} complete={complete} bytes={copied} reads={preads} wall_us={wall} owner_ns={owner_ns} helper_us={helper_us} combined_ns={combined_ns} late_start={late_start} missed={missed} late_check={late_check}"
            );
        }
    }
    idle(&lane, h, hz);
    lane.finish(last.unwrap(), &bytes);
}

pub(super) fn run(h: i32) {
    assert!(matches!(h, 24 | 512));
    assert_eq!(WIDTH as u32, pixels::WIDTH);
    sample(11, h, 0);
    sample(12, h, 60);
}
