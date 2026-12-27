//! t364: the remote picture is composed beside a covered desktop. The heads,
//! their proof and local input never learn of it, and doubt yields no frame.
use super::*;

const LEFT: SurfaceId = SurfaceId::new(5, 1);
const RIGHT: SurfaceId = SurfaceId::new(6, 1);

struct Locked {
    output: OutputId,
    runtime: LiveProductionVisualRuntime,
    scene: LiveProductionCpuScene,
    target: MirroredTarget,
    notice: LiveSessionNotice,
}

impl Drop for Locked {
    fn drop(&mut self) {
        self.target.teardown();
    }
}

impl Locked {
    /// Two overlapping windows, one running past the edge, under lock 1.
    fn new(outputs: &[HeadlessOutput]) -> Self {
        let output = outputs[0].id;
        let mut runtime = LiveProductionVisualRuntime::new(outputs, None).unwrap();
        let mut scene = LiveProductionCpuScene::new(outputs[0].size);
        commit_cpu_surface(&mut runtime, &mut scene, LEFT, 55, 1, rect(0, 0, 100, 80));
        commit_cpu_surface(
            &mut runtime,
            &mut scene,
            RIGHT,
            66,
            1,
            rect(60, 20, 300, 40),
        );
        commit_cpu_surface(
            &mut runtime,
            &mut scene,
            RIGHT,
            66,
            2,
            rect(60, 20, 300, 40),
        );
        runtime.presentation_order = vec![LEFT, RIGHT];
        runtime.surface_outputs = [(LEFT, output), (RIGHT, output)].into();
        let mut locked = Self {
            output,
            runtime,
            scene,
            target: MirroredTarget::new(outputs),
            notice: line(1),
        };
        locked
            .runtime
            .set_session_lock_on(Some(cover(1)), &locked.scene, Some(&mut locked.target))
            .unwrap();
        locked.show(outputs);
        locked.install();
        locked.show(outputs);
        locked
    }

    fn install(&mut self) {
        self.runtime
            .set_session_notice_on(Some(self.notice.clone()), &self.scene, &mut self.target)
            .unwrap();
    }

    fn show(&mut self, outputs: &[HeadlessOutput]) {
        for output in outputs {
            self.target.install(output.id).unwrap();
            self.target.prepare(output.id);
            self.target.flip(output.id, 0);
            self.target.flip(output.id, 1);
        }
        self.runtime.publish_presented_input_layers(&self.target);
    }

    fn cover(&self) -> LiveSessionLockCoverage {
        self.runtime.session_lock_coverage_on(&self.target).unwrap()
    }

    fn begin(&mut self) -> Option<LiveLockedOffscreen> {
        let cover = self.cover();
        self.runtime.begin_locked_offscreen_on(
            &self.target,
            &self.notice,
            self.target.owner.raw(),
            cover,
        )
    }

    fn compose(
        &mut self,
        offscreen: &mut LiveLockedOffscreen,
    ) -> Result<LiveLockedOffscreenFrame, LiveLockedOffscreenRefusal> {
        self.runtime
            .compose_locked_offscreen_on(&self.target, &self.scene, offscreen)
    }

    /// The left window again, over `source`, whose own size is `size`.
    fn recommit(&mut self, source: BufferSource, size: Size, geometry: Rect) {
        let transaction = SurfaceTransaction {
            transaction: TransactionId::from_raw(90_000),
            authority: AuthorityKind::SophiaX,
            surface: LEFT,
            namespace: None,
            target_geometry: geometry,
            presentation_extent: size,
            content: SurfaceContentSet::singleton(source, size),
            damage: Region::default(),
            readiness: SurfaceTransactionReadiness::Ready,
            timeout_msec: 250,
            previous_committed_generation: 1,
            input_region: None,
        };
        self.runtime
            .prepare_authority_transactions(transaction.transaction, &[transaction], &[])
            .unwrap();
        let state = self
            .runtime
            .committed_surfaces()
            .iter()
            .find(|state| state.surface == LEFT)
            .unwrap();
        assert_eq!((state.buffer(), state.geometry), (source, geometry));
    }
}

fn line(epoch: u64) -> LiveSessionNotice {
    LiveSessionNotice::lock_activity(
        SessionLockEpoch::from_raw(epoch).unwrap(),
        "Locked | Pause to stop".into(),
    )
    .unwrap()
}

fn single() -> [HeadlessOutput; 1] {
    [HeadlessOutput {
        id: OutputId::from_raw(1),
        size: Size {
            width: 320,
            height: 100,
        },
        scale: 1,
    }]
}

fn pixel(image: &LiveCpuComposedFrame, x: usize, y: usize) -> u8 {
    image.bytes[y * image.stride as usize + x * 4]
}

fn refusal(result: Result<LiveLockedOffscreenFrame, LiveLockedOffscreenRefusal>) -> &'static str {
    match result {
        Err(LiveLockedOffscreenRefusal::Unavailable(reason)) => reason,
        Err(LiveLockedOffscreenRefusal::Ended) => "ended",
        Ok(_) => "composed",
    }
}

#[test]
fn the_picture_matches_its_routes_and_leaves_the_heads_covered() {
    let mut desk = Locked::new(&single());
    let mut offscreen = desk.begin().unwrap();
    let physical = |desk: &Locked| {
        (
            desk.cover(),
            desk.target.queued_batches,
            desk.target.installed_heads,
            desk.target.serial,
            desk.target.queue.pending(desk.output),
            desk.scene.cpu_raster_count(),
            desk.scene.last_report().is_some(),
            desk.scene.cpu_cow_splits(),
        )
    };
    let before = physical(&desk);
    let local = desk.runtime.input_projections.clone();
    assert!(local[0].layers.is_empty(), "the heads show only the cover");

    let first = desk.compose(&mut offscreen).unwrap();
    assert_eq!(first.image.size, single()[0].size);
    // Front window over back window, clipped at the edge, black elsewhere.
    assert_eq!(pixel(&first.image, 10, 10), 40);
    assert_eq!(pixel(&first.image, 80, 30), 80);
    assert_eq!(pixel(&first.image, 319, 30), 80);
    assert_eq!(pixel(&first.image, 200, 90), 0);
    let shown = &first.projection;
    assert!(shown.frame_completed && !shown.policy_visible && shown.content.is_empty());
    assert_eq!((shown.output, shown.epoch), (desk.output, 1));
    assert_eq!(
        shown
            .layers
            .iter()
            .map(|layer| (layer.surface, layer.geometry))
            .collect::<Vec<_>>(),
        [(LEFT, rect(0, 0, 100, 80)), (RIGHT, rect(60, 20, 300, 40)),]
    );

    // New pixels keep the routes; a moved window replaces them.
    let geometry = rect(0, 0, 100, 80);
    commit_cpu_surface(&mut desk.runtime, &mut desk.scene, LEFT, 55, 2, geometry);
    let repainted = desk.compose(&mut offscreen).unwrap();
    assert_eq!(pixel(&repainted.image, 10, 10), 80);
    assert_eq!(repainted.projection.epoch, 1);
    let geometry = rect(0, 10, 100, 80);
    commit_cpu_surface(&mut desk.runtime, &mut desk.scene, LEFT, 55, 3, geometry);
    let moved = desk.compose(&mut offscreen).unwrap();
    assert_eq!(pixel(&moved.image, 10, 5), 0);
    assert_eq!(moved.projection.epoch, 2);
    assert_eq!(moved.projection.layers[0].geometry, geometry);

    assert_eq!(physical(&desk), before);
    assert_eq!(desk.runtime.input_projections, local);
    assert!(!draws_an_application(&output_list(
        &desk.runtime,
        desk.output
    )));
}

#[test]
fn a_scene_that_is_not_whole_yields_no_frame() {
    let size = Size {
        width: 100,
        height: 80,
    };
    let full = rect(0, 0, 100, 80);
    let cpu = |handle| BufferSource::CpuBuffer { handle };
    let missing = "a window has no resident CPU buffer";
    let place = "a window has an ambiguous place";
    let content = "a window's buffer is not its own content";
    type Change<'a> = Box<dyn Fn(&mut Locked) + 'a>;
    let cases: Vec<(&str, Change)> = vec![
        (missing, Box::new(|d| d.recommit(cpu(99), size, full))),
        (
            missing,
            Box::new(|d| d.recommit(BufferSource::DmaBuf { handle: 55 }, size, full)),
        ),
        (
            missing,
            Box::new(|d| d.runtime.presentation_order.push(SurfaceId::new(7, 1))),
        ),
        (place, Box::new(|d| d.runtime.presentation_order.push(LEFT))),
        (
            place,
            Box::new(|d| {
                d.runtime.surface_outputs.remove(&LEFT);
            }),
        ),
        (
            place,
            Box::new(|d| {
                d.runtime
                    .surface_outputs
                    .insert(LEFT, OutputId::from_raw(9));
            }),
        ),
        (
            place,
            Box::new(|d| {
                d.runtime.surface_metadata.remove(&LEFT);
            }),
        ),
        // Another window's buffer: first of the wrong size, then of its own.
        (content, Box::new(|d| d.recommit(cpu(66), size, full))),
        (
            content,
            Box::new(|d| {
                let geometry = rect(0, 0, 300, 40);
                let size = Size {
                    width: 300,
                    height: 40,
                };
                d.recommit(cpu(66), size, geometry);
            }),
        ),
        // Its next raster is resident before the commit that names it.
        (
            content,
            Box::new(|d| {
                d.recommit(cpu(55), size, rect(0, 0, 120, 80));
                d.scene
                    .apply_updates([LiveCpuBufferUpdate::Replace(LiveCpuBufferSource {
                        pixel_version: None,
                        handle: 55,
                        size: Size {
                            width: 120,
                            height: 80,
                        },
                        stride: 480,
                        format: LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888,
                        generation: 2,
                        bytes: std::sync::Arc::new(vec![40; 480 * 80]).into(),
                    })])
                    .unwrap();
            }),
        ),
        // Placed at a size it has not drawn yet.
        (
            content,
            Box::new(|d| d.recommit(cpu(55), size, rect(0, 0, 120, 80))),
        ),
        (
            "another layer owns the applications",
            Box::new(|d| {
                d.runtime.policy_presentation = Some(published(1, vec![], vec![], vec![]));
            }),
        ),
        (
            "another layer owns the applications",
            Box::new(|d| {
                d.runtime.descriptor_overlay = Some(DescriptorOverlayProjection {
                    output: d.output,
                    generation: 1,
                    geometry: rect(0, 0, 10, 10),
                    commands: vec![],
                    targets: vec![],
                });
            }),
        ),
    ];
    for (index, (expected, change)) in cases.into_iter().enumerate() {
        let mut desk = Locked::new(&single());
        let mut offscreen = desk.begin().unwrap();
        change(&mut desk);
        let result = desk.compose(&mut offscreen);
        assert_eq!(refusal(result), expected, "case {index}");
    }

    // The refusal lasts only as long as the doubt.
    let mut desk = Locked::new(&single());
    let mut offscreen = desk.begin().unwrap();
    let before = desk.compose(&mut offscreen).unwrap();
    desk.runtime.presentation_order.push(LEFT);
    assert!(desk.compose(&mut offscreen).is_err());
    desk.runtime.presentation_order.pop();
    let after = desk.compose(&mut offscreen).unwrap();
    assert!(after.projection.epoch > before.projection.epoch);

    // An overlay can arrive without an application production cycle.
    desk.runtime
        .check_locked_offscreen_on(&desk.target, &mut offscreen)
        .unwrap();
    desk.runtime.policy_presentation = Some(published(1, vec![], vec![], vec![]));
    assert!(matches!(
        desk.runtime
            .check_locked_offscreen_on(&desk.target, &mut offscreen),
        Err(LiveLockedOffscreenRefusal::Unavailable(_))
    ));
    desk.runtime.policy_presentation = None;
    assert!(desk.compose(&mut offscreen).unwrap().projection.epoch > after.projection.epoch);
}

#[test]
fn only_the_authorized_receipt_on_the_same_cover_starts_or_continues() {
    let mut desk = Locked::new(&single());
    let (owner, shown, notice) = (desk.target.owner.raw(), desk.cover(), desk.notice.clone());
    let mut heads = shown;
    heads.heads += 1;
    let mut epoch = shown;
    epoch.epoch = SessionLockEpoch::from_raw(2).unwrap();
    for (notice, owner, cover) in [
        (&line(1), owner, shown),
        (&notice, owner + 1, shown),
        (&notice, owner, heads),
        (&notice, owner, epoch),
    ] {
        assert!(
            desk.runtime
                .begin_locked_offscreen_on(&desk.target, notice, owner, cover)
                .is_none()
        );
    }
    assert!(desk.begin().is_some());

    let pair = single().map(|output| {
        [
            output,
            HeadlessOutput {
                id: OutputId::from_raw(2),
                ..output
            },
        ]
    });
    assert_eq!(
        desk.runtime.locked_offscreen_output().unwrap().0,
        desk.output
    );
    let mut two = Locked::new(&pair[0]);
    assert!(two.runtime.locked_offscreen_output().is_none());
    assert!(two.begin().is_none(), "one output only");

    type Change = fn(&mut Locked);
    let changes: [Change; 8] = [
        // The same request, reinstalled and shown again, is a new receipt.
        |d| {
            d.install();
            d.show(&single());
            assert!(d.begin().is_some());
        },
        |d| {
            d.runtime
                .set_session_notice_on(None, &d.scene, &mut d.target)
                .unwrap();
        },
        |d| {
            d.runtime
                .set_session_lock_on(Some(cover(2)), &d.scene, Some(&mut d.target))
                .unwrap();
        },
        |d| {
            d.runtime
                .set_session_lock_on(None, &d.scene, Some(&mut d.target))
                .unwrap();
        },
        |d| d.target.heads[1].target.target_generation += 1,
        |d| d.target.frame_service_available = false,
        |d| {
            d.target.recovering.insert(d.output);
        },
        |d| {
            d.runtime
                .outputs
                .replace_logical_viewports(&[(d.output, rect(10, 0, 320, 100))])
                .unwrap();
        },
    ];
    for (index, change) in changes.into_iter().enumerate() {
        let mut desk = Locked::new(&single());
        let mut offscreen = desk.begin().unwrap();
        assert!(desk.compose(&mut offscreen).is_ok());
        change(&mut desk);
        assert!(
            matches!(
                desk.runtime
                    .check_locked_offscreen_on(&desk.target, &mut offscreen),
                Err(LiveLockedOffscreenRefusal::Ended)
            ),
            "cached change {index}"
        );
        let result = desk.compose(&mut offscreen);
        assert_eq!(refusal(result), "ended", "change {index}");
    }

    // A failed observation cannot be waited out.
    let mut desk = Locked::new(&single());
    let mut offscreen = desk.begin().unwrap();
    desk.target.recovering.insert(desk.output);
    assert_eq!(refusal(desk.compose(&mut offscreen)), "ended");
    desk.target.recovering.clear();
    assert_eq!(refusal(desk.compose(&mut offscreen)), "ended");
}
