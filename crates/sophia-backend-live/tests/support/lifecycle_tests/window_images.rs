//! An application's window image through intake, composition, custody and the
//! supplied flips of both mirror heads, to its one outcome and its release.
use super::presentation_instances::rect;
use super::*;
use sophia_engine::WindowImageQueue;
use sophia_protocol::NamespaceId;
use sophia_runtime::{
    EngineInstance, WindowImageCustody, WindowImageDamage, WindowImageId, WindowImageLayout,
    WindowImageRef, WindowImageStorage, WindowImages,
};
use std::sync::atomic::{AtomicUsize, Ordering};

/// What Session does for one window: a ring's two private images.
pub(super) struct App {
    pub window: SurfaceId,
    images: WindowImages,
    released: std::sync::Arc<AtomicUsize>,
    free: Vec<WindowImageStorage>,
    held: Vec<WindowImageCustody>,
    frame: u64,
}

impl App {
    pub fn new(raw: u32) -> Self {
        let window = SurfaceId::new(raw, 1);
        let released = std::sync::Arc::new(AtomicUsize::new(0));
        let count = released.clone();
        let images = WindowImages::new(window, move || {
            count.fetch_add(1, Ordering::Relaxed);
        });
        let free = (0..2)
            .map(|_| images.reserve(64 * 64 * 4, Box::new(())).ok().unwrap())
            .collect();
        Self {
            window,
            images,
            released,
            free,
            held: Vec::new(),
            frame: 0,
        }
    }

    fn released(&self) -> usize {
        self.released.load(Ordering::Relaxed)
    }

    /// A new frame, all of one value, or None while both images are read.
    pub fn draw(
        &mut self,
        engine: EngineInstance,
        (width, height): (i32, i32),
        value: u8,
    ) -> Option<WindowImageRef> {
        for custody in std::mem::take(&mut self.held) {
            match custody.reclaim() {
                Ok(storage) => self.free.push(storage),
                Err(custody) => self.held.push(custody),
            }
        }
        let mut storage = self.free.pop()?;
        storage.bytes_mut().fill(value);
        self.frame += 1;
        let mut custody = storage
            .accept(WindowImageLayout {
                frame: self.frame,
                size: Size { width, height },
                stride: width as u32 * 4,
                format: 2,
            })
            .ok()
            .unwrap();
        let image = custody.reference(
            engine,
            WindowImageDamage {
                rect: rect(0, 0, width, height),
                since: self.frame.checked_sub(1).filter(|frame| *frame > 0),
            },
        );
        self.held.push(custody);
        image
    }
}

struct Desk {
    outputs: Vec<HeadlessOutput>,
    runtime: LiveProductionVisualRuntime,
    scene: LiveProductionCpuScene,
    target: MirroredTarget,
    groups: WindowImageGroups,
    queue: WindowImageQueue,
    engine: EngineInstance,
    /// The windows that are placed, the lowest first.
    places: Vec<(SurfaceId, Rect)>,
}

impl Desk {
    fn new(outputs: &[HeadlessOutput]) -> Self {
        let mut runtime = LiveProductionVisualRuntime::new(outputs, None).unwrap();
        let mut target = MirroredTarget::new(outputs);
        target.track_retirements();
        for output in outputs {
            runtime.outputs.mark_native_initialized(output.id).unwrap();
        }
        let engine = EngineInstance::next().unwrap();
        Self {
            outputs: outputs.to_vec(),
            runtime,
            scene: LiveProductionCpuScene::new(outputs[0].size),
            target,
            groups: WindowImageGroups::default(),
            queue: WindowImageQueue::new(engine),
            engine,
            places: Vec::new(),
        }
    }

    fn open(&mut self, app: &App, place: Rect) {
        self.queue.open(app.window);
        self.places.push((app.window, place));
    }

    fn at(&self, window: SurfaceId) -> WindowImagePlacement {
        WindowImagePlacement {
            place: self.places.iter().find(|(id, _)| *id == window).unwrap().1,
            density_millis: 1_000,
            namespace: NamespaceId::from_raw(1),
        }
    }

    fn cycle(&mut self, groups: Vec<LiveProductionAuthorityGroup>, native: bool) {
        let layout = self
            .places
            .iter()
            .enumerate()
            .map(|(rank, (surface, geometry))| LayerSnapshot {
                translation: None,
                surface: *surface,
                authority_local_id: None,
                namespace: None,
                stack_rank: rank as u32,
                geometry: *geometry,
                source: BufferSource::None,
                source_size: Size {
                    width: geometry.width,
                    height: geometry.height,
                },
                damage: Region::single(*geometry),
                opacity: 1.0,
                crop: None,
                transform: Transform::IDENTITY,
                generation: 1,
                resize_sync: ResizeSyncCapability::ImplicitOnly,
                output: Some(self.outputs[0].id),
                input_region: None,
            })
            .collect::<Vec<_>>();
        let batch = LiveProductionAuthorityBatch {
            groups,
            dma_buf_registrations: vec![],
            fence_registrations: vec![],
            released_dma_bufs: vec![],
            released_fences: vec![],
        };
        self.runtime
            .run_cpu_cycle_on_target(
                LiveProductionCycleRequest {
                    batch: &batch,
                    scene: &mut self.scene,
                    raised_surface: None,
                    focused_surface: None,
                    cursor_presentation: LiveProductionCursorPresentation::Software(None),
                    defer_frame: false,
                    output_descriptors: &self.outputs,
                    native_scanout: None,
                    wm_update: None,
                    presentation_layout: &layout,
                    geometry_routed_surfaces: &[],
                    chrome_surfaces: &[],
                    indicator_publication: None,
                    staged_cpu_buffer_handles: &[],
                },
                native.then_some(&mut self.target),
            )
            .unwrap();
    }

    /// Takes one image in, as Session's owner loop does, and runs a cycle.
    fn show(&mut self, image: WindowImageRef, native: bool) -> WindowImageId {
        let id = image.id();
        self.queue.accept(image).unwrap();
        let used = self.queue.use_next(id.window, true).unwrap();
        let group = self.groups.image(used, self.at(id.window)).unwrap();
        self.cycle(vec![group], native);
        id
    }

    /// Shows the used image of a window once more.
    fn show_again(&mut self, window: SurfaceId) {
        let image = self.queue.current(window).unwrap().clone();
        let group = self.groups.again(image, self.at(window)).unwrap();
        self.cycle(vec![group], true);
    }

    fn stage(&mut self) -> bool {
        self.runtime
            .stage_software_present_frame(&mut self.target, self.outputs[0].id)
            .unwrap()
    }

    /// Renders and submits what waits for an output.
    fn submit(&mut self, output: OutputId) {
        self.target.install(output).unwrap();
        self.target.prepare(output);
    }

    fn flip(&mut self, output: OutputId, head: usize) {
        self.target.completion_inputs.push_back((output, head));
        self.runtime
            .retire_native_output_on_target(&mut self.target, output, false)
            .unwrap();
    }

    fn outcomes(&mut self) -> Vec<WindowImageOutcome> {
        let mut outcomes = Vec::new();
        self.runtime.drain_window_images_into(&mut outcomes);
        for outcome in &outcomes {
            if let WindowImageOutcome::Shown { image, .. } = outcome {
                self.queue.shown(*image);
            }
        }
        // Whatever happened, X hears nothing of a window image.
        assert!(self.runtime.present_feedback.is_empty());
        // The layout is told of the exact candidate, once for each shown image.
        let mut retired = Vec::new();
        self.runtime
            .drain_retired_software_presents_into(&mut retired)
            .unwrap();
        let retired = retired.iter().map(|retired| {
            assert!(retired.candidate.transaction.raw() >= WINDOW_IMAGE_TRANSACTIONS);
            retired.candidate.surface
        });
        let shown = outcomes.iter().filter_map(|outcome| match outcome {
            WindowImageOutcome::Shown { image, .. } => Some(image.window),
            WindowImageOutcome::Discarded(_) => None,
        });
        assert!(retired.eq(shown));
        outcomes
    }

    /// Everything that is staged reaches its screens.
    fn present(&mut self) -> Vec<WindowImageOutcome> {
        assert!(self.stage());
        for output in self.outputs.clone() {
            if self.target.queue.pending(output.id) {
                self.submit(output.id);
                self.flip(output.id, 1);
                self.flip(output.id, 0);
            }
        }
        self.outcomes()
    }

    /// Where the first head's waiting frame draws the image of this value.
    fn placement(&self, value: u8) -> sophia_renderer_live::LiveCompositionPlacement {
        let Some(crate::PendingRenderedFrame::Mixed(frame, _)) = &self.target.heads[0].pending
        else {
            panic!("a composed frame waits for its renderer");
        };
        frame
            .layers
            .iter()
            .find_map(|layer| match layer {
                LiveOwnedMixedCompositionLayer::Cpu { buffer, placement }
                    if buffer.bytes[0] == value =>
                {
                    Some(*placement)
                }
                _ => None,
            })
            .unwrap()
    }

    fn pixel(&mut self, x: usize, y: usize) -> u8 {
        let frames = self.scene.frames_for_outputs(&self.outputs).unwrap();
        frames[0].frame.bytes[y * frames[0].frame.stride as usize + x * 4]
    }
}

fn shown(outcomes: &[WindowImageOutcome]) -> Vec<WindowImageId> {
    outcomes
        .iter()
        .map(|outcome| match outcome {
            WindowImageOutcome::Shown { image, .. } => *image,
            WindowImageOutcome::Discarded(image) => panic!("{image:?} was discarded"),
        })
        .collect()
}

fn one() -> Vec<HeadlessOutput> {
    vec![outputs()[0]]
}

#[test]
fn a_window_image_is_shown_when_its_clock_head_flips_and_not_before() {
    let mut desk = Desk::new(&one());
    let output = desk.outputs[0].id;
    let mut app = App::new(61);
    desk.open(&app, rect(4, 4, 16, 16));
    let image = app.draw(desk.engine, (16, 16), 90).unwrap();
    let pixels = image.bytes().as_ptr();
    let id = desk.show(image, true);
    assert!(desk.outcomes().is_empty());
    assert_eq!(desk.pixel(4, 4), 90);
    assert_eq!(desk.pixel(20, 4), 0);
    assert!(desk.stage());
    desk.target.install(output).unwrap();
    // Every head's frame reads the image itself.
    for head in &desk.target.heads {
        let Some(crate::PendingRenderedFrame::Mixed(frame, _)) = &head.pending else {
            panic!("a composed frame waits for its renderer");
        };
        assert!(frame.layers.iter().any(|layer| matches!(
            layer,
            LiveOwnedMixedCompositionLayer::Cpu { buffer, .. }
                if buffer.bytes.as_ptr() == pixels
        )));
    }
    desk.target.prepare(output);
    assert!(desk.outcomes().is_empty());
    desk.flip(output, 1);
    assert!(desk.outcomes().is_empty(), "the clock head has not flipped");
    desk.target.refresh = Some(7);
    desk.flip(output, 0);
    let outcomes = desk.outcomes();
    let [
        WindowImageOutcome::Shown {
            image,
            time_usec,
            refresh_count,
        },
    ] = outcomes[..]
    else {
        panic!("one image was shown: {outcomes:?}");
    };
    assert_eq!(image, id);
    // The device gives its nth completion the time n milliseconds.
    assert_eq!((time_usec, refresh_count), (2_000, 7));
    assert_eq!(app.released(), 0, "it is still on screen");
    desk.target.teardown();
}

#[test]
fn a_window_image_waits_for_every_output_of_its_frames() {
    let mut desk = Desk::new(&outputs());
    let [first, second] = outputs().map(|output| output.id);
    let mut app = App::new(62);
    desk.open(&app, rect(0, 0, 16, 16));
    let image = app.draw(desk.engine, (16, 16), 90).unwrap();
    let id = desk.show(image, true);
    assert!(desk.stage());
    for output in [first, second] {
        desk.submit(output);
    }
    for head in [1, 0] {
        desk.flip(first, head);
    }
    assert!(desk.outcomes().is_empty(), "the second output is late");
    for head in [1, 0] {
        desk.flip(second, head);
    }
    assert_eq!(shown(&desk.outcomes()), [id]);
    desk.target.teardown();
}

/// The ring has two images. The one shown before is released when its
/// successor's frame replaces it, in time to draw the next refresh with it.
#[test]
fn an_application_that_draws_at_each_flip_shows_a_new_frame_every_refresh() {
    let mut desk = Desk::new(&one());
    let output = desk.outputs[0].id;
    let mut app = App::new(63);
    desk.open(&app, rect(0, 0, 16, 16));
    for refresh in 1..=120_u64 {
        let image = app
            .draw(desk.engine, (16, 16), refresh as u8)
            .unwrap_or_else(|| panic!("no image is free to draw refresh {refresh}"));
        let id = desk.show(image, true);
        assert_eq!(id.frame, refresh);
        assert!(desk.stage(), "nothing may hold refresh {refresh} back");
        desk.submit(output);
        // The display goes on by one refresh, whoever is ready for it.
        desk.target.refresh = Some(refresh);
        desk.flip(output, 1);
        desk.flip(output, 0);
        let outcomes = desk.outcomes();
        let [
            WindowImageOutcome::Shown {
                image,
                refresh_count,
                ..
            },
        ] = outcomes[..]
        else {
            panic!("refresh {refresh} ended with {outcomes:?}");
        };
        assert_eq!(image, id);
        assert_eq!(refresh_count, refresh, "a refresh was skipped");
        assert_eq!(app.released() as u64, refresh - 1);
    }
    assert_eq!(app.images.outstanding(), 2);
    desk.target.teardown();
}

#[test]
fn a_discarded_image_is_shown_once_when_it_is_submitted_again() {
    #[derive(Debug, PartialEq)]
    enum Cause {
        NoOutput,
        Suspended,
        FramesThrownAway,
        NotStaged,
        Hidden,
    }
    for cause in [
        Cause::NoOutput,
        Cause::Suspended,
        Cause::FramesThrownAway,
        Cause::NotStaged,
        Cause::Hidden,
    ] {
        let mut desk = Desk::new(&one());
        let output = desk.outputs[0].id;
        let mut app = App::new(64);
        let place = rect(0, 0, 16, 16);
        desk.open(&app, place);
        if cause == Cause::Hidden {
            desk.places[0].1 = rect(200, 200, 16, 16);
        }
        desk.runtime.native_suspended = cause == Cause::Suspended;
        let image = app.draw(desk.engine, (16, 16), 90).unwrap();
        let native = !matches!(cause, Cause::NoOutput | Cause::Suspended);
        let id = desk.show(image, native);
        let outcomes = match cause {
            Cause::NoOutput | Cause::Suspended => desk.outcomes(),
            Cause::NotStaged => {
                desk.runtime.reject_software_presents();
                desk.outcomes()
            }
            Cause::FramesThrownAway => {
                assert!(desk.stage());
                desk.runtime.reject_software_presents();
                // The device goes too, and with it what was to be flipped.
                desk.target.queue.clear();
                desk.outcomes()
            }
            Cause::Hidden => desk.present(),
        };
        // Session submits it again at the next retirement. Only a frame that
        // reached its screen is one; for the others Session has a time limit.
        assert_eq!(
            desk.runtime.native_retirements() > 0,
            cause == Cause::Hidden,
            "{cause:?}"
        );
        assert_eq!(outcomes, [WindowImageOutcome::Discarded(id)], "{cause:?}");
        assert_eq!(app.released(), 0, "{cause:?}: the use stands");

        desk.runtime.native_suspended = false;
        desk.places[0].1 = place;
        desk.show_again(app.window);
        // Moving the window back may have queued a repaint before it.
        if !desk.stage() {
            desk.submit(output);
            desk.flip(output, 1);
            desk.flip(output, 0);
            assert!(desk.outcomes().is_empty(), "{cause:?}");
            assert!(desk.stage(), "{cause:?}");
        }
        desk.submit(output);
        desk.flip(output, 1);
        desk.flip(output, 0);
        assert_eq!(shown(&desk.outcomes()), [id], "{cause:?}");
        desk.cycle(vec![], true);
        assert!(desk.outcomes().is_empty(), "{cause:?}: exactly once");
        desk.target.teardown();
    }
}

#[test]
fn an_image_whose_frame_was_composed_is_shown_though_its_window_is_hidden_since() {
    let mut desk = Desk::new(&one());
    let output = desk.outputs[0].id;
    let mut app = App::new(65);
    desk.open(&app, rect(0, 0, 16, 16));
    let image = app.draw(desk.engine, (16, 16), 90).unwrap();
    let id = desk.show(image, true);
    assert!(desk.stage());
    desk.submit(output);
    let places = std::mem::take(&mut desk.places);
    desk.cycle(vec![], true);
    desk.flip(output, 1);
    desk.flip(output, 0);
    assert_eq!(shown(&desk.outcomes()), [id]);
    desk.places = places;
    desk.target.teardown();
}

#[test]
fn a_closed_window_ends_its_use_once_and_releases_after_the_last_frame() {
    let mut desk = Desk::new(&one());
    let output = desk.outputs[0].id;
    let mut app = App::new(66);
    desk.open(&app, rect(0, 0, 16, 16));
    let image = app.draw(desk.engine, (16, 16), 90).unwrap();
    let id = desk.show(image, true);
    assert!(desk.stage());
    desk.target.install(output).unwrap();

    desk.queue.close(app.window);
    desk.places.clear();
    let closed = desk.groups.closed(app.window);
    desk.cycle(vec![closed], true);
    assert_eq!(app.released(), 0, "a frame still reads it");
    desk.target.prepare(output);
    desk.flip(output, 1);
    desk.flip(output, 0);
    assert_eq!(shown(&desk.outcomes()), [id]);
    // The desktop without the window.
    while desk.target.queue.pending(output) {
        desk.submit(output);
        desk.flip(output, 1);
        desk.flip(output, 0);
    }
    assert!(desk.outcomes().is_empty());
    assert!(desk.runtime.committed_surfaces().is_empty());
    assert_eq!(app.released(), 1, "once, with its last frame");
    desk.target.teardown();
}

#[test]
fn the_newest_image_of_an_ended_runtime_goes_to_the_next_with_full_damage() {
    let mut desk = Desk::new(&one());
    let output = desk.outputs[0].id;
    let mut app = App::new(67);
    desk.open(&app, rect(0, 0, 16, 16));
    let first = app.draw(desk.engine, (16, 16), 30).unwrap();
    desk.show(first, true);
    assert_eq!(desk.present().len(), 1);
    let second = app.draw(desk.engine, (16, 16), 60).unwrap();
    desk.show(second, true);
    assert!(desk.stage());
    desk.submit(output);
    // The screen has its own copy of the first; nothing reads it any more.
    assert_eq!(app.released(), 1, "the second is in flight");

    let Desk {
        runtime,
        scene,
        mut target,
        queue,
        ..
    } = desk;
    target.teardown();
    drop((runtime, scene, target, queue));
    assert_eq!(app.released(), 2, "nothing of the old Engine reads them");

    let mut desk = Desk::new(&one());
    desk.open(&app, rect(0, 0, 16, 16));
    let newest = app
        .held
        .iter_mut()
        .max_by_key(|custody| custody.layout().frame)
        .unwrap()
        .reference(
            desk.engine,
            WindowImageDamage {
                rect: rect(0, 0, 1, 1),
                since: Some(1),
            },
        )
        .expect("no reader is left");
    let id = newest.id();
    desk.queue.accept(newest).unwrap();
    let used = desk.queue.use_next(app.window, true).unwrap();
    assert_eq!((id.frame, used.damage), (2, None));
    let group = desk.groups.image(used, desk.at(app.window)).unwrap();
    assert_eq!(
        group.transactions[0].content.variants()[0].damage,
        Region::single(rect(0, 0, 16, 16))
    );
    desk.cycle(vec![group], true);
    assert_eq!(desk.pixel(15, 15), 60);
    assert_eq!(shown(&desk.present()), [id]);
    desk.target.teardown();
}

#[test]
fn an_image_of_another_size_is_cut_at_its_window_and_never_scaled() {
    let mut desk = Desk::new(&one());
    let output = desk.outputs[0].id;
    let (mut left, mut right) = (App::new(68), App::new(69));
    // The one drawn last is the one that could cover the other.
    desk.open(&right, rect(16, 0, 16, 16));
    desk.open(&left, rect(0, 0, 32, 16));
    desk.places[0].1 = rect(32, 0, 16, 16);
    let image = right.draw(desk.engine, (16, 16), 50).unwrap();
    desk.show(image, true);
    desk.present();
    let image = left.draw(desk.engine, (32, 16), 90).unwrap();
    desk.show(image, true);
    desk.present();
    assert_eq!((desk.pixel(31, 0), desk.pixel(32, 0)), (90, 50));

    // The layout gives half of the left window away. Its image stays.
    desk.places[0].1 = rect(16, 0, 16, 16);
    desk.places[1].1 = rect(0, 0, 16, 16);
    desk.cycle(vec![], true);
    desk.target.install(output).unwrap();
    let moved = desk.placement(90);
    assert_eq!(moved.target, rect(0, 0, 32, 16), "at its own size");
    assert_eq!(moved.clip, Some(rect(0, 0, 16, 16)), "within its place");
    desk.target.prepare(output);
    desk.flip(output, 1);
    desk.flip(output, 0);
    desk.show_again(left.window);
    assert_eq!((desk.pixel(15, 0), desk.pixel(16, 0)), (90, 50));
    assert!(desk.stage());
    desk.target.install(output).unwrap();
    let placement = desk.placement(90);
    assert_eq!(placement.target, rect(0, 0, 32, 16), "at its own size");
    assert_eq!(placement.clip, Some(rect(0, 0, 16, 16)), "within its place");
    desk.target.prepare(output);
    desk.flip(output, 1);
    desk.flip(output, 0);
    desk.outcomes();

    // An image smaller than its window leaves the rest to what is behind.
    let image = left.draw(desk.engine, (8, 8), 70).unwrap();
    desk.show(image, true);
    assert_eq!(
        (desk.pixel(7, 7), desk.pixel(8, 7), desk.pixel(7, 8)),
        (70, 0, 0)
    );
    desk.present();
    desk.target.teardown();
}

#[test]
fn a_window_whose_image_ends_off_screen_is_not_shown() {
    let mut desk = Desk::new(&one());
    let mut app = App::new(71);
    // Four columns of the window are on screen, and none of its image.
    desk.open(&app, rect(-12, 0, 16, 16));
    let image = app.draw(desk.engine, (8, 8), 90).unwrap();
    let id = desk.show(image, true);
    assert_eq!(desk.present(), [WindowImageOutcome::Discarded(id)]);
    desk.target.teardown();
}

#[test]
fn a_window_image_that_cannot_be_placed_comes_back() {
    let engine = EngineInstance::next().unwrap();
    let mut app = App::new(70);
    let mut groups = WindowImageGroups::default();
    let image = app.draw(engine, (15, 16), 1).unwrap();
    let at = |place, density_millis| WindowImagePlacement {
        place,
        density_millis,
        namespace: NamespaceId::from_raw(1),
    };
    let place = rect(0, 0, 16, 16);
    let image = groups
        .again(image, at(rect(0, 0, 0, 16), 1_000))
        .unwrap_err();
    let image = groups.again(image, at(place, 0)).unwrap_err();
    let image = groups.again(image, at(place, 2_000)).unwrap_err();
    assert_eq!(app.released(), 0);
    let group = groups.again(image, at(place, 1_000)).unwrap();
    assert_eq!(group.transaction.raw(), WINDOW_IMAGE_TRANSACTIONS);
    drop(group);
    assert_eq!(app.released(), 1);
}

/// Session sends the transaction and the Present through admission and keeps
/// the pixels. The layout may place the window anew meanwhile.
#[test]
fn a_group_goes_through_the_layout_in_two_parts_and_ends_once_either_way() {
    for superseded in [false, true] {
        let mut desk = Desk::new(&one());
        // The empty desktop that a session starts with.
        desk.cycle(vec![], false);
        let mut app = App::new(73);
        desk.open(&app, rect(0, 0, 16, 16));
        let image = app.draw(desk.engine, (16, 16), 90).unwrap();
        let id = image.id();
        desk.queue.accept(image).unwrap();
        let used = desk.queue.use_next(app.window, true).unwrap();
        let mut kept = desk.groups.image(used, desk.at(app.window)).unwrap();
        let numbers = WINDOW_IMAGE_TRANSACTIONS..WINDOW_IMAGE_TRANSACTIONS + (1 << 61);
        assert!(numbers.contains(&kept.transaction.raw()));
        let mut transactions = std::mem::take(&mut kept.transactions);
        let mut presents = std::mem::take(&mut kept.software_present_submissions);
        assert_eq!((transactions.len(), presents.len()), (1, 1));
        assert_eq!(app.released(), 0, "the kept part holds the image");

        desk.places[0].1 = rect(20, 4, 8, 8);
        transactions[0].target_geometry = desk.places[0].1;
        presents[0].superseded = superseded;
        kept.transactions = transactions;
        kept.software_present_submissions = presents;
        desk.cycle(vec![kept], true);
        if superseded {
            assert_eq!(desk.outcomes(), [WindowImageOutcome::Discarded(id)]);
            assert!(desk.runtime.committed_surfaces().is_empty());
            desk.show_again(app.window);
        }
        assert_eq!(
            [(19, 4), (20, 4), (27, 11), (28, 4), (20, 12)].map(|(x, y)| desk.pixel(x, y)),
            [0, 90, 90, 0, 0],
            "cut at its new place"
        );
        // A frame of the changed layout may have to go first.
        for _ in 0..2 {
            desk.stage();
            let output = desk.outputs[0].id;
            if desk.target.queue.pending(output) {
                desk.submit(output);
                desk.flip(output, 1);
                desk.flip(output, 0);
            }
        }
        assert_eq!(shown(&desk.outcomes()), [id]);
        desk.target.teardown();
    }
}

#[test]
fn only_a_frame_with_a_window_image_asks_for_the_clock_that_its_count_comes_from() {
    let outputs = outputs();
    let mut desk = Desk::new(&outputs);
    let mut app = App::new(68);
    desk.open(&app, rect(4, 4, 16, 16));
    // The same frame as X would submit it.
    let image = app.draw(desk.engine, (16, 16), 90).unwrap();
    desk.queue.accept(image).unwrap();
    let used = desk.queue.use_next(app.window, true).unwrap();
    let at = desk.at(app.window);
    let mut group = desk.groups.image(used, at).unwrap();
    group.software_present_submissions[0].window_image = None;
    desk.cycle(vec![group], true);
    assert!(desk.stage());
    assert!(desk.target.clock_starts.is_empty());
    for output in outputs.iter().map(|output| output.id) {
        if desk.target.queue.pending(output) {
            desk.submit(output);
            desk.flip(output, 1);
            desk.flip(output, 0);
        }
    }
    assert!(desk.runtime.present_feedback.pop_front().is_some());
    desk.runtime
        .drain_retired_software_presents_into(&mut Vec::new())
        .unwrap();
    // The output whose flip the application is told of, before the frame goes.
    desk.show_again(app.window);
    assert!(desk.stage());
    assert_eq!(desk.target.clock_starts, [outputs[0].id]);
    desk.target.teardown();
}
