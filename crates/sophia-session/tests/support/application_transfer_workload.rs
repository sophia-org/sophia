//! Ordered playback of tools/probes/t466/check.c. The fixture selects unread
//! offers before requesting bytes. Session does not implement that queue here.
use super::*;

const PATCH: Rect = Rect {
    x: 0,
    y: 0,
    width: 64,
    height: 64,
};

#[derive(Clone, Copy, PartialEq)]
enum Workload {
    Idle,
    Fresh,
    Small,
    Fifo,
    Replace,
}

// Independent of both the source slots and the received damage rectangle.
// As in check.c, serial sets the shade and pixels outside a small update stay black.
fn correct(image: &[u8], size: Size, frame: u64, small: bool) -> bool {
    let width = size.width as usize;
    if image.len() != width * size.height as usize * 4 {
        return false;
    }
    let shade = (frame & 127) as u8;
    let black = [0, 0, 0, 255].repeat(width);
    let mut top = [shade, shade, shade, 255].repeat(width);
    if small {
        top[64 * 4..].copy_from_slice(&black[64 * 4..]);
    }
    image
        .chunks_exact(width * 4)
        .enumerate()
        .all(|(y, row)| row == if small && y >= 64 { &black } else { &top })
}

fn trial(width: u32, height: u32, case: Workload) {
    use Workload::*;
    let (label, batches, expected): (&str, &[usize], &[u64]) = match case {
        Idle => ("idle", &[1], &[1]),
        Fresh => ("fresh", &[1; 5], &[1, 2, 3, 4, 5]),
        Small => ("small", &[1; 5], &[1, 2, 3, 4, 5]),
        Fifo => (
            "over-fifo",
            &[3, 2, 2, 2, 2],
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        ),
        Replace => ("over-replace", &[3, 2, 2, 2, 2], &[1, 3, 5, 7, 9, 11]),
    };
    let (mut owner, mut app) = Owner::connect(&format!("work-{width}-{height}-{label}"));
    assert!(owner.files.configure(ID, app.window, (width, height), 120));
    owner.exchange(None, || app.configure());
    let mut lane = owner.bind(&app);
    let size = Size {
        width: width as i32,
        height: height as i32,
    };
    let whole = Rect {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    };
    let stride = width as usize;
    let count = stride * height as usize;
    let mut slots = [(); 3].map(|_| vec![[0u8, 0, 0, 255]; count]);
    let mut target = vec![0x55; count * 4];
    let small = case == Small;
    let (mut sent, mut skipped, mut turns, mut requested) = (0u64, 0, 0, 0);
    let mut shown = Vec::new();
    let now = Instant::now();
    for &batch in batches {
        let mut waiting = Vec::new();
        for slot in &mut slots[..batch] {
            sent += 1;
            let shade = (sent % 128) as u8;
            let pixel = [shade, shade, shade, 255];
            if small {
                for row in slot.chunks_exact_mut(stride).take(64) {
                    row[..64].fill(pixel);
                }
            } else {
                slot.fill(pixel);
            }
            // Never replace the first answer. Both overload cases redraw in full.
            if case == Replace && waiting.len() > usize::from(shown.is_empty()) {
                waiting.pop();
                skipped += 1;
            }
            waiting.push((sent, slot.as_flattened()));
        }
        for (frame, source) in waiting {
            // Keep the old reader through the replacement draw as in check.c.
            let previous = owner.queue.current(lane.surface).cloned();
            let mut update = offer(frame, now);
            update.layout.size = size;
            update.layout.stride = width * 4;
            update.damage = if small && frame > 1 { PATCH } else { whole };
            let request = owner
                .transfer_begin(app.window, lane.serial, update, now)
                .unwrap();
            assert_eq!(request.frame, frame);
            // The second destination needs its own whole baseline.
            assert_eq!(request.area, if small && frame > 2 { PATCH } else { whole });
            let packed;
            let payload = if request.area == PATCH {
                packed = source
                    .chunks_exact(stride * 4)
                    .take(64)
                    .flat_map(|row| &row[..64 * 4])
                    .copied()
                    .collect::<Vec<_>>();
                packed.as_slice()
            } else {
                source
            };
            requested += request.bytes;
            turns += lane.receive(&mut owner, request, payload, now);
            let damage = lane.present(&mut owner, frame, source).unwrap_or(whole);
            assert_eq!(damage, update.damage);
            let held = owner.queue.current(lane.surface).unwrap();
            let image = held.bytes();
            assert!(correct(image, size, frame, small));
            for y in damage.y..damage.y + damage.height {
                let start = (y as usize * stride + damage.x as usize) * 4;
                let range = start..start + damage.width as usize * 4;
                target[range.clone()].copy_from_slice(&image[range]);
            }
            assert!(correct(&target, size, frame, small));
            if frame == 1 {
                let last = target.last_mut().unwrap();
                *last ^= 1;
                assert!(!correct(&target, size, frame, small));
                *target.last_mut().unwrap() ^= 1;
            }
            if let Some(&last) = shown.last() {
                let old = previous.unwrap();
                assert_eq!(old.id().frame, last);
                assert!(correct(old.bytes(), size, last, small));
            }
            shown.push(frame);
        }
        assert!(owner.queue.use_next(lane.surface, true).is_none());
    }
    assert_eq!(shown, expected);
    assert_eq!(sent as usize, shown.len() + skipped);
    assert_eq!(
        requested,
        if small {
            2 * count * 4 + 3 * 64 * 64 * 4
        } else {
            shown.len() * count * 4
        }
    );
    eprintln!(
        "{width}x{height} transfer {label} offers={sent} read={} superseded={skipped} requested={requested} framing={} turns={turns}",
        shown.len(),
        shown.len() * 16
    );
}

fn playback(width: u32, height: u32) {
    use Workload::*;
    for case in [Idle, Fresh, Small, Fifo, Replace] {
        trial(width, height, case);
    }
}

#[test]
fn window_workloads_keep_the_expected_pixels_and_order() {
    playback(129, 93);
}

#[test]
#[ignore = "t466 software playback at three reference sizes, no timing"]
fn ordered_window_transfers_match_the_reference_pixels() {
    for (width, height) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
        playback(width, height);
    }
}
