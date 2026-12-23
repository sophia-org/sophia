//! Focus moves after production has composed. Quiet clients draw nothing, so
//! the frame that shows the new focus has to come from the owner.
use super::presentation_instances::{commit_cpu_surface, output_list, rect};
use super::*;

pub(super) struct Desktop {
    pub(super) output: HeadlessOutput,
    pub(super) runtime: LiveProductionVisualRuntime,
    pub(super) scene: LiveProductionCpuScene,
    pub(super) windows: [SurfaceId; 2],
    pub(super) layout: Vec<LayerSnapshot>,
}

impl Desktop {
    pub(super) fn new() -> Self {
        Self::at([2, 34])
    }

    /// Two windows of one size, at these horizontal places.
    pub(super) fn at([left, right]: [i32; 2]) -> Self {
        let output = outputs()[0];
        let mut runtime = LiveProductionVisualRuntime::new(&[output], None).unwrap();
        let mut scene = LiveProductionCpuScene::new(output.size);
        runtime.set_surface_chrome_style(SurfaceChromeStyle {
            frame: SurfaceFrameStyle {
                width: 1,
                ..SurfaceFrameStyle::default()
            },
            ..SurfaceChromeStyle::default()
        });
        let windows = [SurfaceId::new(5, 1), SurfaceId::new(6, 1)];
        let layout = [(windows[0], 55, left), (windows[1], 66, right)]
            .into_iter()
            .enumerate()
            .map(|(rank, (surface, handle, x))| {
                let geometry = rect(x, 2, 28, 28);
                commit_cpu_surface(&mut runtime, &mut scene, surface, handle, 1, geometry);
                LayerSnapshot {
                    translation: None,
                    surface,
                    authority_local_id: None,
                    namespace: None,
                    stack_rank: rank as u32,
                    geometry,
                    source: BufferSource::CpuBuffer { handle },
                    source_size: Size {
                        width: geometry.width,
                        height: geometry.height,
                    },
                    damage: Region::empty(),
                    opacity: 1.0,
                    crop: None,
                    transform: Transform::IDENTITY,
                    generation: 1,
                    resize_sync: ResizeSyncCapability::ImplicitOnly,
                    output: Some(output.id),
                    input_region: None,
                }
            })
            .collect();
        Self {
            output,
            runtime,
            scene,
            windows,
            layout,
        }
    }

    /// The cycle an owner runs with no client work, cadence deferral included.
    pub(super) fn quiet_cycle(
        &mut self,
        focus: SurfaceId,
        target: Option<&mut MirroredTarget>,
    ) -> bool {
        let batch = LiveProductionAuthorityBatch {
            groups: vec![],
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
                    raised_surface: Some(focus),
                    focused_surface: Some(focus),
                    cursor_presentation: LiveProductionCursorPresentation::Software(None),
                    defer_frame: true,
                    output_descriptors: &[self.output],
                    native_scanout: None,
                    wm_update: None,
                    presentation_layout: &self.layout,
                    geometry_routed_surfaces: &[],
                    chrome_surfaces: &self.windows,
                    indicator_publication: None,
                    staged_cpu_buffer_handles: &[],
                },
                target,
            )
            .unwrap()
            .0
            .composed
    }

    /// The window whose frame the output's list draws in the focused color.
    fn framed_focus(&self) -> Vec<SurfaceId> {
        let focused = self.runtime.surface_chrome_style.frame.focused_color;
        output_list(&self.runtime, self.output.id)
            .borders()
            .filter(|border| border.color == focused)
            .filter_map(|border| match border.node {
                CompositorNodeId::SurfaceChrome {
                    surface,
                    role: SurfaceChromeRole::Frame,
                } => Some(surface),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn focus_moved_after_production_owes_one_frame_without_client_damage() {
    let mut desktop = Desktop::new();
    let [left, right] = desktop.windows;
    assert!(desktop.quiet_cycle(right, None));
    let before = desktop.runtime.take_chrome_set_observation().unwrap();
    assert!(!desktop.runtime.focus_frame_owed(Some(right)));
    // A focused popup has no frame of its own and leaves its owner's alone.
    assert!(!desktop.runtime.focus_frame_owed(Some(SurfaceId::new(9, 1))));

    assert!(desktop.runtime.focus_frame_owed(Some(left)));
    assert_eq!(desktop.framed_focus(), [right]);
    assert!(
        desktop.quiet_cycle(left, None),
        "cadence cannot withhold it"
    );
    let after = desktop.runtime.take_chrome_set_observation().unwrap();
    assert_ne!(after.generation, before.generation);
    assert_eq!((after.focused_frames, after.unfocused_frames), (1, 1));
    assert_eq!(desktop.framed_focus(), [left]);

    assert!(!desktop.runtime.focus_frame_owed(Some(left)));
    assert!(!desktop.quiet_cycle(left, None), "nothing further is owed");
    // Losing focus altogether changes the frames too.
    assert!(desktop.runtime.focus_frame_owed(None));
}

#[test]
fn native_focus_frame_waits_for_retirement_and_survives_notice_removal() {
    let mut desktop = Desktop::new();
    let [left, right] = desktop.windows;
    let output = desktop.output.id;
    let mut target = MirroredTarget::new(&[desktop.output]);
    desktop
        .runtime
        .outputs
        .mark_native_initialized(output)
        .unwrap();
    desktop.quiet_cycle(right, None);

    // A shell frame owns the output until it retires. The focus frame must
    // neither replace it nor be lost behind it.
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    let lease = upload(
        &mut store,
        grant(),
        ContentResourceId {
            id: 1,
            generation: 1,
        },
    );
    desktop
        .runtime
        .set_shell_content_on_target(
            shell_frame(desktop.output, 1, lease),
            &desktop.scene,
            Some(&mut target),
        )
        .unwrap();
    let shell = target.queue.get(output).unwrap().frame;
    desktop.quiet_cycle(left, Some(&mut target));
    assert_eq!(target.queue.get(output).map(|held| held.frame), Some(shell));
    assert!(desktop.runtime.retained_projection_pending);
    assert!(
        !desktop.runtime.focus_frame_owed(Some(left)),
        "the owner must not spin on a frame the native path now holds"
    );
    target.drain();
    desktop.runtime.publish_presented_input_layers(&target);
    assert!(
        desktop
            .runtime
            .queue_retained_projection(&desktop.scene, &mut target)
            .unwrap(),
        "the retry queues the held frame"
    );
    target.drain();
    assert!(!desktop.runtime.retained_projection_pending);
    assert_eq!(desktop.framed_focus(), [left]);

    // Removing a notice recomposes from the runtime's own record of focus.
    desktop
        .runtime
        .set_session_notice_on(None, &desktop.scene, &mut target)
        .unwrap();
    assert_eq!(desktop.framed_focus(), [left]);
    target.teardown();
}
