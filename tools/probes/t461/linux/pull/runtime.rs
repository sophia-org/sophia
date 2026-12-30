//! Stock guest only. The two destination leases belong to the real Receiver.
//! CPU includes fixture writes and byte verification in the owner's group.
#![forbid(unsafe_code)]
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{FallocateFlags, fallocate},
    process::{Pid, Signal, kill_process},
};
use sophia_protocol::{Rect, Size, SurfaceId};
use sophia_runtime::{
    EngineInstance, WindowImageLayout, WindowImageRef,
    image_budget::ImageBudget,
    private_transfer::{Failure, Grant, Offer, Pull, PullExit, Receiver, Scope, Step, Target},
};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::FileExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const WIDTH: i32 = 1920;
const LIMIT: Duration = Duration::from_secs(3);
const TICK: Duration = Duration::from_millis(1);

fn until(mut f: impl FnMut() -> bool) {
    let end = Instant::now() + LIMIT;
    while !f() {
        assert!(Instant::now() < end, "guest wait expired");
        thread::sleep(TICK);
    }
}

fn group(name: &str, file: &str) -> String {
    fs::read_to_string(format!("/cg/lab/{name}/{file}")).unwrap()
}
fn cpu(name: &str) -> u64 {
    group(name, "cpu.stat")
        .lines()
        .find_map(|line| line.strip_prefix("usage_usec "))
        .unwrap()
        .parse()
        .unwrap()
}
fn grant(id: u64, height: i32) -> Grant {
    let capacity = (WIDTH * height * 4) as usize;
    let surface = SurfaceId::new(id as u32, 1);
    Grant {
        scope: Scope {
            connection: id,
            grant: id,
            channel: id,
            target: if height == 24 {
                Target::Component(surface)
            } else {
                Target::Window(surface)
            },
        },
        max_width: WIDTH,
        max_height: height,
        capacity,
        queue_bytes: (capacity as u64).next_multiple_of(4096) + 4096,
    }
}
fn check(b: &ImageBudget, expected: u64) {
    b.check_disposals();
    assert_eq!(b.take_disposal_fault(), None);
    assert_eq!(b.used(), expected);
}
fn full(h: i32) -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: h,
    }
}
fn picture(h: i32, frame: u8) -> Vec<u8> {
    let mut bytes = vec![0; (h * WIDTH * 4) as usize];
    for (i, p) in bytes.chunks_exact_mut(4).enumerate() {
        p.copy_from_slice(&[frame, i as u8, (i >> 8) as u8, 255]);
    }
    bytes
}
fn offer(h: i32, frame: u64, damage: Rect, deadline: Instant) -> Offer {
    Offer {
        layout: WindowImageLayout {
            frame,
            size: Size {
                width: WIDTH,
                height: h,
            },
            stride: WIDTH as u32 * 4,
            format: 1,
        },
        damage,
        deadline,
    }
}

struct Lane {
    g: Grant,
    budget: ImageBudget,
    rx: Receiver<Pull>,
    source: File,
    engine: EngineInstance,
    pid: u32,
    exit: PullExit,
}

impl Lane {
    fn open(id: u64, h: i32) -> Self {
        let g = grant(id, h);
        Self::open_grant(g)
    }
    fn open_grant(g: Grant) -> Self {
        Self::open_on(g, ImageBudget::new(3 * g.queue_bytes))
    }
    fn open_on(g: Grant, budget: ImageBudget) -> Self {
        let (rx, source, exit) = Receiver::<Pull>::pull(g, &budget, || {}).unwrap();
        check(&budget, 3 * g.queue_bytes);
        let pid = exit.pid();
        assert!(pid > 1 && pid != std::process::id());
        // Startup inherits the owner envelope. Move the trusted child before any job.
        // With placement enabled the child must already be in its own leaf.
        let leaf = if fs::exists("/placed").unwrap() {
            "owner/intake"
        } else {
            fs::write("/cg/lab/helpers/cgroup.procs", pid.to_string()).unwrap();
            "helpers"
        };
        assert!(
            group(leaf, "cgroup.procs")
                .lines()
                .any(|s| s == pid.to_string())
        );
        assert_eq!(source.metadata().unwrap().len(), g.capacity as u64);
        Self {
            g,
            budget,
            rx,
            source,
            engine: EngineInstance::next().unwrap(),
            pid,
            exit,
        }
    }
    fn start(&mut self, frame: u64, damage: Rect, expected: Rect, limit: Duration) -> Instant {
        let now = Instant::now();
        let end = now + limit;
        let req = self
            .rx
            .begin(
                self.g.scope,
                offer(self.g.max_height, frame, damage, end),
                now,
            )
            .unwrap();
        assert_eq!(req.area, expected);
        assert_eq!(req.bytes, (expected.width * expected.height * 4) as usize);
        self.rx.dispatch_pull(self.g.scope).unwrap();
        end
    }
    fn receive(&mut self, end: Instant) -> Result<(), Failure> {
        for _ in 0..4 {
            let now = Instant::now();
            match self.rx.turn(self.g.scope, now)? {
                Step::Complete => return Ok(()),
                Step::Waiting => {}
                step => panic!("unexpected {step:?}"),
            }
            let timeout =
                Timespec::try_from(end.saturating_duration_since(Instant::now())).unwrap();
            let mut fds = [PollFd::from_borrowed_fd(self.rx.pull_fd(), PollFlags::IN)];
            poll(&mut fds, Some(&timeout)).unwrap();
        }
        panic!("unexpected repeated readiness")
    }
    fn publish(&mut self, end: Instant, frame: u64) -> WindowImageRef {
        self.receive(end).unwrap();
        self.rx.publish(self.g.scope).unwrap();
        let image = self.rx.reference(self.g.scope, self.engine).unwrap();
        assert_eq!(image.id().frame, frame);
        image
    }
    fn frame(&mut self, frame: u64, bytes: &[u8], damage: Rect, expected: Rect) -> WindowImageRef {
        self.source.write_all_at(bytes, 0).unwrap();
        let end = self.start(frame, damage, expected, LIMIT);
        let image = self.publish(end, frame);
        assert_eq!(image.bytes(), bytes);
        image
    }
    fn baseline(&mut self) -> WindowImageRef {
        let h = self.g.max_height;
        self.frame(1, &picture(h, 1), full(h), full(h))
    }
    fn stop(&self) {
        kill_process(Pid::from_raw(self.pid as i32).unwrap(), Signal::STOP).unwrap();
        until(|| {
            fs::read_to_string(format!("/proc/{}/status", self.pid))
                .unwrap()
                .lines()
                .any(|s| s.starts_with("State:\tT"))
        });
    }
    fn finish(mut self, held: WindowImageRef, bytes: &[u8]) {
        let image = self.g.queue_bytes;
        drop(self.source);
        self.rx.close();
        drop(self.rx);
        until(|| self.exit.reaped());
        until(|| {
            self.budget.check_disposals();
            self.budget.used() == image
        });
        check(&self.budget, image);
        assert_eq!(held.bytes(), bytes);
        drop(held);
        until(|| {
            self.budget.check_disposals();
            self.budget.used() == 0
        });
        check(&self.budget, 0);
        println!(
            "pull reap id={} reader={image} final=0",
            self.g.scope.connection
        );
    }
}

fn repair(id: u64, h: i32) {
    let g = grant(id, h);
    let short = ImageBudget::new(3 * g.queue_bytes - 1);
    assert!(matches!(
        Receiver::<Pull>::pull(g, &short, || {}),
        Err(Failure::Budget)
    ));
    check(&short, 0);
    let mut lane = Lane::open(id, h);
    let first = lane.baseline();
    let area = Rect {
        x: 127,
        y: if h == 24 { 0 } else { 57 },
        width: 64,
        height: h.min(64),
    };
    let mut data = picture(h, 1);
    for f in [2, 3] {
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                data[((y * WIDTH + x) * 4) as usize] = f;
            }
        }
        if f == 2 {
            drop(lane.frame(2, &data, area, full(h)));
        }
    }
    // The second baseline filled a fresh spare despite its small declared damage.
    let now = Instant::now();
    assert_eq!(
        lane.rx.begin(g.scope, offer(h, 3, area, now + LIMIT), now),
        Err(Failure::Busy)
    );
    assert_eq!(first.bytes(), picture(h, 1));
    drop(first);
    let third = lane.frame(3, &data, area, area);
    let bytes = 2 * g.capacity as u64 + (area.height * 64 * 4) as u64;
    let reads = 2 * g.capacity.div_ceil(1 << 20) as u64 + area.height as u64;
    assert_eq!(lane.rx.pull_counts(), (3, 3, bytes, reads));
    println!("pull repair h={h} short=refused held=busy jobs=3 bytes={bytes} reads={reads}");
    lane.finish(third, &data);
}

// Only the source arrives on stdin. Every whole or torn black pixel is valid.
fn mutate() {
    let file = File::options()
        .read(true)
        .write(true)
        .open("/proc/self/fd/0")
        .unwrap();
    let len = file.metadata().unwrap().len();
    assert_eq!(len, 1920 * 512 * 4);
    let black = [0, 0, 0, 255u8].repeat(len as usize / 4);
    for _ in 0..512 {
        fallocate(
            &file,
            FallocateFlags::PUNCH_HOLE | FallocateFlags::KEEP_SIZE,
            0,
            len,
        )
        .unwrap();
        file.write_all_at(&black, 0).unwrap();
        std::io::stdout().write_all(b"x\n").unwrap();
        thread::sleep(TICK);
    }
}

fn hostile() {
    let mut lane = Lane::open(3, 512);
    let held = lane.baseline();
    let old = picture(512, 1);
    let mut child = Command::new("/owner")
        .arg("mutate")
        .stdin(lane.source.try_clone().unwrap())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reports = child.stdout.take().unwrap();
    let mut witness = || {
        let mut buf = [0; 2];
        let mut pollset = [PollFd::new(&reports, PollFlags::IN)];
        assert_eq!(
            poll(&mut pollset, Some(&Timespec::try_from(LIMIT).unwrap())).unwrap(),
            1
        );
        reports.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"x\n");
    };
    witness();
    let end = lane.start(2, full(512), full(512), LIMIT);
    let new = lane.publish(end, 2);
    let snapshot = new.bytes().to_vec();
    assert!(
        snapshot
            .chunks_exact(4)
            .all(|p| p[..3] == [0, 0, 0] && matches!(p[3], 0 | 255))
    );
    witness();
    child.kill().unwrap();
    child.wait().unwrap();
    // Deterministic overwrite after publication irrespective of race scheduling.
    lane.source.write_all_at(&picture(512, 9), 0).unwrap();
    fallocate(
        &lane.source,
        FallocateFlags::PUNCH_HOLE | FallocateFlags::KEEP_SIZE,
        0,
        lane.g.capacity as u64,
    )
    .unwrap();
    assert_eq!(held.bytes(), old);
    assert_eq!(new.bytes(), snapshot);
    drop(new);
    lane.finish(held, &old);
    println!("pull hostile rewrite=1 punch=1 immutable=2");
}

fn stalled() {
    let mut lane = Lane::open(4, 512);
    let mut sibling = Lane::open(5, 24);
    let held = lane.baseline();
    lane.stop();
    let end = lane.start(2, full(512), full(512), Duration::from_millis(750));
    assert_eq!(
        lane.rx.turn(lane.g.scope, Instant::now()),
        Ok(Step::Waiting)
    );
    assert_eq!(lane.rx.publish(lane.g.scope), Err(Failure::Incomplete));
    let other = sibling.baseline();
    assert!(Instant::now() < end && !lane.exit.reaped());
    check(&lane.budget, 3 * lane.g.queue_bytes);
    assert_eq!(lane.rx.pull_counts(), (2, 1, 3932160, 4));
    assert_eq!(lane.receive(end), Err(Failure::Deadline));
    assert!(Instant::now() >= end);
    assert_eq!(lane.rx.publish(lane.g.scope), Err(Failure::Closed));
    lane.finish(held, &picture(512, 1));
    sibling.finish(other, &picture(24, 1));
    println!("pull stopped sibling=1 timeout=1 published=0");
    let mut cancel = Lane::open(6, 24);
    let old = cancel.baseline();
    cancel.stop();
    let end = cancel.start(2, full(24), full(24), LIMIT);
    assert_eq!(
        cancel.rx.turn(cancel.g.scope, Instant::now()),
        Ok(Step::Waiting)
    );
    check(&cancel.budget, 3 * cancel.g.queue_bytes);
    assert!(!cancel.exit.reaped() && Instant::now() < end);
    cancel.finish(old, &picture(24, 1));
    println!("pull cancelled inflight=1");
}

fn burst(id: u64, h: i32, hz: u64) {
    let mut lane = Lane::open(id, h);
    drop(lane.baseline());
    let mut pixels = [picture(h, 2), picture(h, 3)];
    let before = lane.rx.pull_counts();
    let (owner, helper) = (cpu("owner"), cpu("helpers"));
    let start = Instant::now();
    let mut last = None;
    const N: u64 = 24;
    for i in 0..N {
        if hz > 0 {
            thread::sleep(
                (start + Duration::from_nanos(i * 1_000_000_000 / hz))
                    .saturating_duration_since(Instant::now()),
            );
        }
        let bytes = &mut pixels[i as usize % 2];
        bytes[0] = (i + 2) as u8;
        last = Some(lane.frame(i + 2, bytes, full(h), full(h)));
    }
    let wall = start.elapsed().as_micros();
    let (own, help) = (cpu("owner") - owner, cpu("helpers") - helper);
    let (j, c, b, r) = lane.rx.pull_counts();
    let bytes = lane.g.capacity as u64 * N;
    let reads = lane.g.capacity.div_ceil(1 << 20) as u64 * N;
    assert_eq!(
        (j - before.0, c - before.1, b - before.2, r - before.3),
        (N, N, bytes, reads)
    );
    println!(
        "pull work h={h} hz={hz} frames={N} jobs={N} bytes={bytes} reads={reads} wall_us={wall} owner_us={own} helper_us={help}"
    );
    lane.finish(last.unwrap(), &pixels[1]);
}

// No trusted writer may start with an incomplete reservation or an
// unregistered destination, even when both mappings are locked.
fn backing_controls() {
    use sophia_linux_peer::{ResidentPixels, ResidentReserveError, intake::Worker};
    let length = 1920 * 24 * 4;
    let extent = ResidentPixels::extent(length).unwrap();
    assert!(matches!(
        ResidentPixels::reserve_intake(length, extent - 1),
        Err(ResidentReserveError::Refused(_))
    ));
    let mut first = ResidentPixels::reserve_intake(length, extent).unwrap();
    let mut second = ResidentPixels::reserve_intake(length, extent).unwrap();
    assert!(matches!(
        Worker::start([&mut first, &mut second], || {}),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidInput
    ));
    first.release().unwrap();
    second.release().unwrap();
    println!("pull backing short=refused unregistered=refused");
}

mod pressure;
#[path = "runtime_pressure.rs"]
mod pressed;
mod timing;

fn main() {
    assert_eq!(std::env::current_exe().unwrap().to_str(), Some("/owner"));
    assert!(
        fs::read_to_string("/proc/cmdline")
            .unwrap()
            .split_whitespace()
            .any(|x| x == "sophia.t461=disposable")
    );
    if std::env::args().nth(1).as_deref() == Some("mutate") {
        return mutate();
    }
    if std::env::args().nth(1).as_deref() == Some("pressure-producer") {
        return pressure::producer();
    }
    if std::env::args().nth(1).as_deref() == Some("alias") {
        return pressed::alias();
    }
    if let Ok(h) = fs::read_to_string("/timing") {
        timing::run(h.trim().parse().unwrap());
    } else if fs::exists("/placed").unwrap() {
        return pressed::placed();
    } else if fs::exists("/pressed").unwrap() {
        pressed::run();
    } else {
        backing_controls();
        repair(1, 24);
        repair(2, 512);
        hostile();
        pressure::verify(13, 24);
        pressure::verify(14, 512);
        stalled();
        for (id, h, hz) in [(7, 24, 0), (8, 512, 0), (9, 24, 60), (10, 512, 60)] {
            burst(id, h, hz);
        }
    }
    for name in ["owner", "helpers"] {
        assert!(
            group(name, "memory.events")
                .lines()
                .all(|line| line.ends_with(" 0"))
        );
        assert_eq!(group(name, "pids.events").trim(), "max 0");
        let peak = group(name, "memory.peak").trim().parse::<u64>().unwrap();
        println!("pull group name={name} peak={peak} events=0");
    }
}
