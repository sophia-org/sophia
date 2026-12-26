#![cfg(all(feature = "libdrm-events", feature = "gbm-probe"))]

use sophia_backend_live::{
    LiveProductionAuthorityBatch, LiveProductionAuthorityGroup, LiveProductionCursorPresentation,
    LiveProductionCycleRequest, LiveProductionDmaBufRegistration, LiveProductionFenceRegistration,
    LiveProductionPresentDisposition, LiveProductionPresentSubmission, LiveProductionVisualRuntime,
};
use sophia_engine::HeadlessOutput;
use sophia_protocol::{
    AuthorityKind, BufferHandle, BufferSource, DRM_FORMAT_MOD_INVALID, DmaBufDescriptor,
    DmaBufPlaneDescriptor, FenceHandle, LayerSnapshot, OutputId, Rect, Region,
    ResizeSyncCapability, Size, SurfaceId, SurfaceTransaction, SurfaceTransactionReadiness,
    TransactionId, Transform,
};
use sophia_renderer_live::{LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888, LiveProductionCpuScene};
use std::fs::File;
use std::os::fd::OwnedFd;
use std::sync::Arc;

const SIZE: Size = Size {
    width: 64,
    height: 48,
};
const GEOMETRY: Rect = Rect {
    x: 0,
    y: 0,
    width: SIZE.width,
    height: SIZE.height,
};

fn buffer(handle: u64) -> LiveProductionDmaBufRegistration {
    LiveProductionDmaBufRegistration {
        descriptor: DmaBufDescriptor {
            handle: BufferHandle::from_raw(handle),
            size: SIZE,
            format: LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888,
            modifier: DRM_FORMAT_MOD_INVALID,
            plane_count: 1,
            planes: [
                Some(DmaBufPlaneDescriptor {
                    offset: 0,
                    stride: 256,
                }),
                None,
                None,
                None,
            ],
        },
        plane_fds: vec![Arc::new(OwnedFd::from(File::open("/dev/null").unwrap()))],
    }
}

fn fence(handle: u64) -> LiveProductionFenceRegistration {
    LiveProductionFenceRegistration {
        handle: FenceHandle::from_raw(handle),
        initially_triggered: false,
        fd: Arc::new(sophia_xshmfence::allocate().unwrap()),
    }
}

/// One Present of buffer 1 on a window of its own, waiting on fence 1.
fn waiting_present(window: u64) -> LiveProductionAuthorityGroup {
    let transaction = TransactionId::from_raw(1_000 + window);
    let surface = SurfaceId::new(100 + u32::try_from(window).unwrap(), 1);
    LiveProductionAuthorityGroup {
        transaction,
        transactions: vec![SurfaceTransaction {
            input_region: None,
            transaction,
            authority: AuthorityKind::SophiaX,
            surface,
            namespace: None,
            target_geometry: GEOMETRY,
            presentation_extent: SIZE,
            content: sophia_protocol::SurfaceContentSet::singleton(
                BufferSource::DmaBuf { handle: 1 },
                SIZE,
            ),
            damage: Region::single(GEOMETRY),
            readiness: SurfaceTransactionReadiness::Ready,
            timeout_msec: 250,
            previous_committed_generation: 0,
        }],
        cpu_buffer_updates: Vec::new(),
        removed_surfaces: Vec::new(),
        present_submissions: vec![LiveProductionPresentSubmission {
            transaction,
            surface,
            buffer: BufferHandle::from_raw(1),
            x_offset: 0,
            y_offset: 0,
            acquire_fence: Some(FenceHandle::from_raw(1)),
            idle_fence: None,
            layout_disposition: LiveProductionPresentDisposition::Immediate,
        }],
        software_present_submissions: Vec::new(),
    }
}

/// Runs each batch through the cycle the session runs. An error here ends the
/// session.
fn run(batches: impl IntoIterator<Item = LiveProductionAuthorityBatch>) -> Result<(), String> {
    let output = HeadlessOutput {
        id: OutputId::from_raw(1),
        size: SIZE,
        scale: 1,
    };
    let layout: Vec<_> = (0..300)
        .map(|window| LayerSnapshot {
            input_region: None,
            translation: None,
            output: None,
            surface: SurfaceId::new(100 + window, 1),
            authority_local_id: None,
            namespace: None,
            stack_rank: window,
            geometry: GEOMETRY,
            source_size: SIZE,
            source: BufferSource::None,
            damage: Region::single(GEOMETRY),
            opacity: 1.0,
            crop: None,
            transform: Transform::IDENTITY,
            generation: 0,
            resize_sync: ResizeSyncCapability::ImplicitOnly,
        })
        .collect();
    let mut scene = LiveProductionCpuScene::new(SIZE);
    let mut runtime = LiveProductionVisualRuntime::new(&[output], None).unwrap();
    for (index, batch) in batches.into_iter().enumerate() {
        runtime
            .run_gpu_production_cycle(LiveProductionCycleRequest {
                batch: &batch,
                scene: &mut scene,
                raised_surface: None,
                focused_surface: None,
                cursor_presentation: LiveProductionCursorPresentation::Software(None),
                defer_frame: false,
                output_descriptors: &[output],
                native_scanout: None,
                wm_update: None,
                presentation_layout: &layout,
                geometry_routed_surfaces: &[],
                chrome_surfaces: &[],
                indicator_publication: None,
                staged_cpu_buffer_handles: &[],
            })
            .map_err(|error| format!("batch {index}: {error}"))?;
    }
    runtime
        .shutdown_presentations()
        .map(drop)
        .map_err(|error| error.to_string())
}

fn batch() -> LiveProductionAuthorityBatch {
    LiveProductionAuthorityBatch {
        groups: Vec::new(),
        dma_buf_registrations: Vec::new(),
        fence_registrations: Vec::new(),
        released_dma_bufs: Vec::new(),
        released_fences: Vec::new(),
    }
}

#[test]
fn many_windows_waiting_on_a_fence_do_not_end_the_session() {
    let resources = LiveProductionAuthorityBatch {
        dma_buf_registrations: vec![buffer(1)],
        fence_registrations: vec![fence(1)],
        ..batch()
    };
    let presents = (0..300).map(|window| LiveProductionAuthorityBatch {
        groups: vec![waiting_present(window)],
        ..batch()
    });
    assert_eq!(run(std::iter::once(resources).chain(presents)), Ok(()));
}
