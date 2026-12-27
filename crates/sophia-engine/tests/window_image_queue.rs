//! An accepted window image between Session's storage and Engine's frames
//! (t469). The names are those of the contract's table "State tests for
//! Engine's references" where a test covers this part of the row. The numbers
//! are the constraints of "Handing the accepted image to Engine".
use sophia_engine::{WindowImageQueue, WindowImageWithdrawal};
use sophia_protocol::{Rect, Size, SurfaceId};
use sophia_runtime::{
    EngineInstance, MAX_WINDOW_IMAGES, WindowImageCustody, WindowImageDamage, WindowImageId,
    WindowImageLayout, WindowImageRef, WindowImageStorage, WindowImages,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const WINDOW: SurfaceId = SurfaceId::new(1, 1);
const OTHER: SurfaceId = SurfaceId::new(2, 1);
const SPOT: Rect = Rect {
    x: 1,
    y: 0,
    width: 1,
    height: 1,
};
const FULL: Option<Rect> = None;

struct Charge(Arc<AtomicUsize>);

impl Drop for Charge {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Session's side of one window.
struct Side {
    images: WindowImages,
    charged: Arc<AtomicUsize>,
    released: Arc<AtomicUsize>,
    engine: EngineInstance,
    last: Option<u64>,
}

impl Side {
    fn new(window: SurfaceId, engine: EngineInstance) -> Self {
        let released = Arc::new(AtomicUsize::new(0));
        let count = released.clone();
        Self {
            images: WindowImages::new(window, move || {
                count.fetch_add(1, Ordering::SeqCst);
            }),
            charged: Arc::default(),
            released,
            engine,
            last: None,
        }
    }

    fn reserve(&self) -> Option<WindowImageStorage> {
        self.charged.fetch_add(1, Ordering::SeqCst);
        let charge = Box::new(Charge(self.charged.clone()));
        self.images.reserve(16, charge).ok()
    }

    fn accept_in(
        &mut self,
        mut storage: WindowImageStorage,
        frame: u64,
    ) -> (WindowImageCustody, WindowImageRef) {
        storage.bytes_mut().fill(u8::try_from(frame).unwrap());
        let mut custody = storage.accept(layout(frame, 2, 2)).ok().unwrap();
        let damage = WindowImageDamage {
            rect: SPOT,
            since: self.last.replace(frame),
        };
        let image = custody.reference(self.engine, damage).unwrap();
        (custody, image)
    }

    fn accept(&mut self, frame: u64) -> (WindowImageCustody, WindowImageRef) {
        let storage = self.reserve().unwrap();
        self.accept_in(storage, frame)
    }

    /// Accepts a frame and hands it in.
    fn hand(
        &mut self,
        queue: &mut WindowImageQueue,
        frame: u64,
    ) -> (WindowImageCustody, WindowImageId) {
        let (custody, image) = self.accept(frame);
        let id = image.id();
        queue.accept(image).unwrap();
        (custody, id)
    }

    fn counts(&self) -> (usize, usize, usize) {
        let at = |count: &AtomicUsize| count.load(Ordering::SeqCst);
        (
            self.images.outstanding(),
            at(&self.charged),
            at(&self.released),
        )
    }
}

fn layout(frame: u64, width: i32, height: i32) -> WindowImageLayout {
    WindowImageLayout {
        frame,
        size: Size { width, height },
        stride: u32::try_from(width).unwrap_or(0).wrapping_mul(4),
        format: 1,
    }
}

fn scene() -> (WindowImageQueue, Side) {
    let engine = EngineInstance::next().unwrap();
    let mut queue = WindowImageQueue::new(engine);
    queue.open(WINDOW);
    (queue, Side::new(WINDOW, engine))
}

/// Uses the next image and shows it: its frame and its damage.
fn draw(queue: &mut WindowImageQueue) -> Option<(u64, Option<Rect>)> {
    let used = queue.use_next(WINDOW, true)?;
    let shown = queue.shown(used.image.id()).unwrap();
    assert_eq!(shown.full_damage, used.damage.is_none());
    Some((used.image.id().frame, used.damage))
}

// 1
#[test]
fn a_reference_names_one_image() {
    let (_, mut side) = scene();
    let (first, one) = side.accept(1);
    let (_second, two) = side.accept(2);
    assert_eq!(
        one.id(),
        WindowImageId {
            engine: side.engine,
            window: WINDOW,
            frame: 1,
            generation: first.generation(),
        }
    );
    assert_eq!((two.id().frame, two.id().window), (2, WINDOW));
    assert_ne!(one.id().generation, two.id().generation);
    assert_eq!((one.layout(), one.damage().since), (layout(1, 2, 2), None));
    assert_eq!(
        (two.layout(), two.damage().since),
        (layout(2, 2, 2), Some(1))
    );
    assert_eq!(two.damage().rect, SPOT);
    assert_eq!(two.clone().id(), two.id());
}

// 2
#[test]
fn a_reader_gets_the_image_and_nothing_behind_it() {
    let (_, mut side) = scene();
    let (custody, large) = side.accept(7);
    assert_eq!(large.bytes(), [7; 16]);
    drop(large);
    let mut storage = custody.reclaim().ok().unwrap();
    storage.bytes_mut()[..4].fill(8);
    let mut small = storage.accept(layout(8, 1, 1)).ok().unwrap();
    let damage = WindowImageDamage {
        rect: SPOT,
        since: None,
    };
    assert_eq!(
        small.reference(side.engine, damage).unwrap().bytes(),
        [8; 4]
    );
}

#[test]
fn a_layout_that_is_not_the_contracts_is_refused_with_its_storage() {
    let good = layout(1, 2, 2);
    for (name, layout, taken) in [
        ("good", good, true),
        ("opaque", WindowImageLayout { format: 2, ..good }, true),
        ("too large", layout(1, 2, 3), false),
        ("no width", layout(1, 0, 2), false),
        ("no height", layout(1, 2, 0), false),
        ("negative", layout(1, -1, 2), false),
        ("wraps", layout(1, i32::MAX, i32::MAX), false),
        ("stride", WindowImageLayout { stride: 4, ..good }, false),
        ("format 0", WindowImageLayout { format: 0, ..good }, false),
        ("format 3", WindowImageLayout { format: 3, ..good }, false),
        ("frame 0", WindowImageLayout { frame: 0, ..good }, false),
    ] {
        let (_, side) = scene();
        let result = side.reserve().unwrap().accept(layout);
        assert_eq!(result.is_ok(), taken, "{name}");
        assert_eq!(side.counts(), (1, 1, 0), "{name}");
        drop(result);
        assert_eq!(side.counts(), (0, 0, 0), "{name}");
    }
}

// 3
#[test]
fn reuse_waits_for_last_reader() {
    let (mut queue, mut side) = scene();
    let (custody, _) = side.hand(&mut queue, 1);
    let held_frame = queue.use_next(WINDOW, true).unwrap().image;
    queue.shown(held_frame.id()).unwrap();
    let (_next, _) = side.hand(&mut queue, 2);
    assert_eq!(draw(&mut queue), Some((2, Some(SPOT))));
    // Its successor is on screen, and a frame still reads it.
    let custody = custody.reclaim().err().expect("a frame still reads it");
    assert_eq!(held_frame.bytes(), [1; 16]);
    assert_eq!(side.counts().2, 0);
    drop(held_frame);
    assert_eq!(side.counts().2, 1);
    assert!(custody.reclaim().is_ok());
}

// 4
#[test]
fn reused_storage_has_new_generation() {
    let (mut queue, mut side) = scene();
    let (custody, old) = side.hand(&mut queue, 1);
    assert_eq!(queue.withdraw(old), WindowImageWithdrawal::Withdrawn);
    let storage = custody.reclaim().ok().unwrap();
    let (custody, image) = side.accept_in(storage, 2);
    assert_ne!(image.id().generation, old.generation);
    assert_eq!(image.bytes(), [2; 16]);
    queue.accept(image).unwrap();
    // What is late or repeated names the old image and frees nothing.
    assert_eq!(queue.withdraw(old), WindowImageWithdrawal::Unknown);
    assert_eq!(queue.shown(old), None);
    assert!(custody.reclaim().is_err());
    assert_eq!(draw(&mut queue).unwrap().0, 2);
}

// 4
#[test]
fn a_reference_is_released_once_after_its_last_clone() {
    let (_, mut side) = scene();
    let (custody, image) = side.accept(1);
    let clones = [image.clone(), image.clone(), image];
    for (left, clone) in clones.into_iter().enumerate().rev() {
        assert_eq!(side.counts().2, 0, "{left}");
        drop(clone);
    }
    assert_eq!(side.counts().2, 1);
    drop(custody);
    assert_eq!(side.counts(), (0, 0, 1));
}

// 4, 7
#[test]
fn a_last_drop_on_a_renderer_thread_releases_once_and_needs_no_queue() {
    let engine = EngineInstance::next().unwrap();
    let mut queue = WindowImageQueue::new(engine);
    queue.open(WINDOW);
    let (tell, told) = std::sync::mpsc::channel();
    let images = WindowImages::new(WINDOW, move || {
        tell.send(std::thread::current().id()).unwrap();
    });
    let storage = images.reserve(16, Box::new(())).ok().unwrap();
    let mut custody = storage.accept(layout(1, 2, 2)).ok().unwrap();
    let damage = WindowImageDamage {
        rect: SPOT,
        since: None,
    };
    queue
        .accept(custody.reference(engine, damage).unwrap())
        .unwrap();
    let frame = queue.use_next(WINDOW, true).unwrap().image;
    queue.close(WINDOW);
    let owner = &mut queue;
    let renderer = std::thread::spawn(move || {
        drop(frame);
        std::thread::current().id()
    });
    // The owner holds the queue all the while and hears of it.
    let on = told
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    // The hold went before the call: the thread need not have ended.
    assert!(custody.reclaim().is_ok());
    assert_eq!(
        owner.use_next(WINDOW, true).map(|used| used.image.id()),
        None
    );
    assert_eq!(renderer.join().unwrap(), on);
    drop(images);
    assert!(told.recv().is_err(), "once");
}

// 5, 8
#[test]
fn close_during_read_keeps_bytes_and_charge() {
    let (mut queue, mut side) = scene();
    let (used, _) = side.hand(&mut queue, 1);
    let (waiting, waiting_id) = side.hand(&mut queue, 2);
    let frame = queue.use_next(WINDOW, true).unwrap().image;
    queue.close(WINDOW);
    drop((used, waiting));
    assert_eq!(
        side.counts(),
        (1, 1, 1),
        "only the image that is read is left"
    );
    assert_eq!(frame.bytes(), [1; 16]);
    // Nothing is used, reported or taken in any more.
    assert!(queue.use_next(WINDOW, true).is_none() && queue.current(WINDOW).is_none());
    assert_eq!(queue.shown(frame.id()), None);
    assert_eq!(queue.withdraw(waiting_id), WindowImageWithdrawal::Unknown);
    let (_late, late) = side.accept(3);
    assert!(queue.accept(late).is_err());
    drop(frame);
    assert_eq!(side.counts().1, 1, "the late one alone");
}

// 5, 9
#[test]
fn a_used_image_of_a_window_that_was_hidden_waits_for_shown() {
    let (mut queue, mut side) = scene();
    let (first, id) = side.hand(&mut queue, 1);
    let (second, _) = side.hand(&mut queue, 2);
    drop(queue.use_next(WINDOW, true).unwrap());
    for may_be_shown in [false, true, false] {
        assert!(queue.use_next(WINDOW, may_be_shown).is_none());
        assert_eq!(queue.current(WINDOW).unwrap().id(), id);
    }
    let first = first.reclaim().err().unwrap();
    queue.shown(id).unwrap();
    assert_eq!(draw(&mut queue), Some((2, Some(SPOT))));
    assert!(first.reclaim().is_ok());
    drop(second);

    // The same, closed in place of shown.
    let (mut queue, mut side) = scene();
    let (first, _) = side.hand(&mut queue, 1);
    let (second, _) = side.hand(&mut queue, 2);
    drop(queue.use_next(WINDOW, true).unwrap());
    queue.close(WINDOW);
    assert!(first.reclaim().is_ok() && second.reclaim().is_ok());
    assert_eq!(side.counts(), (0, 0, 2));
}

// 6
#[test]
fn a_next_engine_gets_an_image_when_the_old_one_reads_no_more() {
    let (mut queue, mut side) = scene();
    let (mut custody, old) = side.hand(&mut queue, 1);
    let frame = queue.use_next(WINDOW, true).unwrap().image;
    queue.shown(old).unwrap();
    drop(queue);
    let next = EngineInstance::next().unwrap();
    let damage = WindowImageDamage {
        rect: SPOT,
        since: None,
    };
    assert!(
        custody.reference(next, damage).is_none(),
        "a frame of the old Engine is left"
    );
    drop(frame);
    let image = custody.reference(next, damage).unwrap();
    assert!(custody.reference(next, damage).is_none(), "one at a time");
    let id = image.id();
    assert_eq!((id.frame, id.generation), (old.frame, old.generation));

    let mut queue = WindowImageQueue::new(next);
    queue.open(WINDOW);
    queue.accept(image).unwrap();
    // old_engine_answer_is_ignored
    assert_eq!(queue.withdraw(old), WindowImageWithdrawal::Unknown);
    assert_eq!(draw(&mut queue), Some((1, FULL)));
    assert_eq!(queue.shown(old), None);
    // Told from a frame that this Engine never showed.
    side.engine = next;
    side.last = Some(2);
    let (_c, _) = side.hand(&mut queue, 3);
    let (_d, _) = side.hand(&mut queue, 4);
    assert_eq!(draw(&mut queue), Some((3, FULL)));
    assert_eq!(draw(&mut queue), Some((4, Some(SPOT))));
}

// 6
#[test]
fn an_image_for_another_engine_is_not_taken() {
    let (mut queue, mut side) = scene();
    side.engine = EngineInstance::next().unwrap();
    let (_custody, image) = side.accept(1);
    let image = queue.accept(image).unwrap_err();
    assert_eq!(image.id().engine, side.engine);
}

// 7
#[test]
fn references_stay_bounded() {
    let (mut queue, mut side) = scene();
    assert_eq!(MAX_WINDOW_IMAGES, 4);
    // On screen, held by a frame, its ring long gone.
    let (custody, _) = side.hand(&mut queue, 1);
    let frame = queue.use_next(WINDOW, true).unwrap().image;
    drop(custody);
    let unused = [side.reserve().unwrap(), side.reserve().unwrap()];
    assert!(side.images.room_for(1) && !side.images.room_for(2));
    let last = side.reserve().unwrap();
    assert!(side.reserve().is_none());
    // The refused charge was given back.
    assert_eq!(side.counts(), (4, 4, 0));
    drop(unused);
    assert!(side.images.room_for(2) && !side.images.room_for(3));
    assert!(!side.images.room_for(usize::MAX));
    queue.close(WINDOW);
    assert_eq!(side.counts(), (2, 2, 0), "the frame still reads");
    drop((frame, last));
    assert_eq!(side.counts(), (0, 0, 1));
}

// 7
#[test]
fn held_image_blocks_only_its_window() {
    let (mut queue, mut side) = scene();
    queue.open(OTHER);
    let mut other = Side::new(OTHER, side.engine);
    let mut held = Vec::new();
    for frame in 1..=4 {
        held.push(side.hand(&mut queue, frame).0);
    }
    let _frame = queue.use_next(WINDOW, true).unwrap();
    assert!(side.reserve().is_none() && queue.use_next(WINDOW, true).is_none());
    for frame in 1..=20 {
        let (custody, id) = other.hand(&mut queue, frame);
        let used = queue.use_next(OTHER, true).unwrap();
        assert_eq!(queue.shown(id).unwrap().image, used.image.id());
        drop(custody);
    }
    assert_eq!(other.counts(), (1, 1, 19));
}

// 9
#[test]
fn locked_engine_uses_no_waiting_image() {
    let (mut queue, mut side) = scene();
    let (custody, id) = side.hand(&mut queue, 1);
    assert!(queue.use_next(WINDOW, false).is_none());
    assert!(queue.current(WINDOW).is_none());
    assert_eq!(queue.withdraw(id), WindowImageWithdrawal::Withdrawn);
    assert!(custody.reclaim().is_ok());
}

// 11
#[test]
fn withdraw_before_use_returns_storage() {
    let (mut queue, mut side) = scene();
    let (custody, id) = side.hand(&mut queue, 1);
    assert_eq!(queue.withdraw(id), WindowImageWithdrawal::Withdrawn);
    assert_eq!(side.counts(), (1, 1, 1));
    assert!(custody.reclaim().is_ok());
    assert!(queue.use_next(WINDOW, true).is_none());
    assert_eq!(queue.withdraw(id), WindowImageWithdrawal::Unknown);
}

// 11. No renderer is asked: the frame is still held when the answer is there.
#[test]
fn use_before_withdraw_keeps_image() {
    let (mut queue, mut side) = scene();
    let (custody, id) = side.hand(&mut queue, 1);
    let frame = queue.use_next(WINDOW, true).unwrap().image;
    assert_eq!(queue.withdraw(id), WindowImageWithdrawal::Used);
    assert_eq!(queue.current(WINDOW).unwrap().id(), id);
    drop(frame);
    assert!(custody.reclaim().is_err(), "the window still shows it");
    assert!(queue.shown(id).is_some());
    assert_eq!(queue.withdraw(id), WindowImageWithdrawal::Used);
}

// 5, 10
#[test]
fn grant_end_keeps_only_a_used_image() {
    let (mut queue, mut side) = scene();
    let (_one, one) = side.hand(&mut queue, 1);
    let (_two, two) = side.hand(&mut queue, 2);
    let (_three, three) = side.hand(&mut queue, 3);
    drop(queue.use_next(WINDOW, true).unwrap());
    assert_eq!(queue.end_grant(WINDOW), [two, three]);
    assert_eq!(queue.end_grant(WINDOW), []);
    assert_eq!(queue.withdraw(two), WindowImageWithdrawal::Unknown);
    assert!(queue.shown(one).is_some());
    assert!(queue.use_next(WINDOW, true).is_none());
    assert_eq!(queue.current(WINDOW).unwrap().id(), one);
    let (_late, late) = side.accept(4);
    assert!(queue.accept(late).is_err());
    queue.close(WINDOW);
    assert!(queue.current(WINDOW).is_none());
}

#[test]
fn images_are_used_in_the_order_of_their_frames() {
    let (mut queue, mut side) = scene();
    let (_two, _) = side.hand(&mut queue, 2);
    for frame in [1, 2] {
        let (_custody, image) = side.accept(frame);
        assert!(queue.accept(image).is_err(), "{frame}");
    }
    let (_three, _) = side.hand(&mut queue, 3);
    queue.open(WINDOW);
    assert_eq!(
        draw(&mut queue).unwrap().0,
        2,
        "opened twice is opened once"
    );
    assert_eq!(draw(&mut queue).unwrap().0, 3);
}

/// For each way to withdraw some of four images, before or between uses: the
/// first shown is full, and so is each one behind a gap, and no other.
#[test]
fn an_image_behind_a_withdrawn_one_has_full_damage() {
    for shown_first in [false, true] {
        for gone in 0..16u32 {
            let (mut queue, mut side) = scene();
            let mut custodies = Vec::new();
            if shown_first {
                custodies.push(side.hand(&mut queue, 1).0);
                assert_eq!(draw(&mut queue), Some((1, FULL)));
                custodies.clear();
            }
            let mut before = shown_first.then_some(1);
            let ids: Vec<_> = (2..=4)
                .map(|frame| {
                    let (custody, id) = side.hand(&mut queue, frame);
                    custodies.push(custody);
                    id
                })
                .collect();
            for id in ids
                .iter()
                .rev()
                .filter(|id| gone >> (id.frame - 2) & 1 == 1)
            {
                assert_eq!(queue.withdraw(*id), WindowImageWithdrawal::Withdrawn);
            }
            for id in ids.iter().filter(|id| gone >> (id.frame - 2) & 1 == 0) {
                let expected = (before == Some(id.frame - 1)).then_some(SPOT);
                assert_eq!(
                    draw(&mut queue),
                    Some((id.frame, expected)),
                    "{shown_first} {gone:04b}"
                );
                before = Some(id.frame);
            }
            custodies.clear();
            // One that is accepted only after the gap.
            let (_late, _) = side.hand(&mut queue, 5);
            let expected = (before == Some(4)).then_some(SPOT);
            assert_eq!(
                draw(&mut queue),
                Some((5, expected)),
                "{shown_first} {gone:04b}"
            );
        }
    }
}

#[test]
fn an_image_of_another_size_has_full_damage() {
    let (mut queue, mut side) = scene();
    let (_one, _) = side.hand(&mut queue, 1);
    draw(&mut queue).unwrap();
    let mut custody = side
        .reserve()
        .unwrap()
        .accept(layout(2, 1, 1))
        .ok()
        .unwrap();
    let damage = WindowImageDamage {
        rect: SPOT,
        since: Some(1),
    };
    queue
        .accept(custody.reference(side.engine, damage).unwrap())
        .unwrap();
    assert_eq!(draw(&mut queue), Some((2, FULL)));
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Accept,
    Use,
    Hidden,
    Shown,
    Withdraw(usize),
    GrantEnds,
    Close,
}

/// 3, 10, 11, and one image used and not shown: every order of six events
/// over up to three images. Each accepted image has one end at most, and has
/// one when nothing waits and nothing is on its way to the screen.
#[test]
fn one_presented_for_each_accepted() {
    use Event::*;
    const EVENTS: [Event; 9] = [
        Accept,
        Use,
        Hidden,
        Shown,
        Withdraw(0),
        Withdraw(1),
        Withdraw(2),
        GrantEnds,
        Close,
    ];
    const STEPS: u32 = 6;
    let engine = EngineInstance::next().unwrap();
    for order in 0..EVENTS.len().pow(STEPS) {
        let events: Vec<_> = (0..STEPS)
            .map(|step| EVENTS[order / EVENTS.len().pow(step) % EVENTS.len()])
            .collect();
        // Every order that begins with an accepted image covers the others.
        if events[0] != Accept {
            continue;
        }
        let mut queue = WindowImageQueue::new(engine);
        queue.open(WINDOW);
        let mut side = Side::new(WINDOW, engine);
        let mut custodies = Vec::new();
        let mut ids: Vec<WindowImageId> = Vec::new();
        let mut ends: Vec<u32> = Vec::new();
        let mut in_use = None;
        let mut closed = false;
        for event in &events {
            match *event {
                Accept if ids.len() < 3 => {
                    let (custody, image) = side.accept(ids.len() as u64 + 1);
                    let id = image.id();
                    if queue.accept(image).is_ok() {
                        custodies.push(custody);
                        ids.push(id);
                        ends.push(0);
                    }
                }
                Use => {
                    if let Some(used) = queue.use_next(WINDOW, true) {
                        let at = ids.iter().position(|id| *id == used.image.id()).unwrap();
                        assert_eq!(in_use.replace(at), None, "two in use: {events:?}");
                        assert_eq!(ends[at], 0, "used after its end: {events:?}");
                    }
                }
                Hidden => assert!(queue.use_next(WINDOW, false).is_none(), "{events:?}"),
                Shown => {
                    for (at, id) in ids.iter().enumerate() {
                        if queue.shown(*id).is_some() {
                            assert_eq!(in_use.take(), Some(at), "{events:?}");
                            ends[at] += 1;
                        }
                    }
                }
                Withdraw(at) if at < ids.len() => {
                    let answer = queue.withdraw(ids[at]);
                    if answer == WindowImageWithdrawal::Withdrawn {
                        assert_ne!(in_use, Some(at), "{events:?}");
                        ends[at] += 1;
                    }
                    if in_use == Some(at) && !closed {
                        assert_eq!(answer, WindowImageWithdrawal::Used, "{events:?}");
                    }
                }
                GrantEnds => {
                    for id in queue.end_grant(WINDOW) {
                        ends[ids.iter().position(|held| *held == id).unwrap()] += 1;
                    }
                }
                Close => {
                    queue.close(WINDOW);
                    closed = true;
                    in_use = None;
                }
                _ => {}
            }
            assert!(ends.iter().all(|end| *end <= 1), "{events:?}: {ends:?}");
        }
        if closed {
            assert!(
                custodies
                    .into_iter()
                    .all(|custody| custody.reclaim().is_ok()),
                "{events:?}"
            );
            continue;
        }
        // Drawn until nothing waits, every image has had its end.
        if let Some(at) = in_use {
            queue.shown(ids[at]).unwrap();
            ends[at] += 1;
        }
        while let Some((frame, _)) = draw(&mut queue) {
            ends[frame as usize - 1] += 1;
        }
        assert!(ends.iter().all(|end| *end == 1), "{events:?}: {ends:?}");
        let on_screen = queue.current(WINDOW).map(|image| image.id());
        for (custody, id) in custodies.into_iter().zip(ids) {
            assert_eq!(
                custody.reclaim().is_err(),
                Some(id) == on_screen,
                "{events:?}"
            );
        }
    }
}

// 7. The worker writes storage, and the renderer drops references.
#[test]
fn storage_and_references_cross_threads() {
    fn send<T: Send>() {}
    fn send_and_sync<T: Send + Sync>() {}
    send::<WindowImageStorage>();
    send::<WindowImageCustody>();
    send_and_sync::<WindowImageRef>();
}
