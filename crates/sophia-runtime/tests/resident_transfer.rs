//! Offline t533 experiment only. VmLck is for this whole process. Keep
//! the checks together in a separate test binary. No changes to limits.
#![cfg(all(
    feature = "experimental-resident-transfer",
    feature = "test-support",
    target_os = "linux"
))]

use sophia_linux_peer::ResidentPixels;
use sophia_protocol::{Rect, Size, SurfaceId};
use sophia_runtime::{
    EngineInstance, WindowImageLayout, WindowImageRef,
    image_budget::ImageBudget,
    private_transfer::{Failure, Grant, Input, MAX_TURN, Offer, Receiver, Scope, Step, Target},
};
use std::io::{self, IoSliceMut, Read};
use std::time::{Duration, Instant};

const QUEUE: u64 = 65_536;

fn locked() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find_map(|s| s.strip_prefix("VmLck:"))
        .unwrap();
    let mut parts = line.split_whitespace();
    let n = parts.next().unwrap().parse::<u64>().unwrap();
    assert_eq!(parts.next(), Some("kB"));
    n * 1024
}

struct Payload(io::Cursor<Vec<u8>>);

impl Input for Payload {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(to)
    }
}

fn allocation(target: Target, width: i32, height: i32) -> Grant {
    Grant {
        scope: Scope {
            connection: 1,
            grant: 2,
            channel: 3,
            target,
        },
        max_width: width,
        max_height: height,
        capacity: width as usize * height as usize * 4,
        queue_bytes: QUEUE,
    }
}

fn empty() -> Payload {
    Payload(io::Cursor::new(Vec::new()))
}

fn exercise(grant: Grant, prior: u64) -> (WindowImageRef, ImageBudget) {
    let width = grant.max_width;
    let height = grant.max_height;
    let pixels = [3, 5, 7, 255].repeat(grant.capacity / 4);
    let mut message = 1u64.to_le_bytes().to_vec();
    message.extend_from_slice(&(grant.capacity as u64).to_le_bytes());
    message.extend_from_slice(&pixels);
    let input = Payload(io::Cursor::new(message));
    let extent = ResidentPixels::extent(grant.capacity).unwrap() as u64;
    let charge = ((grant.capacity as u64).next_multiple_of(4096) + 4096).max(extent);
    let expected = charge * 2 + QUEUE;
    let short = ImageBudget::new(expected - 1);
    assert!(matches!(
        Receiver::resident(empty(), grant, &short, || {}),
        Err(Failure::Budget)
    ));
    assert_eq!(short.used(), 0);
    assert_eq!(locked(), prior);
    let budget = ImageBudget::new(expected);
    let mut receiver = Receiver::resident(input, grant, &budget, || {}).unwrap();
    assert_eq!(budget.used(), expected);
    let pair = locked() - prior;
    assert_eq!(
        pair,
        2 * extent,
        "locked bytes must equal two native extents"
    );
    let engine = EngineInstance::next().unwrap();
    let now = Instant::now();
    let offer = Offer {
        layout: WindowImageLayout {
            frame: 1,
            size: Size { width, height },
            stride: width as u32 * 4,
            format: 1,
        },
        damage: Rect {
            x: 0,
            y: 0,
            width,
            height,
        },
        deadline: now + Duration::from_secs(2),
    };
    let req = receiver.begin(grant.scope, offer, now).unwrap();
    assert_eq!(req.bytes, pixels.len());
    let turns = (req.bytes + 16).div_ceil(MAX_TURN);
    for turn in 1..=turns {
        assert_eq!(
            receiver.turn(grant.scope, now).unwrap(),
            if turn == turns {
                Step::Complete
            } else {
                Step::Progress
            }
        );
        assert!(receiver.reference(grant.scope, engine).is_none());
    }
    receiver.publish(grant.scope).unwrap();
    let picture = receiver.reference(grant.scope, engine).unwrap();
    assert_eq!(picture.bytes(), pixels);
    assert!(picture.bytes().as_ptr().align_offset(4096) == 0);
    receiver.close();
    drop(receiver);
    assert_eq!(budget.used(), charge);
    assert_eq!(locked(), prior + pair / 2);
    let read = picture.clone();
    std::thread::spawn(move || assert_eq!(read.bytes(), pixels))
        .join()
        .unwrap();
    assert_eq!(locked(), prior + pair / 2);
    eprintln!(
        "{}x{} locked_pair={} reader={} charge={}",
        width,
        height,
        pair,
        pair / 2,
        charge
    );
    (picture, budget)
}

#[test]
#[ignore = "offline unprivileged Linux guest, with /proc and existing lock allowance"]
fn private_destinations_live_through_the_last_reader() {
    let start = locked();
    let limits = std::fs::read_to_string("/proc/self/limits").unwrap();
    eprintln!(
        "{}",
        limits
            .lines()
            .find(|s| s.starts_with("Max locked memory"))
            .unwrap()
    );
    for n in [0, 33_177_601, usize::MAX] {
        assert!(
            matches!(ResidentPixels::reserve(n,usize::MAX),Err(e) if e.kind()==io::ErrorKind::InvalidInput)
        );
    }
    assert!(
        matches!(ResidentPixels::reserve(4097,4096),Err(e) if e.kind()==io::ErrorKind::InvalidInput)
    );
    assert_eq!(locked(), start);
    let small = allocation(Target::Component(SurfaceId::new(1, 1)), 1920, 24);
    let large = allocation(Target::Component(SurfaceId::new(2, 1)), 2560, 24);
    let extent = ResidentPixels::extent(small.capacity).unwrap();
    assert!(
        matches!(ResidentPixels::reserve(small.capacity,extent-1),Err(e) if e.kind()==io::ErrorKind::InvalidInput)
    );
    two_outputs(small, large, start);

    let (first, first_budget) = exercise(small, start);
    let one = locked();
    let (second, second_budget) = exercise(large, one);
    let both = locked();
    drop(first);
    first_budget.check_disposals();
    assert_eq!(locked(), start + both - one);
    std::thread::spawn(move || drop(second)).join().unwrap();
    second_budget.check_disposals();
    assert_eq!(locked(), start);
    let (window, budget) = exercise(
        allocation(Target::Window(SurfaceId::new(3, 1)), 540, 352),
        start,
    );
    drop(window);
    budget.check_disposals();
    assert_eq!(locked(), start);
}

fn two_outputs(small: Grant, large: Grant, start: u64) {
    let budget = ImageBudget::new(64 << 20);
    let a = Receiver::resident(empty(), small, &budget, || {}).unwrap();
    let b = Receiver::resident(empty(), large, &budget, || {}).unwrap();
    let live = locked() - start;
    let four = 2 * (small.capacity + large.capacity) as u64;
    assert!((four..=budget.used() - 2 * QUEUE).contains(&live));
    eprintln!(
        "two outputs simultaneously locked={live} charged={}",
        budget.used()
    );
    drop((a, b));
    assert_eq!(budget.used(), 0);
    assert_eq!(locked(), start);
}

#[test]
#[ignore = "offline Linux guest with the original 8 MiB soft limit, no elevated privileges"]
fn second_lock_refusal_releases_the_first() {
    let start = locked();
    let limits = std::fs::read_to_string("/proc/self/limits").unwrap();
    let soft = limits
        .lines()
        .find_map(|s| s.strip_prefix("Max locked memory"))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    assert_eq!(soft, "8388608", "fixture requires existing 8 MiB allowance");
    let full = allocation(Target::Window(SurfaceId::new(7, 1)), 1920, 1080);
    let single = ResidentPixels::reserve(
        full.capacity,
        ResidentPixels::extent(full.capacity).unwrap(),
    )
    .unwrap();
    assert!(locked() - start >= full.capacity as u64);
    drop(single);
    assert_eq!(locked(), start);
    let budget = ImageBudget::new(64 << 20);
    assert!(matches!(
        Receiver::resident(empty(), full, &budget, || {}),
        Err(Failure::Unbacked)
    ));
    assert_eq!(locked(), start);
    assert_eq!(budget.used(), 0);
    eprintln!("one 1080p image fits, second refused, additional charge and lock both zero");
    let (retry, budget) = exercise(
        allocation(Target::Window(SurfaceId::new(7, 1)), 540, 352),
        start,
    );
    drop(retry);
    budget.check_disposals();
    assert_eq!(locked(), start);
}

#[test]
#[ignore = "negative control only, no genuine backing receipt"]
fn supplied_receipt_does_not_lock_pages() {
    let prior = locked();
    let grant = allocation(Target::Component(SurfaceId::new(1, 1)), 1920, 24);
    let budget = ImageBudget::new(64 << 20);
    let rx = Receiver::supplied(
        empty(),
        grant,
        &budget,
        |buf| {
            buf.fill(0);
            buf.len()
        },
        || {},
    )
    .unwrap();
    assert!(budget.used() > 0);
    assert_eq!(
        locked(),
        prior,
        "the heap receipt must fail the positive lock check"
    );
    drop(rx);
    assert_eq!(budget.used(), 0);
}

#[test]
#[ignore = "offline unprivileged Linux guest with enough native pages for the declared cases"]
fn panel_size_follows_its_actual_pixels_on_large_displays() {
    let start = locked();
    let wide = allocation(Target::Component(SurfaceId::new(1, 1)), 7680, 24);
    let other = allocation(Target::Component(SurfaceId::new(2, 1)), 3840, 24);
    two_outputs(wide, other, start);
    for (w, h) in [(3840, 24), (7680, 24), (7680, 48), (2160, 36), (8192, 32)] {
        let (picture, budget) = exercise(
            allocation(Target::Component(SurfaceId::new(1, 1)), w, h),
            start,
        );
        drop(picture);
        budget.check_disposals();
        assert_eq!(locked(), start);
    }
    let budget = ImageBudget::new(512 << 20);
    let too_large = allocation(Target::Window(SurfaceId::new(1, 1)), 7680, 4320);
    assert!(matches!(
        Receiver::resident(empty(), too_large, &budget, || {}),
        Err(Failure::Invalid)
    ));
    assert_eq!(budget.used(), 0);
    assert_eq!(locked(), start);
}
