//! Isolated Linux lab only. Inspect this process's counters and count
//! just its own ring fds, without using the ring or exporting a handle.
use super::*;
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use sophia_linux_peer::ResidentPixels;
use sophia_protocol::Size;
use std::io::{Cursor, Read};
use std::process::Command;
use std::time::Duration;

struct Payload(Cursor<Vec<u8>>);
impl Input for Payload {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(to)
    }
}

fn counters() -> (u64, u64, usize) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let count = |key: &str| {
        let line = status.lines().find_map(|l| l.strip_prefix(key)).unwrap();
        line.split_whitespace()
            .next()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            * 1024
    };
    let rings = std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter(|fd| {
            let target = fd.as_ref().unwrap().path().read_link().unwrap();
            target.as_os_str() == "anon_inode:[io_uring]"
        })
        .count();
    (count("VmLck:"), count("VmPin:"), rings)
}

fn picture() -> (Grant, Vec<u8>) {
    let grant = Grant {
        scope: Scope {
            connection: 10,
            grant: 11,
            channel: 12,
            target: Target::Component(SurfaceId::new(1, 1)),
        },
        max_width: 1920,
        max_height: 24,
        capacity: 1920 * 24 * 4,
        queue_bytes: 212992,
    };
    (grant, [0x11, 0x93, 0x55, 0xff].repeat(grant.capacity / 4))
}

fn payload() -> Payload {
    let (_, pixels) = picture();
    let mut data = 1u64.to_le_bytes().to_vec();
    data.extend_from_slice(&(pixels.len() as u64).to_le_bytes());
    data.extend_from_slice(&pixels);
    Payload(Cursor::new(data))
}

fn prepare(budget: &ImageBudget) -> Receiver<Payload> {
    Receiver::resident(payload(), picture().0, budget, || {}).unwrap()
}

fn begin(rx: &mut Receiver<Payload>) -> usize {
    let (g, pixels) = picture();
    let (width, height) = (g.max_width, g.max_height);
    let start = Instant::now();
    let request = rx
        .begin(
            g.scope,
            Offer {
                layout: WindowImageLayout {
                    frame: 1,
                    size: Size { width, height },
                    stride: 4 * width as u32,
                    format: 1,
                },
                damage: Rect {
                    x: 0,
                    y: 0,
                    width,
                    height,
                },
                deadline: start + Duration::from_secs(2),
            },
            start,
        )
        .unwrap();
    assert_eq!(request.bytes, pixels.len());
    (request.bytes + 16).div_ceil(MAX_TURN)
}

fn publish(rx: &mut Receiver<Payload>) -> WindowImageRef {
    let (g, pixels) = picture();
    let turns = begin(rx);
    for i in 1..=turns {
        let step = rx.turn(g.scope, Instant::now()).unwrap();
        assert_eq!(
            step,
            if i == turns {
                Step::Complete
            } else {
                Step::Progress
            }
        );
    }
    rx.publish(g.scope).unwrap();
    let image = rx
        .reference(g.scope, EngineInstance::next().unwrap())
        .unwrap();
    assert_eq!(image.bytes(), pixels);
    image
}

#[test]
#[ignore = "run alone with procfs, ordinary user and the existing lock allowance"]
fn one_disabled_ring_retains_only_the_last_display_image_and_never_crosses_exec() {
    if std::env::var_os("SOPHIA_T533_EXEC_WITNESS").is_some() {
        assert_eq!(counters(), (0, 0, 0));
        eprintln!("exec witness has no registration or ring");
        return;
    }
    let (grant, pixels) = picture();
    let n = ResidentPixels::extent(grant.capacity).unwrap() as u64;
    assert_eq!(counters(), (0, 0, 0));
    let budget = ImageBudget::new(2 << 20);
    let mut rx = prepare(&budget);
    assert_eq!(counters(), (2 * n, 0, 0));
    Receiver::pin_panel(std::iter::once(&mut rx)).unwrap();
    assert_eq!(counters(), (2 * n, 2 * n, 1));
    assert!(Receiver::pin_panel(std::iter::once(&mut rx)).is_err());
    let witness = Command::new(std::env::current_exe().unwrap())
        .env_clear()
        .env("SOPHIA_T533_EXEC_WITNESS", "1")
        .args([
            "one_disabled_ring_retains_only",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .output()
        .unwrap();
    assert!(witness.status.success(), "{witness:?}");
    assert!(
        String::from_utf8_lossy(&witness.stderr)
            .contains("exec witness has no registration or ring")
    );
    let held = publish(&mut rx);
    rx.close();
    drop(rx);
    budget.check_disposals();
    assert_eq!(counters(), (n, n, 1));
    assert_eq!(budget.used(), image_charge(grant.capacity, n as usize));
    std::thread::spawn(move || assert_eq!(held.bytes(), pixels))
        .join()
        .unwrap();
    budget.check_disposals();
    assert_eq!(counters(), (0, 0, 0));
    assert_eq!(budget.used(), 0);
    eprintln!(
        "locked and pinned bytes {} -> {n} -> 0, one ring -> 0, no fd after exec",
        2 * n
    );
}

#[test]
#[ignore = "run alone, an isolated child lowers only its own soft limit after both locks"]
fn refused_registration_returns_both_destinations_and_the_ring() {
    if std::env::var_os("SOPHIA_T533_PIN_SHORT").is_none() {
        let child = Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .env("SOPHIA_T533_PIN_SHORT", "1")
            .args([
                "refused_registration_returns_both",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
        eprintln!("{}", String::from_utf8_lossy(&child.stderr));
        assert!(
            String::from_utf8_lossy(&child.stderr)
                .contains("both locked, no remaining registration")
        );
        assert_eq!(counters(), (0, 0, 0));
        return;
    }
    assert_ne!(rustix::process::geteuid().as_raw(), 0);
    let budget = ImageBudget::new(2 << 20);
    let mut rx = prepare(&budget);
    let (locked, pins, rings) = counters();
    assert!(locked > 0);
    assert_eq!((pins, rings), (0, 0));
    let limit = getrlimit(Resource::Memlock);
    assert!(limit.current.is_none_or(|v| v >= locked));
    setrlimit(
        Resource::Memlock,
        Rlimit {
            current: Some(locked / 2),
            ..limit
        },
    )
    .unwrap();
    let Err(Failure::Registration {
        stage,
        errno: Some(errno),
    }) = Receiver::pin_panel(std::iter::once(&mut rx))
    else {
        panic!("expected a kernel refusal with the original errno");
    };
    assert_eq!(stage, "register_buffers");
    assert!(errno > 0);
    eprintln!("pin_stage={stage} pin_errno={errno}");
    assert_eq!(counters(), (locked, 0, 0));
    drop(rx);
    budget.check_disposals();
    assert_eq!(budget.used(), 0);
    assert_eq!(counters(), (0, 0, 0));
    eprintln!("both locked, no remaining registration");
}

#[test]
#[ignore = "run alone with procfs and the existing lock allowance"]
fn stopping_before_or_during_delivery_releases_each_registration_once() {
    let budget = ImageBudget::new(2 << 20);
    let (grant, _) = picture();
    let n = ResidentPixels::extent(grant.capacity).unwrap() as u64;
    for stop_at in 0..=4 {
        let mut rx = prepare(&budget);
        Receiver::pin_panel(std::iter::once(&mut rx)).unwrap();
        assert_eq!(counters(), (2 * n, 2 * n, 1));
        match stop_at {
            0 => (),
            1..=3 => {
                let turns = begin(&mut rx);
                let progress = [0, 0, 1, turns][stop_at];
                for k in 0..progress {
                    let step = rx.turn(grant.scope, Instant::now()).unwrap();
                    assert_eq!(
                        step,
                        if k + 1 == turns {
                            Step::Complete
                        } else {
                            Step::Progress
                        }
                    );
                }
                assert!(
                    rx.reference(grant.scope, EngineInstance::next().unwrap())
                        .is_none()
                );
            }
            _ => drop(publish(&mut rx)),
        }
        rx.close();
        rx.close();
        drop(rx);
        budget.check_disposals();
        assert_eq!(counters(), (0, 0, 0));
        assert_eq!(budget.used(), 0);
    }
}

#[test]
#[ignore = "one ring for two outputs, isolated ordinary Linux process"]
fn four_slots_share_one_table_across_out_of_order_returns() {
    let (grant, pixels) = picture();
    let n = ResidentPixels::extent(grant.capacity).unwrap() as u64;
    let budget = ImageBudget::new(2 << 20);
    let mut second = grant;
    second.scope.target = Target::Component(SurfaceId::new(2, 1));
    let pair = Funding::resident([grant, second], &budget, None).unwrap();
    let mut receivers = pair.map(|funds| Receiver::resident_on(payload(), funds, || {}).unwrap());
    Receiver::pin_panel(receivers.iter_mut()).unwrap();
    assert_eq!(counters(), (4 * n, 4 * n, 1));
    let [mut first, last] = receivers;
    let picture = publish(&mut first);
    drop(last);
    assert_eq!(counters(), (2 * n, 2 * n, 1));
    drop(first);
    budget.check_disposals();
    assert_eq!(counters(), (n, n, 1));
    assert_eq!(picture.bytes(), pixels);
    drop(picture);
    budget.check_disposals();
    assert_eq!(counters(), (0, 0, 0));
    assert_eq!(budget.used(), 0);
}

#[test]
fn window_registration_rejects_a_component_before_reserving_any_pages() {
    let (grant, _) = picture();
    let budget = ImageBudget::new(0);
    assert!(matches!(
        Receiver::resident_window(payload(), grant, &budget, || {}),
        Err(Failure::Invalid)
    ));
    assert!(!budget.disposal_started());
}

// Count all four mappings before disclosing the replacement. Retire the
// original producer while an independent reader still holds its last image.
#[test]
#[ignore = "isolated Linux process with room to lock and register both panel sizes"]
fn replacement_keeps_the_prior_reader_pinned_and_charged() {
    let (small, pixels) = picture();
    let mut large = small;
    large.scope.channel += 1;
    large.capacity = 1920 * 512 * 4;
    large.max_height = 512;
    let extent = |grant: Grant| ResidentPixels::extent(grant.capacity).unwrap() as u64;
    let small_bytes = extent(small);
    let large_bytes = extent(large);
    let small_cost = image_charge(small.capacity, small_bytes as usize);
    let large_cost = image_charge(large.capacity, large_bytes as usize);
    let peak = 2 * (small_bytes + large_bytes);
    let charge = 2 * (small_cost + large_cost) + small.queue_bytes + large.queue_bytes;
    let parent = ImageBudget::new(charge);
    assert_eq!(counters(), (0, 0, 0));
    let mut old = prepare(&parent);
    Receiver::pin_panel(std::iter::once(&mut old)).unwrap();
    let reader = publish(&mut old);
    let last_byte = parent.reserve(1).unwrap();
    let fresh = || Receiver::resident(Payload(Cursor::new(Vec::new())), large, &parent, || {});
    assert!(matches!(fresh(), Err(Failure::Budget)));
    assert_eq!(counters(), (2 * small_bytes, 2 * small_bytes, 1));
    drop(last_byte);
    let mut next = fresh().unwrap();
    Receiver::pin_panel(std::iter::once(&mut next)).unwrap();
    assert_eq!(counters(), (peak, peak, 2));
    assert_eq!(parent.used(), charge);
    drop(old);
    parent.check_disposals();
    let held = small_bytes + 2 * large_bytes;
    assert_eq!(counters(), (held, held, 2));
    assert_eq!(
        parent.used(),
        small_cost + 2 * large_cost + large.queue_bytes
    );
    drop(next);
    parent.check_disposals();
    assert_eq!(parent.used(), small_cost);
    assert_eq!(counters(), (small_bytes, small_bytes, 1));
    assert_eq!(reader.bytes(), pixels);
    drop(reader);
    parent.check_disposals();
    assert_eq!(parent.take_disposal_fault(), None);
    assert_eq!(parent.used(), 0);
    assert_eq!(counters(), (0, 0, 0));
    eprintln!(
        "replacement locked={peak} pinned={peak} peak_charge={charge} last_reader={small_bytes} final=0"
    );
}
