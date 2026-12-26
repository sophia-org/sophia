//! The two lock holds of a large Present, driven one at a time, with something
//! changed in between (t437). Mounted in the runtime, whose private store the
//! swap is about.

use super::*;
use sophia_protocol::{SurfaceConstraints, SurfaceId};

const NS: NamespaceId = NamespaceId::from_raw(437);
const WINDOW: crate::XResourceId = crate::XResourceId::new(0x500001, 1);
const PIXMAP: crate::XResourceId = crate::XResourceId::new(0x500002, 1);
const SEGMENT: crate::XResourceId = crate::XResourceId::new(0x500003, 1);
const CLIENT: u64 = 1;
/// A little more than what is copied under the lock.
const SIZE: Size = Size { width: 1920, height: 1100 };
const WHOLE: Rect = Rect { x: 0, y: 0, width: 1920, height: 1100 };
const BYTES: usize = 1920 * 1100 * 4;

struct World {
    runtime: XAuthorityRuntime,
    wake: sophia_wake::WakeSlot,
    ticket: u64,
}

fn part(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect { x, y, width, height }
}

impl World {
    /// A window and a pixmap in shared memory, every byte of its file `fill`.
    fn new(fill: u8) -> Self {
        let mut world = Self { runtime: XAuthorityRuntime::new(), wake: Default::default(), ticket: 1 };
        world.window(WINDOW, 1);
        world.share(SEGMENT, PIXMAP, fill);
        world
    }

    fn window(&mut self, window: crate::XResourceId, surface: u32) {
        let transaction = self.ticket();
        let response = self.runtime.apply(crate::XAuthorityRequestPacket {
            transaction,
            namespace: NS,
            kind: crate::XAuthorityRequestKind::CreateWindow {
                window,
                surface: SurfaceId::new(surface, 1),
                geometry: WHOLE,
                constraints: SurfaceConstraints { min_size: None, max_size: None },
                generation: 1,
            },
        });
        assert_eq!(response.outcome, crate::XAuthorityResponseOutcome::Accepted);
    }

    fn share(&mut self, segment: crate::XResourceId, pixmap: crate::XResourceId, fill: u8) {
        self.runtime.create_shm_descriptor_segment(NS, segment, BYTES as u32, false, 1).unwrap();
        self.runtime.create_shm_pixmap(NS, pixmap, SIZE, 24, 1, segment, 0).unwrap();
        self.write(segment, fill);
    }

    fn write(&mut self, segment: crate::XResourceId, fill: u8) {
        let mapping = self.runtime.shm_segment_mapping(NS, segment).unwrap();
        mapping.write_bytes(0, &vec![fill; BYTES]).unwrap();
    }

    fn ticket(&mut self) -> TransactionId {
        self.ticket += 1;
        TransactionId::from_raw(self.ticket)
    }

    /// A Present whose time has come.
    fn ready(&mut self, areas: Option<Vec<Rect>>) -> TransactionId {
        self.present(CLIENT, WINDOW, areas)
    }

    fn present(
        &mut self,
        client: u64,
        window: crate::XResourceId,
        areas: Option<Vec<Rect>>,
    ) -> TransactionId {
        let id = self.ticket();
        self.runtime.begin_dispatch();
        self.runtime
            .prepare_standard_pixmap(
                client, id, NS, window, PIXMAP, (0, 0), None,
                areas.map(|rects| Region { rects }), Default::default(),
            )
            .unwrap();
        let timing = crate::XPresentMscTiming::new(0, 0, 0, true).unwrap();
        let sample = crate::AuthorityPresentClockSample::background(10_000_000);
        self.runtime.schedule_prepared_present(id, timing, sample, None).unwrap();
        assert!(self.runtime.prepared_present_is_ready(id));
        id
    }

    fn step(&mut self, id: TransactionId) -> XPresentCopyStep {
        assert!(self.runtime.poll_prepared_present_fence(id, 10_000_000).unwrap());
        self.runtime.advance_present_copy(id, &self.wake)
    }

    /// Starts the worker on `id`: the first lock hold.
    fn start(&mut self, id: TransactionId) {
        assert!(matches!(self.step(id), XPresentCopyStep::Wait));
        assert_eq!(self.tries(), Some(1));
    }

    fn tries(&self) -> Option<u8> {
        self.runtime.present_copy.as_ref().map(|copy| copy.tries)
    }

    /// Visits `id` until the worker's answer was looked at once.
    fn next_answer(&mut self, id: TransactionId) -> XPresentCopyStep {
        let before = self.tries();
        for _ in 0..10_000 {
            match self.step(id) {
                XPresentCopyStep::Wait if self.tries() == before => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                step => return step,
            }
        }
        panic!("the worker never answered");
    }

    fn execute(&mut self, id: TransactionId, images: Option<XPresentCopied>) -> Vec<AuthorityCpuBufferUpdate> {
        let execution = self.ticket();
        self.runtime.begin_dispatch();
        let done = self.runtime.execute_prepared_with_images(id, execution, images).unwrap().unwrap();
        assert_eq!(done.response.outcome, crate::XAuthorityResponseOutcome::Accepted);
        self.runtime.take_cpu_buffer_updates()
    }

    fn shown(&self) -> &sophia_protocol::AuthorityCpuBufferSnapshot {
        self.runtime.software_buffers.presentation_snapshot(WINDOW).unwrap()
    }
}

/// A copy the test holds: it ends, unmade, when this is dropped.
pub(crate) struct HeldPresentCopy {
    _answer: std::sync::mpsc::SyncSender<Option<XPresentCopied>>,
}

impl XAuthorityRuntime {
    /// As if `preparation` had asked for the worker and it was busy.
    pub(crate) fn queue_present_copy_for_test(&mut self, preparation: TransactionId) {
        assert!(matches!(self.wait_for_present_copy(preparation), XPresentCopyStep::Wait));
    }

    /// As if the worker had been busy with `preparation` since just now.
    pub(crate) fn hold_present_copy_for_test(&mut self, preparation: TransactionId) -> HeldPresentCopy {
        let request = &self.prepared_presents[&preparation].request;
        let offset = (request.x_offset, request.y_offset);
        let basis = self
            .present_copy_basis(request.namespace, request.window, request.pixmap, offset)
            .unwrap();
        let (sender, result) = std::sync::mpsc::sync_channel(1);
        self.present_copy = Some(XPresentCopyInFlight { preparation, tries: 1, basis, result });
        assert!(matches!(self.wait_for_present_copy(preparation), XPresentCopyStep::Wait));
        HeldPresentCopy { _answer: sender }
    }
}

fn pixels(update: &[AuthorityCpuBufferUpdate]) -> Vec<(Rect, &[u8])> {
    update
        .iter()
        .flat_map(|update| match update {
            AuthorityCpuBufferUpdate::Replace(image) => {
                vec![(Rect { x: 0, y: 0, width: image.size.width, height: image.size.height }, &image.bytes[..])]
            }
            AuthorityCpuBufferUpdate::Patch(patch) => vec![(patch.rect, &patch.bytes[..])],
            AuthorityCpuBufferUpdate::PatchBatch(batch) => {
                batch.patches.iter().map(|patch| (patch.rect, &patch.bytes[..])).collect()
            }
        })
        .collect()
}

#[test]
fn a_small_present_is_copied_at_once_and_a_large_one_is_not() {
    let mut world = World::new(1);
    let first = world.ready(None);
    world.start(first);
    let XPresentCopyStep::Execute(images @ Some(_)) = world.next_answer(first) else { panic!() };
    world.execute(first, images);
    let small = world.ready(Some(vec![part(0, 0, 1920, 1080)]));
    assert!(matches!(world.step(small), XPresentCopyStep::Execute(None)));
}

/// The second hold moves the worker's images in. It copies none of them.
#[test]
fn the_swap_moves_the_images_and_copies_no_pixel() {
    let mut world = World::new(7);
    // The first makes the window's image, the second changes it.
    for _ in 0..2 {
        let id = world.ready(None);
        world.start(id);
        let XPresentCopyStep::Execute(Some(copied)) = world.next_answer(id) else { panic!() };
        let window = copied.images.presentation_snapshot(WINDOW).unwrap().bytes.as_ptr();
        let sent = pixels(std::slice::from_ref(&copied.update))[0].1.as_ptr();
        let version = copied.images.image_version(PIXMAP);
        let updates = world.execute(id, Some(copied));
        assert_eq!(world.shown().bytes.as_ptr(), window);
        assert_eq!(pixels(&updates)[0].1.as_ptr(), sent);
        assert_eq!(world.runtime.software_buffers.image_version(PIXMAP), version);
        assert!(world.shown().bytes.iter().all(|byte| *byte == 7));
        assert_eq!(world.tries(), None);
    }
}

/// A pixmap may also be exported, and whoever follows it is told what changed.
#[test]
fn a_copy_made_aside_tells_the_follower_of_an_exported_pixmap() {
    let told = |aside: bool| {
        let mut world = World::new(1);
        let first = world.ready(None);
        world.execute(first, None);
        let id = world.ready(Some(vec![part(0, 0, 1920, 600), part(5, 500, 1910, 600)]));
        let mut images = None;
        if aside {
            world.start(id);
        }
        // Followed only from here on, and told of what was there before.
        world.runtime.software_buffers.begin_export_tracking(PIXMAP);
        world.runtime.software_buffers.take_export_patches(PIXMAP).unwrap();
        if aside {
            let XPresentCopyStep::Execute(made @ Some(_)) = world.next_answer(id) else { panic!() };
            images = made;
        }
        world.execute(id, images);
        let (_, patches) = world.runtime.software_buffers.take_export_patches(PIXMAP).unwrap();
        patches.into_iter().map(|patch| patch.rect).collect::<Vec<_>>()
    };
    let aside = told(true);
    assert!(!aside.is_empty());
    assert_eq!(aside, told(false));
}

#[test]
fn a_window_moved_in_its_toplevel_meanwhile_is_copied_again() {
    let mut world = World::new(1);
    let parent = crate::XResourceId::new(0x500010, 1);
    world.window(parent, 2);
    world.runtime.set_window_parent(NS, WINDOW, parent).unwrap();
    let id = world.ready(None);
    world.start(id);
    let update = XWindowGeometryUpdate { x: Some(7), y: Some(9), width: None, height: None, generation: 2 };
    world.runtime.configure_window_geometry(NS, WINDOW, update).unwrap();
    assert!(matches!(world.next_answer(id), XPresentCopyStep::Wait));
    assert_eq!(world.tries(), Some(2));
}

/// The service sleeps until the worker rings, so the ring means there is an
/// answer, and does not wait for the old images to be taken back.
#[test]
fn the_worker_rings_once_its_answer_is_there() {
    let mut world = World::new(1);
    let bell = sophia_wake::Wake::new().unwrap();
    world.wake.set(bell.notifier());
    // Being attached rings it.
    bell.clear().unwrap();
    let id = world.ready(None);
    world.start(id);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    assert!(bell.wait(Some(deadline)).unwrap(), "no ring");
    assert!(matches!(world.step(id), XPresentCopyStep::Execute(Some(_))));
}

type Change = fn(&mut World);

/// What happens to both a Present copied aside and one copied under the lock,
/// after `change`. They must publish and keep the same.
fn compare(what: &str, change: Change, expected_tries: Option<u8>) {
    let [mut aside, mut locked] = [(); 2].map(|()| {
        let mut world = World::new(1);
        let first = world.ready(None);
        world.execute(first, None);
        world.write(SEGMENT, 2);
        world
    });
    // Not all of the window, so what else it holds matters.
    let areas = vec![part(0, 0, 1920, 600), part(0, 500, 1910, 600)];
    let id = aside.ready(Some(areas.clone()));
    aside.start(id);
    change(&mut aside);
    let step = aside.next_answer(id);
    assert_eq!(aside.tries(), expected_tries, "{what}");
    let images = match step {
        XPresentCopyStep::Execute(images) => images,
        XPresentCopyStep::Wait => match aside.next_answer(id) {
            XPresentCopyStep::Execute(images) => images,
            step => panic!("{what}: {step:?}"),
        },
        XPresentCopyStep::GiveUp => panic!("{what}: given up"),
    };
    let id = locked.ready(Some(areas));
    change(&mut locked);
    let (aside_sent, locked_sent) = (aside.execute(id, images), locked.execute(id, None));
    assert!(pixels(&aside_sent) == pixels(&locked_sent), "{what}: what was sent");
    // The name may be another pixmap's by now, which nobody drew in.
    let named = |world: &World| {
        let images = &world.runtime.software_buffers;
        images.image_version(PIXMAP).map(|(_, generation)| generation)
    };
    assert_eq!(named(&aside), named(&locked), "{what}: the pixmap of that name");
    let (kept, wanted) = (aside.shown(), locked.shown());
    assert_eq!((kept.size, kept.generation), (wanted.size, wanted.generation), "{what}");
    assert!(kept.bytes == wanted.bytes, "{what}: what the window shows");
}

fn resize(world: &mut World) {
    let update = XWindowGeometryUpdate { x: None, y: None, width: Some(1915), height: Some(1105), generation: 2 };
    world.runtime.configure_window_geometry(NS, WINDOW, update).unwrap();
}

fn draw(world: &mut World, drawable: crate::XResourceId) {
    let ticket = world.ticket();
    // Outside the presented areas, so losing it would show.
    let place = part(1912, 700, 4, 4);
    let response = world.runtime.apply_put_image(ticket, NS, drawable, Region::single(place), Some(&[9; 64]), None);
    assert_eq!(response.outcome, crate::XAuthorityResponseOutcome::Accepted);
}

#[test]
fn a_window_resized_drawn_in_or_shaped_meanwhile_is_copied_again() {
    compare("resized", resize, Some(2));
    compare("window drawn in", |world| draw(world, WINDOW), Some(2));
    compare("pixmap drawn in", |world| draw(world, PIXMAP), Some(2));
    compare(
        "shaped",
        |world| {
            let hole = vec![part(0, 0, 1000, 1100)];
            world.runtime
                .combine_shape_region(NS, WINDOW, crate::X_SHAPE_KIND_BOUNDING, crate::X_SHAPE_OP_SET, hole)
                .unwrap();
        },
        Some(2),
    );
}

/// The Present holds the pixmap and the pixmap its memory, so these change
/// nothing it depends on. The names may already mean something else.
#[test]
fn a_pixmap_freed_or_a_segment_replaced_meanwhile_still_shows_what_was_presented() {
    compare("nothing", |_| {}, None);
    compare("pixmap freed", |world| { world.runtime.free_pixmap(NS, PIXMAP).unwrap(); }, None);
    compare(
        "segment and pixmap replaced",
        |world| {
            world.runtime.free_pixmap(NS, PIXMAP).unwrap();
            world.runtime.detach_shm_segment(NS, SEGMENT).unwrap();
            world.share(SEGMENT, PIXMAP, 200);
        },
        None,
    );
}

/// There is one worker, and clients take turns with it, however many Presents
/// each has waiting.
#[test]
fn the_worker_has_one_present_and_goes_round_the_clients() {
    let mut world = World::new(1);
    let mut ready = |client: u64, window: u64| {
        let window = crate::XResourceId::new(window, 1);
        world.window(window, window.local.raw() as u32);
        (client, world.present(client, window, None))
    };
    let mut waiting = Vec::new();
    for round in 0..2 {
        for client in [CLIENT, CLIENT + 1, CLIENT + 2] {
            waiting.push(ready(client, 0x500020 + round * 3 + client));
        }
    }
    let mut served = Vec::new();
    // As the service does: every ready one, in its order, until one is done.
    while !waiting.is_empty() {
        let done = waiting.iter().position(|(_, id)| match world.step(*id) {
            XPresentCopyStep::Execute(images @ Some(_)) => {
                world.execute(*id, images);
                true
            }
            XPresentCopyStep::Wait => false,
            step => panic!("{step:?}"),
        });
        match done {
            Some(done) => served.push(waiting.remove(done).0),
            None => std::thread::sleep(std::time::Duration::from_millis(1)),
        }
    }
    let [a, b, c] = [CLIENT, CLIENT + 1, CLIENT + 2];
    assert_eq!(served, [a, b, c, a, b, c]);
}

/// Also while it is another client's turn and the worker is free.
#[test]
fn a_later_present_never_passes_one_that_waits_for_its_turn() {
    let mut world = World::new(1);
    let first = world.ready(None);
    let window = crate::XResourceId::new(0x500020, 1);
    world.window(window, 9);
    let other = world.present(CLIENT + 1, window, None);
    world.start(first);
    let second = world.ready(None);
    assert!(world.runtime.present_waits_behind_a_copy(second, WINDOW));
    assert!(matches!(world.step(other), XPresentCopyStep::Wait));
    let XPresentCopyStep::Execute(images @ Some(_)) = world.next_answer(first) else { panic!() };
    world.execute(first, images);
    assert!(!world.runtime.present_waits_behind_a_copy(second, WINDOW));
    assert!(matches!(world.step(second), XPresentCopyStep::Wait), "the other client is next");
    assert_eq!(world.tries(), None);
    let small = world.ready(Some(vec![part(0, 0, 4, 4)]));
    assert!(world.runtime.present_waits_behind_a_copy(small, WINDOW));
    assert!(!world.runtime.window_waits_for_present_copy(WINDOW), "so the service comes back at once");
    world.start(other);
}

#[test]
fn a_present_cancelled_meanwhile_leaves_nothing_behind() {
    let changes: [(&str, Change); 2] = [
        ("window destroyed", |world| { world.runtime.destroy_window_subtree(NS, WINDOW).unwrap(); }),
        ("client gone", |world| world.runtime.cancel_client_prepared_presents(CLIENT)),
    ];
    for (what, change) in changes {
        let mut world = World::new(1);
        let id = world.ready(None);
        world.start(id);
        change(&mut world);
        assert_eq!(world.runtime.prepared_present_count(), 0, "{what}");
        assert!(world.runtime.prepared_present_service_pending(), "{what}: the worker is not done");
        for _ in 0..10_000 {
            world.runtime.forget_cancelled_present_copies();
            if world.tries().is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(world.tries(), None, "{what}");
        assert!(!world.runtime.prepared_present_service_pending(), "{what}");
        assert!(world.runtime.take_cpu_buffer_updates().is_empty(), "{what}: nothing was shown");
    }
}

#[test]
fn a_window_that_never_holds_still_ends_the_present_after_three_tries() {
    let mut world = World::new(1);
    let id = world.ready(None);
    world.start(id);
    for tries in [Some(2), Some(3)] {
        draw(&mut world, WINDOW);
        assert!(matches!(world.next_answer(id), XPresentCopyStep::Wait));
        assert_eq!(world.tries(), tries);
    }
    draw(&mut world, WINDOW);
    assert!(matches!(world.next_answer(id), XPresentCopyStep::GiveUp));
    assert_eq!(world.tries(), None, "the worker is free for others");
}

/// The client shrank its file: the read comes up short, on every host.
#[test]
fn a_file_too_short_ends_the_present_and_changes_no_image() {
    let mut world = World::new(1);
    let name = std::env::temp_dir().join(format!("sophia-present-copy-{}", std::process::id()));
    let file = std::fs::File::options().read(true).write(true).create_new(true).open(&name).unwrap();
    std::fs::remove_file(&name).unwrap();
    file.set_len(BYTES as u64).unwrap();
    let mapping = sophia_sysv_shm::ClientFile::attach(file.try_clone().unwrap().into(), false).unwrap();
    world.runtime.free_pixmap(NS, PIXMAP).unwrap();
    world.runtime.detach_shm_segment(NS, SEGMENT).unwrap();
    let mapping = Arc::new(sophia_sysv_shm::ClientMapping::File(mapping));
    world.runtime.attach_shm_descriptor_segment(NS, SEGMENT, mapping, false, 1).unwrap();
    world.runtime.create_shm_pixmap(NS, PIXMAP, SIZE, 24, 1, SEGMENT, 0).unwrap();
    let id = world.ready(None);
    file.set_len(BYTES as u64 / 2).unwrap();
    world.start(id);
    assert!(matches!(world.next_answer(id), XPresentCopyStep::GiveUp));
    assert_eq!(world.runtime.software_buffers.image_version(PIXMAP), None);
    assert!(world.runtime.software_buffers.presentation_snapshot(WINDOW).is_none());
}
