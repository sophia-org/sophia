//! Single-threaded, supervised fixture only. Its private stream is not an SDK protocol.
#![allow(unsafe_code)]
use sophia_shared_memory::{FrameLease, Layout, Offer, ProducerRing, RingReader, SnapshotPool};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const WARM: usize = 32;
const EPOCH: u64 = 17;

#[derive(Clone, Copy)]
struct Case {
    layout: Layout,
    keep: usize,
    frames: usize,
    staged: bool,
    slow: bool,
    verifier: Verifier,
}

#[derive(Clone, Copy)]
enum Verifier {
    Scalar,
    Reduce,
}

impl Verifier {
    fn name(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Reduce => "reduce",
        }
    }

    // Check the entire private frame against this fixture's repeating pixel.
    // Neither mode substitutes for application-specific validation.
    fn matches(self, data: &[u8], expected: [u8; 4]) -> bool {
        let (pixels, tail) = data.as_chunks::<4>();
        if pixels.is_empty() || !tail.is_empty() {
            return false;
        }
        match self {
            Self::Scalar => data.chunks_exact(4).all(|p| p == expected),
            Self::Reduce => {
                // XOR sets a bit for every mismatch. OR preserves it even
                // when the same bit differs in many pixels. LLVM can group
                // these independent comparisons into vector operations.
                let expected = u32::from_ne_bytes(expected);
                pixels
                    .iter()
                    .fold(0u32, |mask, p| mask | (u32::from_ne_bytes(*p) ^ expected))
                    == 0
            }
        }
    }
}

fn resources() -> [i64; 6] {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: on success getrusage initializes this exact struct.
    let r = unsafe {
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()), 0);
        usage.assume_init()
    };
    #[allow(clippy::unnecessary_cast)] // timeval fields differ across Unix ABIs.
    let us = |t: libc::timeval| t.tv_sec as i64 * 1_000_000 + t.tv_usec as i64;
    [
        us(r.ru_utime),
        us(r.ru_stime),
        r.ru_minflt as _,
        r.ru_majflt as _,
        r.ru_nvcsw as _,
        r.ru_nivcsw as _,
    ]
}

fn delta(before: [i64; 6]) -> [i64; 6] {
    let after = resources();
    std::array::from_fn(|i| after[i] - before[i])
}

fn send(s: &mut UnixStream, fields: [u64; 4]) {
    let mut wire = [0; 32];
    for (dst, value) in wire.chunks_exact_mut(8).zip(fields) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    s.write_all(&wire).unwrap();
}

fn recv(s: &mut UnixStream) -> [u64; 4] {
    let mut wire = [0; 32];
    s.read_exact(&mut wire).unwrap();
    std::array::from_fn(|i| u64::from_le_bytes(wire[i * 8..i * 8 + 8].try_into().unwrap()))
}

fn fields(o: Offer) -> [u64; 4] {
    [o.epoch, o.slot as u64, o.generation, o.bytes as u64]
}

fn pixel(i: usize) -> [u8; 4] {
    let b = i as u8;
    [b, !b, b.wrapping_mul(3), 255]
}

fn consume(mut s: UnixStream, mut reader: RingReader, case: Case) {
    let mut pool = SnapshotPool::new(case.keep, case.layout.capacity()).unwrap();
    let mut held: [Option<FrameLease>; 4] = [const { None }; 4];
    let mut before = resources();
    for i in 0..WARM + case.frames {
        if i == WARM {
            s.write_all(&[1]).unwrap();
            before = resources();
        }
        let [epoch, slot, generation, bytes] = recv(&mut s);
        let offer = Offer {
            epoch,
            slot: slot.try_into().unwrap(),
            generation,
            bytes: bytes.try_into().unwrap(),
        };
        assert_eq!(offer.bytes, case.layout.capacity());
        let entry = &mut held[i % case.keep];
        if let Some(previous) = entry.take() {
            assert_eq!(previous.bytes()[..4], pixel(i - case.keep));
        }
        let frame = reader.capture(offer, &mut pool).unwrap();
        // Both arms pay for a full content check, always on the private copy.
        let expected = pixel(i);
        assert!(case.verifier.matches(frame.bytes(), expected));
        *entry = Some(frame);
        if case.slow {
            std::thread::sleep(Duration::from_millis(1));
        }
        send(&mut s, fields(offer));
    }
    let usage = delta(before);
    drop(held);
    drop(pool);
    drop(reader);
    for n in usage {
        s.write_all(&n.to_le_bytes()).unwrap();
    }
}

fn produce(
    s: &mut UnixStream,
    ring: &mut ProducerRing,
    case: Case,
    scratch: &mut [u8],
    start: usize,
    times: &mut [u64],
) {
    let mut pending = [None; 4];
    let mut sent = 0;
    let depth = case.layout.slots();
    for i in 0..times.len() {
        while sent < times.len().min(i + depth) {
            let begin = Instant::now();
            let mut fill = ring.acquire(case.layout.capacity()).unwrap();
            let p = pixel(start + sent);
            if case.staged {
                scratch.as_chunks_mut::<4>().0.fill(p);
                fill.bytes_mut().copy_from_slice(scratch);
            } else {
                fill.bytes_mut().as_chunks_mut::<4>().0.fill(p);
            }
            let o = fill.publish();
            pending[sent % depth] = Some((o, begin));
            send(s, fields(o));
            sent += 1;
        }
        let (o, begin) = pending[i % depth].take().unwrap();
        assert_eq!(recv(s), fields(o));
        ring.release(o).unwrap();
        times[i] = begin.elapsed().as_nanos() as u64;
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert!(
        (6..=7).contains(&args.len()),
        "direct|staged bytes slots keep frames burst|slow [scalar|reduce]"
    );
    let number = |i: usize| args[i].parse::<usize>().unwrap();
    let case = Case {
        layout: Layout::new(number(2), number(1)).unwrap(),
        verifier: match args.get(6).map(String::as_str) {
            None | Some("scalar") => Verifier::Scalar,
            Some("reduce") => Verifier::Reduce,
            _ => panic!("verifier"),
        },
        keep: number(3),
        frames: number(4),
        staged: match &args[0][..] {
            "staged" => true,
            "direct" => false,
            _ => panic!("arm"),
        },
        slow: match &args[5][..] {
            "burst" => false,
            "slow" => true,
            _ => panic!("workload"),
        },
    };
    assert!((1..=4).contains(&case.keep) && (1..=100_000).contains(&case.frames));
    let start = Instant::now();
    let mut ring = ProducerRing::new(case.layout, EPOCH).unwrap();
    let reader = ring.reader().unwrap();
    #[cfg(target_os = "macos")]
    let reader = {
        let mut r = reader;
        r.inherit_read_only().unwrap();
        r
    };
    let (mut a, b) = UnixStream::pair().unwrap();
    for s in [&a, &b] {
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
    }
    // SAFETY: standalone single-threaded program. No inherited locks, no
    // Objective-C or GUI. The child touches only the opted-in reader and
    // its own stream, and bypasses all inherited destructors with _exit.
    let pid = unsafe { libc::fork() };
    assert!(pid >= 0);
    if pid == 0 {
        std::mem::forget(ring);
        drop(a);
        let ok = std::panic::catch_unwind(|| consume(b, reader, case)).is_ok();
        unsafe { libc::_exit(i32::from(!ok)) };
    }
    drop(b);
    drop(reader);
    let mut scratch = vec![
        0;
        if case.staged {
            case.layout.capacity()
        } else {
            0
        }
    ];
    let mut times = vec![0; case.frames];
    produce(&mut a, &mut ring, case, &mut scratch, 0, &mut [0; WARM]);
    let mut ready = [0];
    a.read_exact(&mut ready).unwrap();
    assert_eq!(ready, [1]);
    let setup = start.elapsed().as_micros();
    let begin = Instant::now();
    let before = resources();
    produce(&mut a, &mut ring, case, &mut scratch, WARM, &mut times);
    let parent = delta(before);
    let elapsed = begin.elapsed().as_micros();
    let cleanup = Instant::now();
    let child: [i64; 6] = std::array::from_fn(|_| {
        let mut bytes = [0; 8];
        a.read_exact(&mut bytes).unwrap();
        i64::from_le_bytes(bytes)
    });
    drop(a);
    drop(scratch);
    drop(ring);
    let mut status = 0;
    // SAFETY: wait only for the fixture's own child.
    assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
    assert_eq!(status, 0);
    let teardown = cleanup.elapsed().as_micros();
    times.sort_unstable();
    let p99 = times[(case.frames * 99).div_ceil(100) - 1];
    let bytes = case.layout.capacity();
    let slots = case.layout.slots();
    let copies = 1 + usize::from(case.staged);
    println!(
        r#"{{"arm":"{}","workload":"{}","verifier":"{}","bytes":{bytes},"slots":{slots},"keep":{},"frames":{},"producer":{parent:?},"consumer":{child:?},"p99_ns":{p99},"elapsed_us":{elapsed},"setup_warm_us":{setup},"teardown_us":{teardown},"source_bytes":{},"pool_bytes":{},"copy_bytes_per_frame":{},"control_records":{}}}"#,
        args[0],
        args[5],
        case.verifier.name(),
        case.keep,
        case.frames,
        case.layout.source_bytes(),
        bytes * case.keep,
        bytes * copies,
        case.frames * 2
    );
}

#[test]
fn exact_verifiers_reject_partial_or_corrupted_frames() {
    let pixel = [0, 1, 128, 255];
    for verifier in [Verifier::Scalar, Verifier::Reduce] {
        assert!(!verifier.matches(&[], pixel));
        for n in [1, 2, 15, 16, 17, 63, 64, 65, 1025] {
            let mut data = pixel.repeat(n);
            assert!(verifier.matches(&data, pixel));
            for index in 0..data.len() {
                data[index] ^= 1;
                assert!(!verifier.matches(&data, pixel));
                data[index] ^= 1;
            }
            for partial in 1..=3 {
                assert!(!verifier.matches(&data[..data.len() - partial], pixel));
            }
            // Repeated errors must not cancel in a reduction.
            for p in data.chunks_exact_mut(4) {
                p[3] ^= 128;
            }
            assert!(!verifier.matches(&data, pixel));
        }
    }
}
