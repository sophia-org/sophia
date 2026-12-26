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
    /// What whoever gets the updates of the window sees.
    seen: Vec<u8>,
}

fn part(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect { x, y, width, height }
}

impl World {
    /// A window and a pixmap in shared memory, every byte of its file `fill`.
    fn new(fill: u8) -> Self {
        let mut world = Self { runtime: XAuthorityRuntime::new(), wake: Default::default(), ticket: 1, seen: Vec::new() };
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

    /// Puts `window` in `parent` at `y` and maps it.
    fn child(&mut self, window: crate::XResourceId, parent: crate::XResourceId, y: i16) {
        self.runtime.set_window_parent(NS, window, parent).unwrap();
        let place = XWindowGeometryUpdate { x: None, y: Some(y), width: None, height: None, generation: 2 };
        self.runtime.configure_window_geometry(NS, window, place).unwrap();
        let transaction = self.ticket();
        self.runtime.apply(crate::XAuthorityRequestPacket {
            transaction,
            namespace: NS,
            kind: crate::XAuthorityRequestKind::MapWindow { window, generation: 3 },
        });
        self.receive();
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

    fn execute(&mut self, id: TransactionId, images: Option<Box<XPresentCopied>>) -> Vec<AuthorityCpuBufferUpdate> {
        let execution = self.ticket();
        self.runtime.begin_dispatch();
        let done = self.runtime.execute_prepared_with_images(id, execution, images).unwrap().unwrap();
        assert_eq!(done.response.outcome, crate::XAuthorityResponseOutcome::Accepted);
        self.receive()
    }

    fn receive(&mut self) -> Vec<AuthorityCpuBufferUpdate> {
        let updates = self.runtime.take_cpu_buffer_updates();
        for update in &updates {
            let stride = match update {
                AuthorityCpuBufferUpdate::Replace(image) => {
                    self.seen = image.bytes.to_vec();
                    continue;
                }
                AuthorityCpuBufferUpdate::Patch(patch) => patch.stride,
                AuthorityCpuBufferUpdate::PatchBatch(batch) => batch.stride,
            } as usize;
            for (place, bytes) in pixels(std::slice::from_ref(update)) {
                for (row, line) in bytes.chunks_exact(place.width as usize * 4).enumerate() {
                    let at = (place.y as usize + row) * stride + place.x as usize * 4;
                    self.seen[at..at + line.len()].copy_from_slice(line);
                }
            }
        }
        updates
    }

    fn shown(&self) -> &sophia_protocol::AuthorityCpuBufferSnapshot {
        self.runtime.software_buffers.presentation_snapshot(WINDOW).unwrap()
    }
}

/// A copy the test holds: it ends, unmade, when this is dropped.
pub(crate) struct HeldPresentCopy {
    _answer: std::sync::mpsc::SyncSender<Option<Box<XPresentCopied>>>,
}

impl XAuthorityRuntime {
    /// As if `preparation` had asked for the worker and it was busy.
    pub(crate) fn queue_present_copy_for_test(&mut self, preparation: TransactionId) {
        let prepared = &self.prepared_presents[&preparation];
        self.present_copy_turns.wait(prepared.client, prepared.request.window, preparation, 0);
    }

    /// As if the worker had been busy with `preparation` since just now.
    pub(crate) fn hold_present_copy_for_test(&mut self, preparation: TransactionId) -> HeldPresentCopy {
        let request = &self.prepared_presents[&preparation].request;
        let offset = (request.x_offset, request.y_offset);
        let basis = self
            .present_copy_basis(request.namespace, request.window, request.pixmap, offset)
            .unwrap();
        let (sender, result) = std::sync::mpsc::sync_channel(1);
        let client = self.prepared_presents[&preparation].client;
        self.present_copy = Some(XPresentCopyInFlight {
            preparation, client, tries: 1, basis, cancelled: Default::default(), result,
        });
        self.queue_present_copy_for_test(preparation);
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
fn a_window_moved_in_its_toplevel_or_out_of_it_meanwhile_is_copied_again() {
    let [parent, another] = [0x500010, 0x500011].map(|window| crate::XResourceId::new(window, 1));
    for moved in [true, false] {
        let mut world = World::new(1);
        world.window(parent, 2);
        world.window(another, 3);
        world.child(WINDOW, parent, 0);
        let id = world.ready(None);
        world.start(id);
        if moved {
            let update = XWindowGeometryUpdate { x: Some(7), y: Some(9), width: None, height: None, generation: 2 };
            world.runtime.configure_window_geometry(NS, WINDOW, update).unwrap();
        } else {
            world.runtime.set_window_parent(NS, WINDOW, another).unwrap();
        }
        assert!(matches!(world.next_answer(id), XPresentCopyStep::Wait));
        assert_eq!(world.tries(), Some(2));
    }
}

/// A child that shows video keeps every frame beside a neighbour that draws.
#[test]
fn a_neighbour_that_draws_during_every_copy_costs_no_frame() {
    let mut world = World::new(1);
    let [parent, beside] = [0x500010, 0x500011].map(|window| crate::XResourceId::new(window, 1));
    world.window(parent, 2);
    world.window(beside, 3);
    world.child(WINDOW, parent, 0);
    world.child(beside, parent, 1000);
    // The toplevel has an image from here on.
    put(&mut world, beside, part(0, 0, 8, 8));
    for _ in 0..6 {
        let id = world.ready(None);
        assert!(matches!(world.step(id), XPresentCopyStep::Wait));
        put(&mut world, beside, part(0, 0, 1920, 100));
        let XPresentCopyStep::Execute(images @ Some(_)) = world.next_answer(id) else { panic!("a lost try") };
        world.execute(id, images);
    }
    assert_eq!(world.runtime.present_timing_statistics().copies_out_of_date, 0);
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

/// Two large areas; columns that are sent as the whole window; and columns
/// sent as patches that hold more than the columns.
fn area_lists() -> [Vec<Rect>; 3] {
    let columns = |count, apart| (0..count).map(|n| part(n * apart, 0, 1, 1100)).collect();
    [vec![part(0, 0, 1920, 600), part(0, 500, 1910, 600)], columns(960, 2), columns(212, 4)]
}

/// What happens to both a Present copied aside and one copied under the lock,
/// after `change`. They must publish and keep the same.
fn compare(what: &str, change: Change, expected_tries: Option<u8>) {
    for areas in area_lists() {
        compare_areas(&format!("{what}, {} areas", areas.len()), change, expected_tries, areas);
    }
}

fn compare_areas(what: &str, change: Change, expected_tries: Option<u8>, areas: Vec<Rect>) {
    let [mut aside, mut locked] = [(); 2].map(|()| {
        let mut world = World::new(1);
        let first = world.ready(None);
        world.execute(first, None);
        world.write(SEGMENT, 2);
        world
    });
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
    let (aside_sent, locked_sent) = (aside.execute(id_of(&aside), images), locked.execute(id, None));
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
    if kept.size == SIZE {
        assert!(*kept.bytes == aside.seen, "{what}: what a receiver shows");
    }
}

fn id_of(world: &World) -> TransactionId {
    *world.runtime.prepared_presents.keys().next().unwrap()
}

fn resize(world: &mut World) {
    let update = XWindowGeometryUpdate { x: None, y: None, width: Some(1915), height: Some(1105), generation: 2 };
    world.runtime.configure_window_geometry(NS, WINDOW, update).unwrap();
}

fn put(world: &mut World, drawable: crate::XResourceId, place: Rect) {
    paint(world, drawable, place, 9);
}

fn paint(world: &mut World, drawable: crate::XResourceId, place: Rect, fill: u8) {
    let ticket = world.ticket();
    let bytes = vec![fill; place.width as usize * place.height as usize * 4];
    let response = world.runtime.apply_put_image(ticket, NS, drawable, Region::single(place), Some(&bytes), None);
    assert_eq!(response.outcome, crate::XAuthorityResponseOutcome::Accepted);
    world.receive();
}

/// Beside every presented area, and between presented columns.
fn draw(world: &mut World, drawable: crate::XResourceId) {
    put(world, drawable, part(1912, 700, 4, 4));
    put(world, drawable, part(101, 700, 3, 4));
    put(world, drawable, part(300, 20, 50, 30));
}

#[test]
fn a_window_resized_or_shaped_or_a_pixmap_drawn_in_meanwhile_is_copied_again() {
    compare("resized", resize, Some(2));
    compare("window redrawn", |world| put(world, WINDOW, WHOLE), Some(2));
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

/// The window's image is another one now, though everything looks the same:
/// patches of the old one would reach nobody.
#[test]
fn a_window_image_replaced_meanwhile_is_not_patched_over() {
    let change = |world: &mut World| {
        for (generation, width) in [(2, 1800), (3, 1920)] {
            let update = XWindowGeometryUpdate {
                x: None, y: None, width: Some(width), height: None, generation,
            };
            world.runtime.configure_window_geometry(NS, WINDOW, update).unwrap();
            put(world, WINDOW, part(0, 0, 8, 8));
        }
    };
    compare("window made anew", change, Some(2));
}

/// Whoever draws in the toplevel meanwhile, or in a window beside the one
/// presented to, costs the Present no try, and none of it is lost.
#[test]
fn what_others_draw_meanwhile_is_carried_over() {
    compare("window drawn in", |world| draw(world, WINDOW), None);
    let many = |world: &mut World| (0..40).for_each(|n| put(world, WINDOW, part(n * 40 + 1, n * 20, 9, 9)));
    compare("window drawn in often", many, None);
}

/// The Present holds the pixmap and the pixmap its memory, so these change
/// nothing it depends on. The names may already mean something else.
#[test]
fn a_pixmap_freed_or_a_segment_replaced_meanwhile_still_shows_what_was_presented() {
    compare("nothing", |_| {}, None);
    compare("unmapped", |world| { world.runtime.unmap_window(NS, WINDOW).unwrap(); }, None);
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
        draw(&mut world, PIXMAP);
        assert!(matches!(world.next_answer(id), XPresentCopyStep::Wait));
        assert_eq!(world.tries(), tries);
    }
    draw(&mut world, PIXMAP);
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

/// Serves whoever is next, as the service does, and answers its client.
fn serve_one(world: &mut World) -> u64 {
    for _ in 0..10_000 {
        for id in world.runtime.ready_prepared_presents() {
            let window = world.runtime.prepared_presents[&id].request.window;
            if world.runtime.present_waits_behind_a_copy(id, window) {
                continue;
            }
            if let XPresentCopyStep::Execute(images) = world.step(id) {
                let client = world.runtime.prepared_presents[&id].client;
                world.execute(id, images);
                return client;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("nobody was served");
}

/// Client numbers only rise, and an old client must not pay for its low one.
#[test]
fn a_client_that_keeps_coming_back_does_not_pass_one_that_waits() {
    let mut world = World::new(1);
    let arrive = |world: &mut World, client: u64| {
        let window = crate::XResourceId::new(0x500100 + client, 1);
        world.window(window, 0x100 + client as u32);
        world.present(client, window, None)
    };
    let first = arrive(&mut world, 11);
    world.start(first);
    let next = arrive(&mut world, 12);
    assert!(matches!(world.step(next), XPresentCopyStep::Wait));
    let victim = arrive(&mut world, 5);
    assert!(matches!(world.step(victim), XPresentCopyStep::Wait));
    let mut served = Vec::new();
    for newcomer in 13..17 {
        let newcomer = arrive(&mut world, newcomer);
        assert!(matches!(world.step(newcomer), XPresentCopyStep::Wait));
        served.push(serve_one(&mut world));
    }
    assert_eq!(served, [11, 12, 5, 13]);
}

/// A copy to be made again waits for its turn like any other.
#[test]
fn a_retry_lets_the_others_go_first() {
    let mut world = World::new(1);
    let own = world.ready(None);
    let window = crate::XResourceId::new(0x500020, 1);
    world.window(window, 9);
    world.share(crate::XResourceId::new(0x500021, 1), crate::XResourceId::new(0x500022, 1), 3);
    world.start(own);
    let other = world.present(CLIENT + 1, window, None);
    assert!(matches!(world.step(other), XPresentCopyStep::Wait));
    // Both show this pixmap, but the other's copy has not begun.
    draw(&mut world, PIXMAP);
    assert!(matches!(world.next_answer(own), XPresentCopyStep::Wait));
    assert_eq!(world.tries(), None, "the worker is left to the other");
    assert_eq!([serve_one(&mut world), serve_one(&mut world)], [CLIENT + 1, CLIENT]);
}

/// One pixel of a pixmap whose image the worker is reading. Changing that
/// image would copy all of it first.
#[test]
fn a_small_present_of_a_pixmap_the_worker_reads_waits_too() {
    let mut world = World::new(1);
    let first = world.ready(None);
    world.execute(first, None);
    let window = crate::XResourceId::new(0x500020, 1);
    world.window(window, 9);
    let small = vec![part(0, 0, 1, 1)];
    let warm_up = world.present(CLIENT + 1, window, None);
    world.execute(warm_up, None);
    let large = world.ready(None);
    let held = world.runtime.hold_present_copy_for_test(large);
    let reader = world.runtime.software_buffers.images_for_present(PIXMAP, WINDOW);
    let id = world.present(CLIENT + 1, window, Some(small));
    assert!(matches!(world.step(id), XPresentCopyStep::Wait));
    drop((held, reader));
    assert!(matches!(world.step(id), XPresentCopyStep::Execute(None)), "small again");
}

/// Present, then FreePixmap: the last use of the image is the Present itself.
#[test]
fn the_image_of_a_freed_pixmap_goes_back_to_the_worker_as_well() {
    let mut world = World::new(1);
    let id = world.ready(None);
    world.runtime.free_pixmap(NS, PIXMAP).unwrap();
    world.start(id);
    let XPresentCopyStep::Execute(Some(mut copied)) = world.next_answer(id) else { panic!() };
    let (spent, returned) = std::sync::mpsc::sync_channel(1);
    copied.spent = spent;
    world.execute(id, Some(copied));
    let freed: Vec<Arc<Vec<u8>>> = returned.try_recv().unwrap();
    assert_eq!(freed.iter().map(|pixels| pixels.len()).collect::<Vec<_>>(), [BYTES]);
    assert_eq!(world.runtime.retained_pixmap_count(), 0);
}

#[test]
fn a_cancelled_copy_is_told_to_stop_and_does() {
    let mut world = World::new(1);
    let id = world.ready(None);
    let binding = world.runtime.present_shm_binding(PIXMAP).cloned();
    let basis = world.runtime.present_copy_basis(NS, WINDOW, PIXMAP, (0, 0)).unwrap();
    let mut images = world.runtime.software_buffers.images_for_present(PIXMAP, WINDOW);
    // It asks before it reads the file and before it makes the window's image.
    let mut asked_until = |no: u32| {
        let asked = std::cell::Cell::new(0);
        let wanted = || {
            asked.set(asked.get() + 1);
            asked.get() != no
        };
        copy_present_pixels(&mut images, PIXMAP, binding.as_ref(), &[WHOLE], &basis, wanted).is_some()
    };
    assert_eq!([1, 2, 3].map(&mut asked_until), [false, false, true]);
    let _held = world.runtime.hold_present_copy_for_test(id);
    let told = world.runtime.present_copy.as_ref().unwrap().cancelled.clone();
    assert!(!told.load(std::sync::atomic::Ordering::Relaxed));
    world.runtime.cancel_client_prepared_presents(CLIENT);
    assert!(told.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn without_a_thread_or_with_one_that_dies_the_present_ends_and_others_go_on() {
    let dies: fn(XPresentCopyWork) -> std::io::Result<()> = |work| {
        std::thread::Builder::new()
            .spawn(move || {
                let _work = work;
                std::panic::resume_unwind(Box::new("as if it had panicked"));
            })
            .map(drop)
    };
    for (spawn, starts) in [((|_| Err(std::io::ErrorKind::WouldBlock.into())) as _, false), (dies, true)] {
        let mut world = World::new(1);
        let bell = sophia_wake::Wake::new().unwrap();
        world.wake.set(bell.notifier());
        bell.clear().unwrap();
        world.runtime.present_copy_spawn = spawn;
        let id = world.ready(None);
        if starts {
            world.start(id);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            assert!(bell.wait(Some(deadline)).unwrap(), "no ring");
        }
        assert!(matches!(world.step(id), XPresentCopyStep::GiveUp));
        assert_eq!(world.tries(), None);
        world.runtime.present_copy_spawn = spawn_present_copy;
        world.start(id);
    }
}

#[test]
fn a_worker_ends_when_the_service_is_gone() {
    let mut world = World::new(1);
    let mapping = Arc::downgrade(&world.runtime.shm_segment_mapping(NS, SEGMENT).unwrap());
    let id = world.ready(None);
    world.start(id);
    drop(world);
    for _ in 0..5_000 {
        if mapping.strong_count() == 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("something still holds the client's memory");
}

#[test]
fn each_client_that_loses_a_frame_is_named() {
    let mut world = World::new(1);
    let ids = [CLIENT, CLIENT, CLIENT + 1].map(|client| world.present(client, WINDOW, None));
    for id in ids {
        assert!(matches!(world.runtime.give_up_present_copy(id, "not_copied"), XPresentCopyStep::GiveUp));
    }
    let unsaid = |world: &World| {
        let clients = &world.runtime.present_copies_given_up;
        clients.iter().map(|(client, (_, unsaid))| (*client, *unsaid)).collect::<Vec<_>>()
    };
    assert_eq!(unsaid(&world), [(CLIENT, 1), (CLIENT + 1, 0)]);
    world.runtime.cancel_client_prepared_presents(CLIENT);
    assert_eq!(unsaid(&world), [(CLIENT + 1, 0)]);
}

/// Sets the bounding shape of `window` and answers what is inside it.
fn shape(world: &mut World, window: crate::XResourceId, rects: Vec<Rect>) -> impl Fn(i32, i32) -> bool + use<> {
    let (kind, op) = (crate::X_SHAPE_KIND_BOUNDING, crate::X_SHAPE_OP_SET);
    world.runtime.combine_shape_region(NS, window, kind, op, rects.clone()).unwrap();
    move |x, y| rects.iter().any(|r| (r.x..r.x + r.width).contains(&x) && (r.y..r.y + r.height).contains(&y))
}

#[test]
fn a_shaped_window_shows_what_is_inside_its_shape_and_nothing_else() {
    let mut world = World::new(5);
    let mut seed = 437u64;
    let mut below = |limit: i32| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % limit as u64) as i32
    };
    for case in 0..40u32 {
        let window = crate::XResourceId::new(0x501000 + u64::from(case), 1);
        world.window(window, 0x1000 + case);
        let update = XWindowGeometryUpdate { x: None, y: None, width: Some(60), height: Some(40), generation: 2 };
        world.runtime.configure_window_geometry(NS, window, update).unwrap();
        let mut some = |count: i32| {
            (0..count).map(|_| part(below(60), below(40), 1 + below(20), 1 + below(20))).collect::<Vec<_>>()
        };
        let inside = shape(&mut world, window, some(1 + case as i32 % 50));
        let damage = some(1 + case as i32 % 40);
        for areas in [vec![part(0, 0, 60, 40)], damage] {
            let id = world.present(CLIENT, window, Some(areas));
            world.execute(id, None);
        }
        let shown = world.runtime.software_buffers.presentation_snapshot(window).unwrap();
        for (at, pixel) in shown.bytes.chunks_exact(4).enumerate() {
            let (x, y) = (at as i32 % 60, at as i32 / 60);
            let wanted = if inside(x, y) { [5, 5, 5, 0xff] } else { [0; 4] };
            assert_eq!(pixel, wanted, "case {case} at {x},{y}");
        }
    }
}

/// It took a look at every rectangle for every pixel.
#[test]
fn a_shape_of_many_rectangles_costs_about_what_one_does() {
    let mut world = World::new(1);
    let mut cost = |rects: Vec<Rect>| {
        let _ = shape(&mut world, WINDOW, rects);
        let id = world.ready(None);
        let began = std::time::Instant::now();
        world.execute(id, None);
        began.elapsed()
    };
    let one = cost(vec![WHOLE]);
    let many = cost((0..960).map(|n| part(n * 2, 0, 1, 1100)).collect());
    assert!(many < one * 20, "one {one:?}, 960 {many:?}");
}

/// The worker needs little of a toplevel that a video covers most of, and lets
/// go of its image before anything else, so a draw beside the video finds the
/// image its own.
#[test]
fn the_worker_keeps_what_the_present_leaves_and_lets_go_of_the_rest() {
    let mut world = World::new(1);
    for n in 0..60 {
        let ticket = world.ticket();
        let place = part((n * 331) % 1800, n * 17, 97, 29);
        let bytes = vec![n as u8 + 20; 97 * 29 * 4];
        let area = Region::single(place);
        world.runtime.apply_put_image(ticket, NS, WINDOW, area, Some(&bytes), None);
    }
    let before = world.shown().clone();
    for areas in [
        vec![part(0, 160, 1920, 1000)],
        vec![part(30, 50, 700, 600), part(400, 300, 900, 500)],
        (0..200).map(|n| part(n * 9, n, 5, 700)).collect(),
        vec![WHOLE],
    ] {
        let mut images = world.runtime.software_buffers.images_for_present(PIXMAP, WINDOW);
        assert_eq!(Arc::strong_count(&before.bytes), 3);
        images.part_from_window(WINDOW, &areas, &[]).unwrap();
        assert_eq!(Arc::strong_count(&before.bytes), 2, "still shared");
        let kept = images.presentation_snapshot(WINDOW).unwrap();
        for (at, (kept, old)) in kept.bytes.chunks_exact(4).zip(before.bytes.chunks_exact(4)).enumerate() {
            let (x, y) = (at as i32 % SIZE.width, at as i32 / SIZE.width);
            let filled = areas.iter().any(|area| {
                (area.x..area.x + area.width).contains(&x) && (area.y..area.y + area.height).contains(&y)
            });
            assert!(filled || kept == old, "lost {x},{y}");
        }
    }
}

/// Nothing drawn is nothing to mask, not a failure.
#[test]
fn a_shaped_window_accepts_a_draw_that_shows_nothing() {
    let mut world = World::new(1);
    let child = crate::XResourceId::new(0x500010, 1);
    world.window(child, 2);
    world.runtime.set_window_parent(NS, child, WINDOW).unwrap();
    put(&mut world, WINDOW, WHOLE);
    let _ = shape(&mut world, WINDOW, vec![part(0, 0, 900, 900)]);
    put(&mut world, WINDOW, WHOLE);
    let shown = world.shown().clone();
    // The child is not mapped, so none of this is seen.
    put(&mut world, child, part(0, 0, 50, 50));
    let id = world.ready(Some(Vec::new()));
    world.execute(id, None);
    assert!(Arc::ptr_eq(&shown.bytes, &world.shown().bytes), "copied to change nothing");
}

/// As a page that draws many small things beside a video does.
#[test]
fn small_draws_all_over_the_window_cost_no_frame() {
    let mut world = World::new(1);
    let first = world.ready(None);
    world.execute(first, None);
    let mut seed = 437u64;
    let mut below = |limit: i32| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % limit as u64) as i32
    };
    for draws in [48, 64, 1000] {
        let id = world.ready(None);
        world.start(id);
        for _ in 0..draws {
            put(&mut world, WINDOW, part(below(SIZE.width), below(SIZE.height), 1, 1));
        }
        let carried = world.runtime.software_buffers.changed_meanwhile();
        assert!(carried <= draws * 6_000, "{draws} draws are {carried} bytes");
        let XPresentCopyStep::Execute(images @ Some(_)) = world.next_answer(id) else {
            panic!("{draws} draws cost a try");
        };
        world.execute(id, images);
        assert!(*world.shown().bytes == world.seen, "{draws} draws");
    }
    // Tiles at the edge count for what is inside the window.
    let id = world.ready(None);
    let _held = world.runtime.hold_present_copy_for_test(id);
    world.runtime.software_buffers.images_for_present(PIXMAP, WINDOW);
    put(&mut world, WINDOW, WHOLE);
    let carried = world.runtime.software_buffers.changed_meanwhile();
    assert_eq!(carried, 1100 * (1920 * 4 + 32));
}

/// A window over the presented one while the copy is made, before it, or gone
/// again: what is hidden keeps its pixels, and a change of it costs a try.
#[test]
fn what_hides_the_window_is_part_of_the_copy() {
    let [top, over] = [0x500030, 0x500031].map(|window| crate::XResourceId::new(window, 1));
    for (covered_before, changed) in [(true, false), (false, true), (true, true)] {
        let mut worlds = [(); 2].map(|()| {
            let mut world = World::new(1);
            world.window(top, 2);
            world.window(over, 3);
            world.child(WINDOW, top, 0);
            put(&mut world, top, WHOLE);
            if covered_before {
                world.child(over, top, 700);
                put(&mut world, over, part(0, 0, 1920, 400));
            }
            world.write(SEGMENT, 2);
            world
        });
        let change = |world: &mut World| {
            // Drawn in meanwhile, over the video and beside it.
            if covered_before {
                paint(world, over, part(100, 5, 300, 9), 7);
            }
            put(world, top, part(0, 0, 3, 3));
            if changed && covered_before {
                world.runtime.unmap_window(NS, over).unwrap();
                world.receive();
            } else if changed {
                world.child(over, top, 700);
            }
        };
        let [aside, locked] = &mut worlds;
        let id = aside.ready(None);
        aside.start(id);
        change(aside);
        let mut step = aside.next_answer(id);
        assert_eq!(aside.tries(), changed.then_some(2), "covered {covered_before}, changed {changed}");
        if changed {
            step = aside.next_answer(id);
        }
        let XPresentCopyStep::Execute(images @ Some(_)) = step else { panic!("{step:?}") };
        aside.execute(id, images);
        let id = locked.ready(None);
        change(locked);
        locked.execute(id, None);
        let shown = |world: &World| world.runtime.software_buffers.presentation_snapshot(top).unwrap().bytes.clone();
        assert!(shown(aside) == shown(locked), "covered {covered_before}, changed {changed}");
        assert!(*shown(aside) == aside.seen, "what a receiver shows");
        let hidden = (700 * 1920 + 50) * 4;
        assert_eq!(aside.seen[hidden] == 2, covered_before == changed, "the covered part");
    }
}

/// It needs no worker, and takes no turn.
#[test]
fn a_large_present_nobody_can_see_is_not_copied() {
    let mut world = World::new(1);
    let top = crate::XResourceId::new(0x500030, 1);
    world.window(top, 2);
    world.runtime.set_window_parent(NS, WINDOW, top).unwrap();
    let id = world.ready(None);
    assert!(matches!(world.step(id), XPresentCopyStep::Execute(None)));
    assert!(world.execute(id, None).is_empty());
}

/// Only what is inside the shape of a window above hides the one below.
#[test]
fn a_shaped_window_above_hides_no_more_than_its_shape() {
    let mut world = World::new(5);
    let [top, over] = [0x500030, 0x500031].map(|window| crate::XResourceId::new(window, 1));
    world.window(top, 2);
    world.window(over, 3);
    world.child(WINDOW, top, 0);
    world.child(over, top, 100);
    let _ = shape(&mut world, over, vec![part(50, 20, 300, 30)]);
    put(&mut world, top, WHOLE);
    let before = world.seen.clone();
    let id = world.ready(None);
    world.execute(id, None);
    for (at, (now, before)) in world.seen.chunks_exact(4).zip(before.chunks_exact(4)).enumerate() {
        let (x, y) = (at as i32 % 1920, at as i32 / 1920);
        let hidden = (50..350).contains(&x) && (120..150).contains(&y);
        assert_eq!(now[0], if hidden { before[0] } else { 5 }, "{x},{y}");
    }
}
