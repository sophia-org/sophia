//! CPU the shell pixel ring's receiver spends on one frame (t448, step A3).
//! A measurement: it asserts correct pixels and settlement, never a cost.
//! The numbers are observations of one process on a shared machine.
//!
//! `cargo test --release -p sophia-runtime --test shell_ring_cpu -- --ignored --nocapture`
//!
//! Timed per frame: all CPU of the image worker's thread, from blocking for
//! one frame to blocking after the next. That is its wake, two generation
//! reads, the new zeroed buffer, one positioned read, the premultiplied and
//! opaque scan, and handing on the result. The producer, the owner and the
//! pixel check run on other threads and are not in it.
#![cfg(target_os = "linux")]

#[path = "support/ring_workload.rs"]
#[allow(dead_code)]
mod workload;

use serde_json::{Value, json};
use sophia_runtime::{ISB_PIXEL_VALIDATION_BYTES, IsbPixelValidation};
use std::collections::VecDeque;
use std::hint::black_box;
use std::os::unix::fs::FileExt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use workload::{Pace, WIDTH, Workload, check_pixels, check_settlement, paint, run};

const WARM_UP: usize = 120;
const FRAMES: usize = 2000;
const HEADER: usize = 4096;

fn distribution(mut samples: Vec<u64>) -> Value {
    samples.sort_unstable();
    let rank = |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1];
    json!({
        "mean": samples.iter().sum::<u64>() / samples.len() as u64,
        "p50": rank(50), "p95": rank(95), "p99": rank(99), "max": rank(100),
    })
}

fn load() -> String {
    std::fs::read_to_string("/proc/loadavg")
        .unwrap()
        .trim_end()
        .to_owned()
}

/// The whole receiver, whatever its implementation.
fn measure(height: u32, pace: Pace) -> Value {
    let before = load();
    let run = run(
        Workload {
            pace,
            ..Workload::accepted(height, (WARM_UP + FRAMES) as u64)
        },
        |frame, bytes| check_pixels(frame, height, bytes).unwrap(),
    );
    check_settlement(&run.offers, &run.records).unwrap();
    // The reading after the last warm-up frame starts the block.
    let block = &run.worker[WARM_UP..];
    assert_eq!(block.len(), FRAMES + 1);
    let frames: Vec<_> = block.windows(2).map(|w| w[1].since(w[0])).collect();
    let total = block[FRAMES].since(block[0]);
    json!({
        "height": height,
        "pace": format!("{pace:?}"),
        "frames": FRAMES,
        "cpu_ns": distribution(frames.iter().map(|frame| frame.cpu_ns).collect()),
        "block_cpu_ns_per_frame": total.cpu_ns / FRAMES as u64,
        "minor_faults_before_block": block[0].minor_faults,
        "minor_faults_per_frame": total.minor_faults as f64 / FRAMES as f64,
        "overdue_frames": run.overdue,
        "load_before": before,
        "load_after": load(),
    })
}

fn thread_cpu_ns() -> u64 {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    u64::try_from(time.tv_sec).unwrap() * 1_000_000_000 + u64::try_from(time.tv_nsec).unwrap()
}

/// Today's stages, repeated outside the receiver: its copy is private and has
/// no timing points. Only the scan is product code. The rest copies the calls
/// of `OwnedRingRead::copy` and says nothing about a changed receiver.
fn replay_stages(height: u32) -> Value {
    let bytes = WIDTH as usize * height as usize * 4;
    let mut ring = sophia_linux_peer::ProducerRing::create(HEADER + bytes).unwrap();
    let file = std::fs::File::from(ring.source_fd().try_clone_to_owned().unwrap());
    let mut stages: [Vec<u64>; 5] = Default::default();
    // As many buffers stay alive as the workload keeps leased.
    let mut leased = VecDeque::new();
    for frame in 0..WARM_UP + FRAMES {
        // Drawn by another thread, as in the workload, so the pixels do not
        // start in this thread's own cache.
        let pixels = &mut ring.bytes_mut()[HEADER..];
        std::thread::scope(|scope| {
            scope.spawn(|| paint(frame as u64, pixels));
        });
        let start = thread_cpu_ns();
        let empty = thread_cpu_ns();
        for _ in 0..2 {
            let mut generation = [0; 8];
            file.read_exact_at(&mut generation, 0).unwrap();
            black_box(generation);
        }
        let generations = thread_cpu_ns();
        let mut buffer = Vec::new();
        buffer.try_reserve_exact(bytes).unwrap();
        buffer.resize(bytes, 0);
        black_box(&mut buffer);
        let allocated = thread_cpu_ns();
        file.read_exact_at(&mut buffer, HEADER as u64).unwrap();
        let read = thread_cpu_ns();
        let mut scan = IsbPixelValidation::from_owned(buffer.into_boxed_slice()).unwrap();
        while !scan.step_with_budget(ISB_PIXEL_VALIDATION_BYTES).unwrap() {}
        let image = black_box(scan.finish().unwrap());
        let scanned = thread_cpu_ns();
        assert!(image.opaque());
        leased.push_back(image);
        if leased.len() > 3 {
            leased.pop_front();
        }
        if frame >= WARM_UP {
            let marks = [start, empty, generations, allocated, read, scanned];
            for (stage, mark) in stages.iter_mut().zip(marks.windows(2)) {
                stage.push(mark[1] - mark[0]);
            }
        }
    }
    let [clock, generations, buffer, read, scan] = stages.map(distribution);
    json!({
        "height": height, "clock_read": clock, "generation_reads": generations,
        "new_buffer": buffer, "positioned_read": read, "scan": scan,
    })
}

#[test]
#[ignore = "receiver CPU measurement; run explicitly in an optimized build"]
fn record_receiver_cpu_per_frame() {
    if cfg!(debug_assertions) {
        panic!("use --release for receiver CPU");
    }
    let mut receiver = Vec::new();
    let mut stages = Vec::new();
    for height in [24, 512] {
        for pace in [Pace::Burst, Pace::Every(Duration::from_nanos(16_666_667))] {
            receiver.push(measure(height, pace));
            println!("{}", receiver.last().unwrap());
        }
        stages.push(
            std::thread::spawn(move || replay_stages(height))
                .join()
                .unwrap(),
        );
        println!("{}", stages.last().unwrap());
    }
    let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let path = format!(
        "{}/shell-ring-cpu-{}.json",
        env!("CARGO_TARGET_TMPDIR"),
        at.as_millis()
    );
    let record = json!({ "receiver": receiver, "replayed_stages": stages });
    std::fs::write(&path, format!("{record:#}\n")).unwrap();
    println!("wrote {path}");
}
