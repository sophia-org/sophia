//! One window whose frames meet every fate, copied by damage alone wherever
//! the rules allow it. Each accepted image must be what the client drew.
use super::*;
use crate::{EngineInstance, WindowImageCustody, WindowImages};
use std::os::unix::fs::FileExt;

const FRAMES: usize = 1500;
const SLOT_BYTES: usize = 8192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Fate {
    Accepted,
    /// Accepted, and Engine lets go of it unshown.
    NeverShown,
    Superseded,
    /// Its last changed pixel breaks the format, so the copy ends late.
    Refused,
    /// Refused before a pixel was read.
    Changed,
}

struct Drawn {
    layout: WindowImageLayout,
    pixels: Vec<u8>,
    /// Around all that differs from the frame before.
    damage: Rect,
    fate: Fate,
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % limit
    }
}

fn difference(before: &Drawn, layout: WindowImageLayout, pixels: &[u8]) -> Rect {
    if !alike(before.layout, layout) {
        return rect(0, 0, layout.size.width, layout.size.height);
    }
    let pairs = pixels.chunks(4).zip(before.pixels.chunks(4));
    pairs
        .enumerate()
        .filter(|(_, (new, old))| new != old)
        .map(|(at, _)| at as i32)
        .map(|at| rect(at % layout.size.width, at / layout.size.width, 1, 1))
        .fold(rect(0, 0, 0, 0), union)
}

fn draw(random: &mut Random) -> Vec<Drawn> {
    let mut frames: Vec<Drawn> = Vec::new();
    let mut clean: Vec<u8> = Vec::new();
    let mut now = layout(7, 5, 1);
    for frame in 1..=FRAMES as u64 {
        now.frame = frame;
        if frame == 1 || random.below(15) == 0 {
            let (width, height) = [(7, 5), (8, 5), (5, 7)][random.below(3)];
            now = layout(width, height, 1 + random.below(2) as u32);
            now.frame = frame;
            clean = vec![frame as u8; now.stride as usize * height as usize];
        }
        let size = now.size;
        let (x, y) = (
            random.below(size.width as usize),
            random.below(size.height as usize),
        );
        let (right, bottom) = (
            x + 1 + random.below(size.width as usize - x),
            y + 1 + random.below(size.height as usize - y),
        );
        for row in y..bottom {
            for column in x..right {
                let at = row * now.stride as usize + column * 4;
                clean[at..at + 4].fill(random.below(256) as u8);
            }
        }
        let mut fate = match random.below(12) {
            0 => Fate::NeverShown,
            1 => Fate::Superseded,
            2 => Fate::Refused,
            3 => Fate::Changed,
            _ => Fate::Accepted,
        };
        let mut pixels = clean.clone();
        if fate == Fate::Refused && now.format == 1 {
            let at = (bottom - 1) * now.stride as usize + (right - 1) * 4;
            pixels[at..at + 4].copy_from_slice(&[1, 0, 0, 0]);
        } else if fate == Fate::Refused {
            fate = Fate::Changed;
        }
        let whole = rect(0, 0, size.width, size.height);
        let damage = frames
            .last()
            .map_or(whole, |before| difference(before, now, &pixels));
        frames.push(Drawn {
            layout: now,
            pixels,
            damage,
            fate,
        });
    }
    frames
}

#[test]
fn a_partial_copy_is_the_clients_whole_image_after_any_history() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let frames = draw(&mut random);
    let source = sophia_linux_peer::PixelSource::create(FRAMES * SLOT_BYTES).unwrap();
    let client = std::fs::File::from(source.handle().try_clone_to_owned().unwrap());
    for (at, drawn) in frames.iter().enumerate() {
        let slot = (at * SLOT_BYTES) as u64;
        let word = GENERATION.to_le_bytes();
        client.write_all_at(&word, slot).unwrap();
        let pixels = slot + SLOT_HEADER as u64;
        client.write_all_at(&drawn.pixels, pixels).unwrap();
    }
    let source = Arc::new(source.secure().unwrap());

    let engine = EngineInstance::next().unwrap();
    let images = WindowImages::new(SurfaceId::new(1, 1), || ());
    let mut free: Vec<_> = (0..3)
        .map(|_| images.reserve(160, Box::new(())).ok().unwrap())
        .collect();
    let mut accepted: VecDeque<WindowImageCustody> = VecDeque::new();
    let mut changes = WindowImageChanges::default();
    let mut superseded: Option<Rect> = None;
    let (mut partial, mut whole) = (0, 0);
    for (at, drawn) in frames.iter().enumerate() {
        let next = frames.get(at + 1);
        // Only a newer frame of the same size takes the place of an unread one.
        let fate = match drawn.fate {
            Fate::Superseded if !next.is_some_and(|next| alike(next.layout, drawn.layout)) => {
                Fate::Accepted
            }
            fate => fate,
        };
        let skipped = superseded.is_some();
        let damage = superseded
            .take()
            .map_or(drawn.damage, |older| union(older, drawn.damage));
        if fate == Fate::Superseded {
            superseded = Some(damage);
            continue;
        }
        let storage = free.swap_remove(random.below(free.len()));
        let held = storage.holds();
        let changed = changes.since(held, drawn.layout, damage, skipped);
        if changed.is_some() {
            // Every frame after the held one was accepted, shown and alike.
            let held = held.unwrap().frame as usize - 1;
            for one in &frames[held..at] {
                let shown = matches!(one.fate, Fate::Accepted | Fate::Superseded);
                assert!(shown && alike(one.layout, drawn.layout), "frame {}", at + 1);
            }
            assert!(!skipped, "frame {}", at + 1);
            partial += 1;
        } else {
            whole += 1;
        }
        let wrong = u64::from(fate == Fate::Changed) * 2;
        let copied = WindowImageCopy {
            source: source.clone(),
            slot: at * SLOT_BYTES,
            generation: GENERATION + wrong,
            layout: drawn.layout,
            deadline: far(),
            cancelled: Arc::default(),
            storage,
            changed,
        }
        .run();
        let storage = match copied {
            Ok(storage) => storage,
            Err(failed) => {
                assert!(matches!(fate, Fate::Refused | Fate::Changed), "{fate:?}");
                if fate == Fate::Refused {
                    assert_eq!(failed.cause, WindowImageCopyCause::Format);
                    assert_eq!(failed.storage.holds(), None, "half written");
                }
                changes.missed(drawn.layout.size, damage);
                free.push(failed.storage);
                continue;
            }
        };
        let mut custody = storage.accept(drawn.layout).ok().unwrap();
        let damage = changes.accepted(drawn.layout, damage, skipped);
        let image = custody.reference(engine, damage).unwrap();
        let mut expected = drawn.pixels.clone();
        if drawn.layout.format == 2 {
            expected.chunks_mut(4).for_each(|pixel| pixel[3] = 255);
        }
        assert_eq!(image.bytes(), expected, "frame {}", at + 1);
        drop(image);
        if fate == Fate::NeverShown {
            changes.never_shown();
        }
        accepted.push_back(custody);
        // The newest stays, and sometimes the one before it too.
        while accepted.len() > 1 + random.below(2) {
            let oldest = accepted.pop_front().unwrap();
            free.push(oldest.reclaim().ok().unwrap());
        }
    }
    assert!(partial > 300 && whole > 300, "{partial} and {whole}");
}

#[test]
fn only_an_unbroken_line_of_like_images_allows_a_partial_copy() {
    let small = rect(1, 1, 2, 2);
    let far_off = rect(50, 60, 10, 10);
    let three = || {
        let mut changes = WindowImageChanges::default();
        changes.accepted(frame(1), WHOLE, false);
        changes.accepted(frame(2), far_off, false);
        changes
    };
    let ask = |changes: &WindowImageChanges, held| changes.since(held, frame(9), small, false);

    let changes = three();
    assert_eq!(ask(&changes, Some(frame(2))), Some(small));
    assert_eq!(
        ask(&changes, Some(frame(1))),
        Some(rect(1, 1, 59, 69)),
        "with what frame 2 changed"
    );
    assert_eq!(ask(&changes, None), None, "new or half written");
    assert_eq!(ask(&changes, Some(frame(7))), None, "unknown");
    let held = Some(frame(2));
    assert_eq!(changes.since(held, frame(9), small, true), None, "skipped");
    let opaque = WindowImageLayout {
        format: 2,
        ..frame(9)
    };
    assert_eq!(changes.since(held, opaque, small, false), None);
    let other = layout(80, 100, 1);
    assert_eq!(changes.since(held, other, small, false), None);

    let mut changes = three();
    changes.missed(SIZE, NONE);
    assert_eq!(ask(&changes, held), None, "refused, whatever it changed");
    changes.accepted(frame(4), small, false);
    assert_eq!(ask(&changes, held), None, "still, for storage from before");
    assert_eq!(ask(&changes, Some(frame(4))), Some(small));

    let mut changes = three();
    changes.accepted(frame(4), small, true);
    assert_eq!(ask(&changes, held), None, "superseded before frame 4");
    assert_eq!(ask(&changes, Some(frame(4))), Some(small));

    let mut changes = three();
    changes.never_shown();
    assert_eq!(ask(&changes, held), None);
    changes.accepted(frame(4), small, false);
    assert_eq!(ask(&changes, held), None);
    assert_eq!(ask(&changes, Some(frame(4))), Some(small));

    // Withdrawn. Frames that are accepted, and the report of an older one, do
    // not end the whole copies. A later one that was shown full does.
    let mut changes = three();
    changes.withdrawn(2);
    for accepted in 4..6 {
        assert_eq!(ask(&changes, held), None);
        changes.accepted(frame(accepted), small, false);
        assert_eq!(ask(&changes, Some(frame(accepted))), None, "{accepted}");
    }
    changes.shown_full(1);
    assert_eq!(ask(&changes, Some(frame(5))), None, "an older one");
    changes.withdrawn(4);
    changes.withdrawn(2);
    changes.shown_full(4);
    assert_eq!(ask(&changes, Some(frame(5))), None, "not later than itself");
    changes.shown_full(5);
    assert_eq!(ask(&changes, Some(frame(5))), Some(small));
    changes.withdrawn(4);
    assert_eq!(ask(&changes, Some(frame(5))), Some(small), "a late word");
    changes.withdrawn(6);
    assert_eq!(ask(&changes, Some(frame(5))), None);

    // Another size in between, and back.
    let mut changes = three();
    changes.accepted(WindowImageLayout { frame: 4, ..other }, small, false);
    changes.accepted(frame(5), small, false);
    assert_eq!(ask(&changes, held), None);
}
