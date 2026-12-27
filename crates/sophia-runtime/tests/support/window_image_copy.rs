// The copy of one frame, with a source that follows a script. Every step of
// the contract's order has a source that breaks exactly there.
use super::*;
use sophia_protocol::SurfaceId;
use std::cell::RefCell;
use std::time::Duration;

const GENERATION: u64 = 6;
const SLOT: usize = 8192;
/// The contract's largest unit.
const MIB: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    Generation,
    Copy { offset: usize, length: usize },
}

struct Script<'a> {
    pixels: Vec<u8>,
    steps: RefCell<Vec<Step>>,
    /// Runs after each step, with the number of steps so far.
    after: Box<dyn Fn(usize) + 'a>,
    /// The generation at each look.
    generations: [u64; 2],
}

impl Source for Script<'_> {
    fn length(&self) -> usize {
        SLOT + SLOT_HEADER + self.pixels.len()
    }
    fn generation(&self, offset: usize) -> Option<u64> {
        assert_eq!(offset, SLOT);
        let look = self
            .steps
            .borrow()
            .iter()
            .filter(|step| **step == Step::Generation)
            .count();
        self.did(Step::Generation);
        Some(self.generations[look])
    }
    fn copy(&self, offset: usize, to: &mut [u8]) -> bool {
        let from = offset - SLOT - SLOT_HEADER;
        to.copy_from_slice(&self.pixels[from..from + to.len()]);
        self.did(Step::Copy {
            offset,
            length: to.len(),
        });
        true
    }
}

impl<'a> Script<'a> {
    fn new(pixels: Vec<u8>) -> Self {
        Self {
            pixels,
            steps: RefCell::default(),
            after: Box::new(|_| ()),
            generations: [GENERATION; 2],
        }
    }
    fn did(&self, step: Step) {
        self.steps.borrow_mut().push(step);
        (self.after)(self.steps.borrow().len());
    }
}

fn layout(width: i32, height: i32, format: u32) -> WindowImageLayout {
    WindowImageLayout {
        frame: 1,
        size: Size { width, height },
        stride: width as u32 * 4,
        format,
    }
}

fn far() -> Instant {
    Instant::now() + Duration::from_secs(3600)
}

fn run(
    source: &Script,
    layout: WindowImageLayout,
    to: &mut [u8],
) -> Result<(), WindowImageCopyCause> {
    let cancelled = AtomicBool::new(false);
    Job {
        slot: SLOT,
        generation: GENERATION,
        layout,
        deadline: far(),
        cancelled: &cancelled,
        changed: None,
    }
    .copy(source, to)
}

/// 1024 by 640 and one row: two whole units and one short one.
const WIDE: (i32, i32) = (1024, 641);
const WIDE_BYTES: usize = 1024 * 641 * 4;

#[test]
fn an_image_is_copied_once_in_rising_units_between_two_looks() {
    let source = Script::new(
        (0..WIDE_BYTES)
            .map(|at| {
                if at % 4 == 3 {
                    255
                } else {
                    (at / 4 % 251) as u8
                }
            })
            .collect(),
    );
    // One byte more than the image, which stays as it was.
    let mut to = vec![7; WIDE_BYTES + 1];
    assert_eq!(run(&source, layout(WIDE.0, WIDE.1, 1), &mut to), Ok(()));
    assert!(to[..WIDE_BYTES] == source.pixels[..] && to[WIDE_BYTES] == 7);
    let start = SLOT + SLOT_HEADER;
    assert_eq!(
        *source.steps.borrow(),
        [
            Step::Generation,
            Step::Copy {
                offset: start,
                length: MIB
            },
            Step::Copy {
                offset: start + MIB,
                length: MIB
            },
            Step::Copy {
                offset: start + 2 * MIB,
                length: WIDE_BYTES - 2 * MIB
            },
            Step::Generation,
        ]
    );
}

#[test]
fn a_generation_that_differs_at_either_look_ends_the_frame() {
    for wrong in [0, GENERATION - 2, GENERATION + 1, GENERATION + 2] {
        let mut source = Script::new(vec![0; 16]);
        source.generations = [wrong, GENERATION];
        assert_eq!(
            run(&source, layout(2, 2, 1), &mut [0; 16]),
            Err(WindowImageCopyCause::Generation)
        );
        assert_eq!(
            *source.steps.borrow(),
            [Step::Generation],
            "no pixel was read"
        );
        let mut source = Script::new(vec![0; 16]);
        source.generations = [GENERATION, wrong];
        assert_eq!(
            run(&source, layout(2, 2, 1), &mut [0; 16]),
            Err(WindowImageCopyCause::Generation)
        );
    }
}

#[test]
fn a_colour_above_its_alpha_breaks_format_one_wherever_it_is() {
    assert_eq!(
        run(
            &Script::new([9, 9, 9, 9].repeat(4)),
            layout(2, 2, 1),
            &mut [0; 16]
        ),
        Ok(()),
        "as much is allowed"
    );
    for at in [0, 1, 2, 12, 13, 14] {
        let mut source = Script::new([9, 9, 9, 9].repeat(4));
        source.pixels[at] = 10;
        assert_eq!(
            run(&source, layout(2, 2, 1), &mut [0; 16]),
            Err(WindowImageCopyCause::Format),
            "byte {at}"
        );
    }
    // In the first unit, with good ones after it.
    let mut source = Script::new(vec![0; WIDE_BYTES]);
    source.pixels[0] = 1;
    assert_eq!(
        run(&source, layout(WIDE.0, WIDE.1, 1), &mut vec![0; WIDE_BYTES]),
        Err(WindowImageCopyCause::Format)
    );
}

#[test]
fn pixels_of_another_generation_are_not_called_a_broken_format() {
    let mut source = Script::new([255, 255, 255, 0].repeat(4));
    source.generations = [GENERATION, GENERATION + 1];
    assert_eq!(
        run(&source, layout(2, 2, 1), &mut [0; 16]),
        Err(WindowImageCopyCause::Generation)
    );
}

#[test]
fn format_two_is_opaque_whatever_the_fourth_byte_says() {
    let mut to = [0; 16];
    assert_eq!(
        run(
            &Script::new([200, 100, 50, 3].repeat(4)),
            layout(2, 2, 2),
            &mut to
        ),
        Ok(())
    );
    assert_eq!(to[..], [200, 100, 50, 255].repeat(4)[..]);
}

/// Five steps: a look, three units, a look. After the last unit the second
/// look still comes, because there is no unit to stop before.
#[test]
fn cancellation_and_the_deadline_end_a_copy_at_its_next_check() {
    use WindowImageCopyCause::{Cancelled, Deadline};
    for (at, steps) in [(0, 0), (2, 2), (3, 3), (4, 5), (5, 5)] {
        let cancelled = AtomicBool::new(at == 0);
        let mut source = Script::new(vec![0; WIDE_BYTES]);
        source.after = Box::new(|step| {
            if step == at {
                cancelled.store(true, Ordering::Relaxed);
            }
        });
        let job = Job {
            slot: SLOT,
            generation: GENERATION,
            layout: layout(WIDE.0, WIDE.1, 1),
            deadline: far(),
            cancelled: &cancelled,
            changed: None,
        };
        assert_eq!(
            job.copy(&source, &mut vec![0; WIDE_BYTES]),
            Err(Cancelled),
            "after step {at}"
        );
        assert_eq!(source.steps.borrow().len(), steps, "after step {at}");

        let cancelled = AtomicBool::new(false);
        let deadline = Instant::now()
            + if at == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(400)
            };
        let mut source = Script::new(vec![0; WIDE_BYTES]);
        source.after = Box::new(|step| {
            while step == at && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let job = Job {
            slot: SLOT,
            generation: GENERATION,
            layout: layout(WIDE.0, WIDE.1, 1),
            deadline,
            cancelled: &cancelled,
            changed: None,
        };
        assert_eq!(
            job.copy(&source, &mut vec![0; WIDE_BYTES]),
            Err(Deadline),
            "after step {at}"
        );
        assert!(source.steps.borrow().len() <= steps, "after step {at}");
    }
}

#[test]
fn a_job_outside_its_source_or_storage_reads_nothing() {
    let source = Script::new(vec![0; 16]);
    let cancelled = AtomicBool::new(false);
    let job = |slot, layout| Job {
        slot,
        generation: GENERATION,
        layout,
        deadline: far(),
        cancelled: &cancelled,
        changed: None,
    };
    for (job, room) in [
        (job(SLOT + 8, layout(2, 2, 1)), 16),
        (job(usize::MAX - 8, layout(2, 2, 1)), 16),
        (job(SLOT, layout(2, 3, 1)), 24),
        (job(SLOT, layout(2, 2, 1)), 15),
        (job(SLOT, layout(2, 2, 3)), 16),
        (job(SLOT, layout(0, 2, 1)), 16),
    ] {
        assert_eq!(
            job.copy(&source, &mut vec![0; room]),
            Err(WindowImageCopyCause::Outside)
        );
    }
    assert!(source.steps.borrow().is_empty());
}

const SIZE: Size = Size {
    width: 100,
    height: 80,
};
const WHOLE: Rect = Rect {
    x: 0,
    y: 0,
    width: 100,
    height: 80,
};
const NONE: Rect = Rect {
    x: 40,
    y: 40,
    width: 0,
    height: 0,
};

fn frame(frame: u64) -> WindowImageLayout {
    WindowImageLayout {
        frame,
        ..layout(SIZE.width, SIZE.height, 1)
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

#[test]
fn damage_goes_from_one_accepted_image_to_the_next() {
    let mut changes = WindowImageChanges::default();
    let first = changes.accepted(frame(3), rect(1, 1, 2, 2), false);
    assert_eq!(
        (first.rect, first.since),
        (WHOLE, None),
        "nothing to be relative to"
    );
    let next = changes.accepted(frame(5), rect(1, 1, 2, 2), false);
    assert_eq!((next.rect, next.since), (rect(1, 1, 2, 2), Some(3)));
    let same = changes.accepted(frame(6), NONE, false);
    assert_eq!(
        (same.rect.is_empty(), same.since),
        (true, Some(5)),
        "nothing changed"
    );
}

#[test]
fn what_was_missed_is_added_once() {
    let mut changes = WindowImageChanges::default();
    changes.accepted(frame(1), WHOLE, false);
    changes.missed(SIZE, rect(10, 20, 5, 5));
    changes.missed(SIZE, NONE);
    changes.missed(SIZE, rect(60, 10, 10, 10));
    assert_eq!(
        changes.accepted(frame(5), rect(30, 70, 1, 10), false).rect,
        rect(10, 10, 60, 70)
    );
    assert_eq!(
        changes.accepted(frame(6), rect(2, 2, 1, 1), false).rect,
        rect(2, 2, 1, 1),
        "and not again"
    );
    changes.missed(SIZE, rect(10, 20, 5, 5));
    assert_eq!(
        changes.accepted(frame(8), NONE, false).rect,
        rect(10, 20, 5, 5),
        "an empty one takes nothing away"
    );
}

#[test]
fn a_missed_image_of_another_size_makes_the_whole_image_new() {
    let other = Size {
        width: 100,
        height: 79,
    };
    for order in [vec![other], vec![other, SIZE], vec![SIZE, other]] {
        let mut changes = WindowImageChanges::default();
        changes.accepted(frame(1), WHOLE, false);
        for size in &order {
            changes.missed(*size, rect(0, 0, 1, 1));
        }
        let damage = changes.accepted(frame(9), rect(5, 5, 1, 1), false);
        assert_eq!((damage.rect, damage.since), (WHOLE, Some(1)), "{order:?}");
    }
}

/// The real source, where there is one.
#[cfg(target_os = "linux")]
#[test]
fn a_frame_goes_from_a_clients_memory_to_an_accepted_image() {
    let source = sophia_linux_peer::PixelSource::create(2 * 8192).unwrap();
    let client = std::fs::File::from(source.handle().try_clone_to_owned().unwrap());
    use std::os::unix::fs::FileExt;
    client
        .write_all_at(&GENERATION.to_le_bytes(), 8192)
        .unwrap();
    client
        .write_all_at(&[1, 2, 3, 4].repeat(4), 8192 + 4096)
        .unwrap();
    let source = Arc::new(source.secure().unwrap());
    let images = crate::WindowImages::new(SurfaceId::new(1, 1), || ());
    let job = |generation| WindowImageCopy {
        source: source.clone(),
        slot: 8192,
        generation,
        layout: layout(2, 2, 1),
        deadline: far(),
        cancelled: Arc::default(),
        storage: images.reserve(16, Box::new(())).ok().unwrap(),
        changed: None,
    };
    let failed = job(GENERATION + 2).run().err().unwrap();
    assert_eq!(
        (failed.cause, images.outstanding()),
        (WindowImageCopyCause::Generation, 1),
        "with its storage"
    );
    drop(failed);
    let mut image = job(GENERATION)
        .run()
        .ok()
        .unwrap()
        .accept(layout(2, 2, 1))
        .ok()
        .unwrap();
    let damage = WindowImageDamage {
        rect: rect(0, 0, 2, 2),
        since: None,
    };
    let reader = image
        .reference(crate::EngineInstance::next().unwrap(), damage)
        .unwrap();
    assert_eq!(reader.bytes(), [1, 2, 3, 4].repeat(4));
    assert_eq!(
        reader.bytes().as_ptr() as usize % 4096,
        0,
        "it starts on a page"
    );
}

#[test]
fn a_partial_copy_reads_the_changed_rows_and_leaves_the_rest() {
    // Rows of 20 bytes, so that every second one starts between two multiples
    // of eight. Such a run starts one pixel early.
    let start = SLOT + SLOT_HEADER;
    for (changed, runs) in [
        (rect(1, 1, 2, 3), vec![(24, 8), (40, 12), (64, 8)]),
        (rect(4, 3, 1, 1), vec![(72, 8)]),
        (rect(0, 1, 5, 2), vec![(16, 44)]),
        (NONE, vec![]),
    ] {
        let source = Script::new(vec![9; 80]);
        let mut to = [7; 80];
        let cancelled = AtomicBool::new(false);
        let job = Job {
            slot: SLOT,
            generation: GENERATION,
            layout: layout(5, 4, 1),
            deadline: far(),
            cancelled: &cancelled,
            changed: Some(changed),
        };
        assert_eq!(job.copy(&source, &mut to), Ok(()));
        let mut expected = [7; 80];
        let mut steps = vec![Step::Generation];
        for (at, length) in runs {
            expected[at..at + length].fill(9);
            steps.push(Step::Copy {
                offset: start + at,
                length,
            });
        }
        steps.push(Step::Generation);
        assert_eq!(*source.steps.borrow(), steps, "{changed:?}");
        assert_eq!(to, expected, "{changed:?}");
    }
}

/// Rows count together: 1 MiB is the most between two looks, also when no row
/// is that long.
#[test]
fn many_short_rows_stop_at_the_same_checks_as_a_whole_image() {
    let cancelled = AtomicBool::new(false);
    let mut source = Script::new(vec![0; WIDE_BYTES]);
    source.after = Box::new(|step| {
        if step == 2 {
            cancelled.store(true, Ordering::Relaxed);
        }
    });
    let job = Job {
        slot: SLOT,
        generation: GENERATION,
        layout: layout(WIDE.0, WIDE.1, 1),
        deadline: far(),
        cancelled: &cancelled,
        changed: Some(rect(0, 0, 1022, 641)),
    };
    let stopped = job.copy(&source, &mut vec![0; WIDE_BYTES]);
    assert_eq!(stopped, Err(WindowImageCopyCause::Cancelled));
    assert_eq!(source.steps.borrow().len(), 1 + MIB / (1022 * 4));
}

#[cfg(target_os = "linux")]
#[path = "window_image_partial_copy.rs"]
mod partial;
