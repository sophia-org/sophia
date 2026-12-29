//! The same test file runs in the runtime and in the native portable harness.
//! The owner verdict and backing count are supplied. No host is qualified.
use sophia_protocol::{Rect, Size, SurfaceId};
use sophia_runtime::{
    EngineInstance, WindowImageLayout, WindowImageRef,
    image_budget::ImageBudget,
    private_transfer::{
        Failure, Grant, Input, MAX_TURN, Offer, Receiver, Request, Scope, Step, Target,
    },
};
use std::io::{self, IoSliceMut, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const SURFACE: SurfaceId = SurfaceId::new(3, 1);
const WINDOW: Target = Target::Window(SURFACE);
const PANEL: Target = Target::Component(SURFACE);
const ACCOUNT: u64 = 64 << 20;
const CAPACITY: usize = 2560 * 24 * 4;
const QUEUE: u64 = 65536;
fn grant(target: Target) -> Grant {
    Grant {
        scope: Scope {
            connection: 7,
            grant: 11,
            channel: 9,
            target,
        },
        max_width: 2560,
        max_height: 1080,
        capacity: CAPACITY,
        queue_bytes: QUEUE,
    }
}
fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}
fn offer(frame: u64, now: Instant, width: i32, height: i32) -> Offer {
    Offer {
        layout: WindowImageLayout {
            frame,
            size: Size { width, height },
            stride: width as u32 * 4,
            format: 1,
        },
        damage: rect(0, 0, width, height),
        deadline: now + Duration::from_secs(2),
    }
}
fn backing(bytes: &mut [u8]) -> usize {
    bytes.len()
}
fn header(r: Request) -> [u8; 16] {
    let mut packet = [0; 16];
    packet[..8].copy_from_slice(&r.frame.to_le_bytes());
    packet[8..].copy_from_slice(&(r.bytes as u64).to_le_bytes());
    packet
}
fn frame_bytes(r: Request, pixels: &[u8], stride: usize) -> Vec<u8> {
    let mut data = header(r).to_vec();
    let a = r.area;
    for row in a.y..a.y + a.height {
        let first = row as usize * stride + a.x as usize * 4;
        data.extend_from_slice(&pixels[first..first + a.width as usize * 4])
    }
    assert_eq!(data.len(), r.bytes + 16);
    data
}
fn pixels(w: i32, h: i32, color: u8) -> Vec<u8> {
    [color, 1, 2, 255].repeat((w * h) as usize)
}
fn draw(bytes: &mut [u8], stride: usize, area: Rect, color: u8) {
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            bytes[y as usize * stride + x as usize * 4] = color;
        }
    }
}

type Lane = Receiver<Source>;
struct Source {
    queue: std::rc::Rc<std::cell::RefCell<std::collections::VecDeque<u8>>>,
    limit: usize,
    calls: Arc<AtomicUsize>,
}
impl Input for Source {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        assert!(to.iter().map(|s| s.len()).sum::<usize>() <= MAX_TURN);
        let mut queue = self.queue.borrow_mut();
        if queue.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let mut count = 0;
        for dst in to {
            let n = dst.len().min(queue.len()).min(self.limit - count);
            for (byte, src) in dst[..n].iter_mut().zip(queue.drain(..n)) {
                *byte = src;
            }
            count += n;
            if count == self.limit || queue.is_empty() {
                break;
            }
        }
        Ok(count)
    }
}
struct Trial {
    rx: Lane,
    scope: Scope,
    now: Instant,
    calls: Arc<AtomicUsize>,
    wakes: Arc<AtomicUsize>,
    queue: std::rc::Rc<std::cell::RefCell<std::collections::VecDeque<u8>>>,
}
impl Trial {
    fn new(target: Target, limit: usize, budget: &ImageBudget) -> Self {
        let calls = Arc::<AtomicUsize>::default();
        let queue = std::rc::Rc::<std::cell::RefCell<std::collections::VecDeque<u8>>>::default();
        let input = Source {
            queue: queue.clone(),
            limit,
            calls: calls.clone(),
        };
        let g = grant(target);
        let wakes = Arc::<AtomicUsize>::default();
        let notify = wakes.clone();
        let rx = Receiver::supplied(input, g, budget, backing, move || {
            notify.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        Self {
            rx,
            scope: g.scope,
            now: Instant::now(),
            calls,
            wakes,
            queue,
        }
    }
    fn start(&mut self, frame: Offer) -> Request {
        self.rx.begin(self.scope, frame, self.now).unwrap()
    }
    fn read(&mut self, data: &[u8]) -> Result<Step, Failure> {
        self.queue.borrow_mut().extend(data);
        for _ in 0..=data.len() + 1 {
            let calls = self.calls.load(Ordering::Relaxed);
            let result = self.rx.turn(self.scope, self.now)?;
            assert_eq!(self.calls.load(Ordering::Relaxed), calls + 1);
            if result != Step::Progress {
                return Ok(result);
            }
        }
        panic!("lost progress")
    }
    fn show(&mut self, frame: Offer, pixels: &[u8]) -> Request {
        let r = self.start(frame);
        assert_eq!(
            self.read(&frame_bytes(r, pixels, frame.layout.stride as usize)),
            Ok(Step::Complete)
        );
        self.rx.publish(self.scope).unwrap();
        assert_eq!(self.rx.publish(self.scope), Err(Failure::Incomplete));
        r
    }
    fn picture(&mut self) -> WindowImageRef {
        self.rx
            .reference(self.scope, EngineInstance::next().unwrap())
            .unwrap()
    }
}

#[test]
fn two_roles_receive_only_the_missing_rows_across_alternating_destinations() {
    for target in [PANEL, WINDOW] {
        for chunk in [1, 3, 17, 125, MAX_TURN] {
            let mut t = Trial::new(target, chunk, &ImageBudget::new(ACCOUNT));
            let mut image = pixels(41, 29, 3);
            let mut supplied = 0;
            for frame in 1..=24 {
                let mut f = offer(frame, t.now, 41, 29);
                if frame > 1 {
                    f.damage = rect(3, 2, 5, 19);
                }
                draw(&mut image, 41 * 4, f.damage, frame as u8);
                let r = t.show(f, &image);
                supplied += r.bytes;
                assert_eq!(r.bytes, if frame < 3 { 41 * 29 * 4 } else { 5 * 19 * 4 });
                assert_eq!(t.picture().bytes(), image);
            }
            assert_eq!(supplied, 2 * 41 * 29 * 4 + 22 * 5 * 19 * 4);
        }
    }
}

#[test]
fn repair_covers_intervening_damage_and_empty_frames_and_history_loss() {
    let mut t = Trial::new(WINDOW, 23, &ImageBudget::new(ACCOUNT));
    let mut image = pixels(31, 27, 0);
    for (i, area) in [
        rect(0, 0, 31, 27),
        rect(3, 1, 2, 2),
        rect(9, 2, 3, 7),
        rect(31, 27, 0, 0),
        rect(31, 27, 0, 0),
        rect(0, 1, 2, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let mut f = offer(i as u64 + 1, t.now, 31, 27);
        f.damage = area;
        if i == 5 {
            t.rx.invalidate_baseline();
        }
        draw(&mut image, 31 * 4, area, 50 + i as u8);
        let r = t.show(f, &image);
        match i {
            2 => assert_eq!(r.area, rect(3, 1, 9, 8)),
            3 => assert_eq!(r.area, rect(9, 2, 3, 7)),
            4 => assert_eq!(r.bytes, 0),
            _ => assert_eq!(r.area, rect(0, 0, 31, 27)),
        }
        assert_eq!(t.picture().bytes(), image);
    }
    let mut f = offer(9, t.now, 31, 27);
    f.damage = rect(5, 3, 1, 1);
    assert_eq!(t.show(f, &image).bytes, image.len());
}

#[test]
fn incomplete_transfer_and_stale_commit_keep_the_old_picture() {
    for fault in 0..8 {
        let mut t = Trial::new(PANEL, 13, &ImageBudget::new(ACCOUNT));
        let old = pixels(8, 4, 42);
        t.show(offer(1, t.now, 8, 4), &old);
        let previous = t.picture();
        let next = offer(2, t.now, 8, 4);
        let request = t.start(next);
        let mut payload = frame_bytes(request, &pixels(8, 4, 77), 32);
        assert_eq!(t.rx.begin(t.scope, next, t.now), Err(Failure::Busy));
        match fault {
            0 | 1 => {
                payload[if fault == 0 { 0 } else { 8 }] ^= 1;
                assert_eq!(t.read(&payload), Err(Failure::WrongTransfer));
            }
            2 => {
                *payload.last_mut().unwrap() = 0;
                assert_eq!(t.read(&payload), Err(Failure::Format));
            }
            3 => {
                payload.pop();
                assert_eq!(t.read(&payload), Ok(Step::Waiting));
                assert_eq!(t.rx.publish(t.scope), Err(Failure::Incomplete));
                assert_eq!(t.rx.turn(t.scope, next.deadline), Err(Failure::Deadline));
            }
            4 => {
                assert_eq!(t.read(&payload), Ok(Step::Complete));
                let mut stale = t.scope;
                stale.connection += 1;
                assert_eq!(t.rx.turn(stale, next.deadline), Err(Failure::Stale));
            }
            _ => {
                assert_eq!(t.read(&payload), Ok(Step::Complete));
                let mut stale = t.scope;
                match fault {
                    5 => stale.channel += 1,
                    6 => stale.grant += 1,
                    _ => stale.target = WINDOW,
                }
                assert_eq!(t.rx.publish(stale), Err(Failure::Stale));
            }
        }
        assert_eq!(previous.bytes(), old);
        drop(previous);
        assert!(
            t.rx.reference(t.scope, EngineInstance::next().unwrap())
                .is_none()
        );
        assert_eq!(t.rx.turn(t.scope, t.now), Err(Failure::Closed));
        assert_eq!(t.rx.begin(t.scope, next, t.now), Err(Failure::Closed));
    }
}

struct Socket(std::os::unix::net::UnixStream);
impl Input for Socket {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(to)
    }
}
fn pair() -> (Socket, std::os::unix::net::UnixStream) {
    let (reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
    reader.set_nonblocking(true).unwrap();
    writer.set_nonblocking(true).unwrap();
    (Socket(reader), writer)
}
#[test]
fn a_quiet_upload_never_prevents_the_other_connection_from_publishing() {
    let all = ImageBudget::new(ACCOUNT);
    for (slow, active) in [(PANEL, WINDOW), (WINDOW, PANEL)] {
        let (src, mut a) = pair();
        let (other, mut b) = pair();
        let mut s = grant(slow);
        s.scope.connection = 10;
        let t = grant(active);
        let mut stalled = Receiver::supplied(src, s, &all, backing, || {}).unwrap();
        let mut live = Receiver::supplied(other, t, &all, backing, || {}).unwrap();
        let now = Instant::now();
        let timeout = offer(1, now, 9, 5);
        let waiting = stalled.begin(s.scope, timeout, now).unwrap();
        a.write_all(&header(waiting)[..9]).unwrap();
        assert_eq!(stalled.turn(s.scope, now), Ok(Step::Progress));
        assert_eq!(stalled.turn(s.scope, now), Ok(Step::Waiting));
        for frame in 1..=8 {
            let mut next = offer(frame, now, 2560, 24);
            if frame > 2 {
                next.damage = rect(100, 3, 21, 18)
            }
            let r = live.begin(t.scope, next, now).unwrap();
            let mut whole = pixels(2560, 24, 42);
            if frame > 2 {
                draw(&mut whole, 2560 * 4, next.damage, frame as u8)
            }
            let packet = frame_bytes(r, &whole, 2560 * 4);
            let mut sent = 0;
            let mut turns = 0;
            loop {
                if sent < packet.len() {
                    let end = (sent + 9501).min(packet.len());
                    match b.write(&packet[sent..end]) {
                        Ok(0) => panic!("closed"),
                        Ok(n) => sent += n,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                        Err(e) => panic!("{e}"),
                    }
                }
                turns += 1;
                assert!(turns < 256);
                if live.turn(t.scope, now).unwrap() == Step::Complete {
                    break;
                }
            }
            assert_eq!(sent, packet.len());
            live.publish(t.scope).unwrap();
            assert_eq!(
                live.reference(t.scope, EngineInstance::next().unwrap())
                    .unwrap()
                    .bytes(),
                whole
            );
        }
        assert_eq!(
            stalled.turn(s.scope, timeout.deadline),
            Err(Failure::Deadline)
        );
        assert!(
            stalled
                .reference(s.scope, EngineInstance::next().unwrap())
                .is_none()
        );
        assert_eq!(live.turn(t.scope, now), Err(Failure::Incomplete));
    }
    assert_eq!(all.used(), 0);
}

#[test]
fn socket_eof_at_a_partial_pixel_invalidates_the_channel() {
    let (input, mut writer) = pair();
    let g = grant(PANEL);
    let mut rx = Receiver::supplied(input, g, &ImageBudget::new(ACCOUNT), backing, || {}).unwrap();
    let now = Instant::now();
    let r = rx.begin(g.scope, offer(1, now, 1, 1), now).unwrap();
    let bytes = frame_bytes(r, &[0, 0, 0, 255], 4);
    writer.write_all(&bytes[..19]).unwrap();
    drop(writer);
    assert_eq!(rx.turn(g.scope, now), Ok(Step::Progress));
    assert_eq!(rx.turn(g.scope, now), Err(Failure::Interrupted));
    assert_eq!(rx.publish(g.scope), Err(Failure::Closed));
    assert!(
        rx.reference(g.scope, EngineInstance::next().unwrap())
            .is_none()
    );
}

#[test]
fn an_engine_reader_keeps_the_charge_and_prevents_destination_reuse() {
    let budget = ImageBudget::new(ACCOUNT);
    let mut t = Trial::new(WINDOW, MAX_TURN, &budget);
    let one = (CAPACITY as u64).next_multiple_of(4096) + 4096;
    assert_eq!(budget.used(), 2 * one + QUEUE);
    let picture = pixels(18, 12, 17);
    t.show(offer(1, t.now, 18, 12), &picture);
    let held = t.picture();
    let clone = held.clone();
    t.show(offer(2, t.now, 18, 12), &pixels(18, 12, 21));
    let third = offer(3, t.now, 18, 12);
    assert_eq!(t.rx.begin(t.scope, third, t.now), Err(Failure::Busy));
    drop(held);
    assert_eq!(t.wakes.load(Ordering::Relaxed), 0);
    assert_eq!(t.rx.begin(t.scope, third, t.now), Err(Failure::Busy));
    assert_eq!(clone.bytes(), picture);
    drop(clone);
    assert_eq!(t.wakes.load(Ordering::Relaxed), 1);
    t.show(third, &pixels(18, 12, 91));
    let last = t.picture();
    drop(t);
    assert_eq!(budget.used(), one);
    assert_eq!(last.bytes(), pixels(18, 12, 91));
    drop(last);
    assert_eq!(budget.used(), 0);
}

#[test]
fn backing_extent_and_parent_budget_must_be_reserved_in_full() {
    let all = ImageBudget::new(ACCOUNT);
    let g = grant(PANEL);
    let needs = (CAPACITY as u64 + 4096) * 2 + QUEUE;
    for (parent, child) in [(needs - 1, needs), (needs, needs - 1)] {
        let total = all.within(parent);
        let limit = total.within(child);
        let (input, _peer) = pair();
        let mut prepared = 0;
        let attempt = Receiver::supplied(
            input,
            g,
            &limit,
            |b| {
                prepared += 1;
                backing(b)
            },
            || {},
        );
        assert!(matches!(attempt, Err(Failure::Budget)));
        assert_eq!(prepared, 0, "a refused pair reached storage");
        assert_eq!((all.used(), total.used(), limit.used()), (0, 0, 0));
    }
    let (input, _peer) = pair();
    let parent = all.within(needs);
    let exact = parent.within(needs);
    let mut receipts = 0;
    let rx = Receiver::supplied(
        input,
        g,
        &exact,
        |b| {
            assert_eq!(
                (all.used(), exact.used()),
                (needs, needs),
                "both destinations must count before the first receipt"
            );
            assert!(parent.within(needs).reserve(1).is_err());
            assert!(exact.reserve(1).is_err());
            receipts += 1;
            backing(b)
        },
        || {},
    )
    .unwrap();
    assert_eq!(receipts, 2);
    drop(rx);
    assert_eq!((all.used(), parent.used(), exact.used()), (0, 0, 0));
    let (input, _peer) = pair();
    let mut calls = 0;
    let result = Receiver::supplied(
        input,
        g,
        &all,
        |buf| {
            calls += 1;
            buf.len() - usize::from(calls == 2)
        },
        || {},
    );
    assert!(matches!(result, Err(Failure::Unbacked)));
    assert_eq!(all.used(), 0);
    let (input, _peer) = pair();
    let mut short = g;
    short.capacity -= 1;
    let mut rx = Receiver::supplied(input, short, &all, backing, || {}).unwrap();
    let now = Instant::now();
    assert_eq!(
        rx.begin(g.scope, offer(1, now, 2560, 24), now),
        Err(Failure::Invalid)
    );
    assert!(
        rx.reference(g.scope, EngineInstance::next().unwrap())
            .is_none()
    );
}

#[test]
fn bad_geometry_or_authority_cannot_consume_input_or_a_frame_number() {
    let mut t = Trial::new(PANEL, 1, &ImageBudget::new(ACCOUNT));
    let good = offer(1, t.now, 16, 8);
    for index in 0..9 {
        let mut bad = good;
        match index {
            0 => bad.layout.size.width = 0,
            1 => bad.layout.size.height = -1,
            2 => bad.layout.stride += 4,
            3 => bad.damage.x = i32::MAX,
            4 => bad.damage.width = 15,
            5 => bad.layout.format = 3,
            6 => bad.damage.height = -1,
            7 => bad.layout.size.width = i32::MAX,
            _ => bad.damage = rect(16, 8, 0, 0),
        }
        assert_eq!(t.rx.begin(t.scope, bad, t.now), Err(Failure::Invalid));
    }
    let mut other = t.scope;
    other.connection += 1;
    assert_eq!(t.rx.begin(other, good, t.now), Err(Failure::Stale));
    assert_eq!(
        t.rx.begin(t.scope, good, good.deadline),
        Err(Failure::Deadline)
    );
    assert_eq!(t.calls.load(Ordering::Relaxed), 0);
    t.show(good, &pixels(16, 8, 23));
    assert_eq!(t.rx.begin(t.scope, good, t.now), Err(Failure::Stale));
    let mut resized = offer(2, t.now, 17, 8);
    resized.damage = rect(0, 0, 16, 8);
    assert_eq!(t.rx.begin(t.scope, resized, t.now), Err(Failure::Invalid));
    let mut opaque = offer(2, t.now, 1, 1);
    opaque.layout.format = 2;
    t.show(opaque, &[33, 52, 4, 0]);
    assert_eq!(t.picture().bytes(), [33, 52, 4, 255]);
}

#[test]
fn an_entire_panel_fits_in_four_bounded_reads_without_an_intermediate_image() {
    for (w, reads) in [(1920, 3), (2560, 4)] {
        let mut t = Trial::new(PANEL, MAX_TURN, &ImageBudget::new(ACCOUNT));
        let expected = pixels(w, 24, 14);
        let r = t.show(offer(1, t.now, w, 24), &expected);
        assert_eq!(r.bytes, expected.len());
        assert_eq!(t.calls.load(Ordering::Relaxed), reads);
        assert_eq!(t.picture().bytes(), expected);
    }
}

#[test]
fn losing_the_display_baseline_during_a_patch_requires_a_full_repaint() {
    for target in [PANEL, WINDOW] {
        let mut t = Trial::new(target, 13, &ImageBudget::new(ACCOUNT));
        let mut image = pixels(12, 7, 0);
        let whole = rect(0, 0, 12, 7);
        let area = rect(2, 2, 2, 2);
        for frame in 1..=3 {
            let mut f = offer(frame, t.now, 12, 7);
            if frame > 1 {
                f.damage = area;
            }
            draw(&mut image, 48, f.damage, frame as u8);
            if frame < 3 {
                t.show(f, &image);
            } else {
                let r = t.start(f);
                assert_eq!(r.area, area);
                let data = frame_bytes(r, &image, 48);
                assert_eq!(t.read(&data[..19]), Ok(Step::Waiting));
                t.rx.invalidate_baseline();
                assert_eq!(t.read(&data[19..]), Ok(Step::Complete));
                let change = t.rx.publish(t.scope).unwrap();
                assert_eq!(change.rect, whole);
                assert_eq!(t.picture().damage(), change);
                assert_eq!(t.picture().bytes(), image);
            }
        }
        let mut next = offer(4, t.now, 12, 7);
        next.damage = area;
        assert_eq!(t.show(next, &image).area, whole);
        assert_eq!(t.picture().damage().rect, area);
        next.layout.frame = 6;
        assert_eq!(t.show(next, &image).area, whole);
        assert_eq!(t.picture().damage().rect, whole);
    }
}

#[test]
fn display_reference_points_into_the_prepared_destination() {
    let (input, mut output) = pair();
    let g = grant(PANEL);
    let mut prepared = Vec::new();
    let budget = ImageBudget::new(ACCOUNT);
    let mut rx = Receiver::supplied(
        input,
        g,
        &budget,
        |buf| {
            prepared.push(buf.as_ptr());
            buf.len()
        },
        || {},
    )
    .unwrap();
    assert_eq!(prepared.len(), 2);
    let now = Instant::now();
    let mut shown = Vec::new();
    for frame in 1..=4 {
        let r = rx.begin(g.scope, offer(frame, now, 7, 4), now).unwrap();
        let mut image = pixels(7, 4, frame as u8);
        output.write_all(&frame_bytes(r, &image, 28)).unwrap();
        while rx.turn(g.scope, now).unwrap() == Step::Progress {}
        rx.publish(g.scope).unwrap();
        let view = rx
            .reference(g.scope, EngineInstance::next().unwrap())
            .unwrap();
        let ptr = view.bytes().as_ptr();
        assert!(prepared.contains(&ptr));
        assert_ne!(ptr, image.as_ptr());
        image.fill(0);
        assert_eq!(view.bytes(), pixels(7, 4, frame as u8));
        shown.push(ptr);
    }
    assert_ne!(shown[0], shown[1]);
    assert_eq!(shown[..2], shown[2..]);
}

#[test]
fn a_complete_frame_survives_a_late_owner_and_publication() {
    for late_receive in [false, true] {
        let (input, mut writer) = pair();
        let g = grant(PANEL);
        let mut rx =
            Receiver::supplied(input, g, &ImageBudget::new(ACCOUNT), backing, || {}).unwrap();
        let now = Instant::now();
        let f = offer(1, now, 32, 18);
        let r = rx.begin(g.scope, f, now).unwrap();
        let image = pixels(32, 18, 31);
        writer.write_all(&frame_bytes(r, &image, 128)).unwrap();
        let after = f.deadline + Duration::from_secs(1);
        assert_eq!(
            rx.turn(g.scope, if late_receive { after } else { now }),
            Ok(Step::Complete)
        );
        assert_eq!(
            rx.turn(g.scope, after + Duration::from_secs(20)),
            Ok(Step::Complete)
        );
        rx.publish(g.scope).unwrap();
        assert_eq!(
            rx.reference(g.scope, EngineInstance::next().unwrap())
                .unwrap()
                .bytes(),
            image
        );
    }
}

#[test]
fn a_late_owner_drains_queued_rows_even_when_a_whole_panel_needs_four_turns() {
    for narrow in [false, true] {
        let mut t = Trial::new(PANEL, MAX_TURN, &ImageBudget::new(ACCOUNT));
        let mut f = offer(1, t.now, 2560, 24);
        let mut image = pixels(2560, 24, 4);
        if narrow {
            t.show(f, &image);
            f.layout.frame = 2;
            f.damage = rect(12, 0, 5, 24);
            draw(&mut image, 10240, f.damage, 5);
            t.show(f, &image);
            f.layout.frame = 3;
            draw(&mut image, 10240, f.damage, 6);
        }
        let req = t.start(f);
        let expected = if narrow { 2 } else { 4 };
        let packet = frame_bytes(req, &image, 10240);
        t.queue.borrow_mut().extend(packet);
        let start = t.calls.load(Ordering::Relaxed);
        for n in 1..=expected {
            let step =
                t.rx.turn(t.scope, f.deadline + Duration::from_secs(1))
                    .unwrap();
            assert_eq!(
                step,
                if n == expected {
                    Step::Complete
                } else {
                    Step::Draining
                }
            );
            assert_eq!(t.calls.load(Ordering::Relaxed), start + n);
        }
        assert!(t.queue.borrow().is_empty());
        t.rx.publish(t.scope).unwrap();
        assert_eq!(t.picture().bytes(), image);
    }
}

#[test]
fn a_short_or_empty_receive_ends_the_overdue_drain() {
    for extra in [0, 1, MAX_TURN - 1] {
        let mut t = Trial::new(PANEL, MAX_TURN, &ImageBudget::new(ACCOUNT));
        let f = offer(1, t.now, 2560, 24);
        let req = t.start(f);
        let packet = frame_bytes(req, &pixels(2560, 24, 4), 10240);
        t.queue.borrow_mut().extend(&packet[..MAX_TURN + extra]);
        assert_eq!(t.rx.turn(t.scope, f.deadline), Ok(Step::Draining));
        assert_eq!(t.queue.borrow().len(), extra);
        // Even a stale clock cannot renew the budget.
        assert_eq!(t.rx.turn(t.scope, t.now), Err(Failure::Deadline));
        assert_eq!(t.rx.turn(t.scope, f.deadline), Err(Failure::Closed));
        assert_eq!(t.calls.load(Ordering::Relaxed), 2);
    }
}

#[test]
fn rollback_keeps_only_the_last_used_image_across_outputs_and_engine_change() {
    let budget = ImageBudget::new(ACCOUNT);
    let mut t = Trial::new(PANEL, MAX_TURN, &budget);
    let original = pixels(23, 4, 11);
    t.show(offer(1, t.now, 23, 4), &original);
    let used = t.picture();
    let old = used.id().engine;
    t.show(offer(2, t.now, 23, 4), &pixels(23, 4, 12));
    // An accepted successor is still waiting. It must not replace frame 1.
    t.rx.close();
    let mut display = t.rx.into_displayed(t.scope, used).unwrap();
    let one = (CAPACITY as u64).next_multiple_of(4096) + 4096;
    assert_eq!(budget.used(), one);
    let output = display.for_output(old).unwrap();
    assert_eq!(output.bytes(), original);
    let next = EngineInstance::next().unwrap();
    assert!(display.for_output(next).is_none());
    assert!(display.handoff(next).is_none());
    assert_eq!(t.wakes.load(Ordering::Relaxed), 0);
    drop(output);
    assert_eq!(t.wakes.load(Ordering::Relaxed), 1);
    let resumed = display.handoff(next).unwrap();
    assert_eq!(resumed.bytes(), original);
    assert_eq!(resumed.id().frame, 1);
    assert_eq!(resumed.damage().since, None);
    assert_eq!(resumed.damage().rect, rect(0, 0, 23, 4));
    drop(display);
    assert_eq!(budget.used(), one);
    drop(resumed);
    assert_eq!(budget.used(), 0);
}

#[test]
fn display_custody_cannot_be_reacquired_from_another_lane() {
    let budget = ImageBudget::new(ACCOUNT);
    let mut a = Trial::new(PANEL, MAX_TURN, &budget);
    let mut b = Trial::new(PANEL, MAX_TURN, &budget);
    for t in [&mut a, &mut b] {
        t.show(offer(1, t.now, 8, 4), &pixels(8, 4, 42));
    }
    let old = a.picture();
    assert!(b.rx.into_displayed(b.scope, old.clone()).is_none());
    let mut stale = a.scope;
    stale.channel += 1;
    assert!(a.rx.into_displayed(stale, old).is_none());
    assert_eq!(budget.used(), 0);
}

#[path = "writer_copies.rs"]
mod writer_copies;

#[path = "copy_slot.rs"]
mod copy_slot;
