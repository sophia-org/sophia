#![cfg(test)]

use super::super::worker::tests::{closed, lease_with_files, watched_files};
use super::*;
use crate::drm::framebuffer_test_device::{Device, SIZE, descriptor};
use crate::{
    LibdrmNativePlaneFormatSnapshot as Snapshot, LibdrmNativePlaneFormatSnapshotUnknown as Unknown,
    LiveRenderedPrimaryPlaneScanoutPrepareResult as Prepared,
};
use sophia_renderer_live::{
    LiveRendererScanoutBufferDescriptor, LiveScanoutRefusalReason as Reason,
};

struct NoDevice;

impl RenderDeviceDiscoveryBackend for NoDevice {
    type Device = std::fs::File;

    fn open_render_device(&self) -> std::io::Result<std::fs::File> {
        Err(std::io::Error::other("no device in this test"))
    }
}

fn plan() -> crate::DonorFramePlan {
    let plane = Snapshot::unavailable(13, Unknown::Unavailable);
    crate::DonorFramePlan::new(&plane, Some(false)).unwrap()
}

fn lease() -> NativeGbmRendererWorkerScanoutLease {
    let identity = crate::NativeFrameOwner::new().frame(
        sophia_protocol::OutputId::from_raw(7),
        sophia_engine::RenderHeadId::from_raw(17),
        3,
        12,
    );
    super::super::worker::tests::capture_lease(identity)
}

#[test]
fn a_donor_exporter_asks_only_for_linear() {
    let exporter = NativeGbmRenderedScanoutBufferDiscoveryExporter::new(NoDevice)
        .with_preferred_modifiers(vec![0x0200_0000_28a6_bf04, 0])
        .with_donor_frame_plan(plan());
    assert_eq!(exporter.preferred_modifiers, [0]);
}

#[test]
fn a_donor_frame_keeps_its_renderer_owner_and_never_claims_the_cards_file() {
    let rendered = NativeGbmRenderedScanoutOwner::Worker(lease());
    assert!(rendered.shares_kms_drm_file());
    let donor = DonorScanoutFrame::import_only(rendered).unwrap();
    assert!(!donor.shares_kms_drm_file() && !donor.is_direct_client_buffer());
    let NativeGbmRenderedScanoutOwner::Donor(frame) = &donor else {
        panic!("a rendered frame becomes a donor frame");
    };
    assert!(matches!(
        frame.rendered(),
        NativeGbmRenderedScanoutOwner::Worker(_)
    ));
    // A donor frame is not drawn twice.
    assert!(DonorScanoutFrame::import_only(donor).is_none());
}

#[test]
fn a_donor_exporter_never_takes_the_direct_cpu_bootstrap() {
    let attempts = |donor: bool| {
        let mut exporter = NativeGbmRenderedScanoutBufferDiscoveryExporter::new(NoDevice);
        exporter.arm_direct_cpu_bootstrap().unwrap();
        if donor {
            exporter = exporter.with_donor_frame_plan(plan());
        }
        let size = sophia_protocol::Size {
            width: 64,
            height: 48,
        };
        let export = exporter
            .export_rendered_scanout_buffer_measured(LiveGbmEglFrameTargetRecord::new(size));
        assert!(export.owner.is_none());
        exporter.direct_cpu_bootstrap_attempts()
    };
    assert_eq!((attempts(false), attempts(true)), (1, 0));
}

const LINEAR: u64 = 0;

/// Gives out one real worker lease, as the borrowed output's exporter does.
struct WorkerDonor(Option<NativeGbmRendererWorkerScanoutLease>);

impl LiveRenderedScanoutBufferExporter for WorkerDonor {
    type Owner = NativeGbmRenderedScanoutOwner;

    fn export_rendered_scanout_buffer(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
    ) -> LiveRenderedScanoutBufferExport<NativeGbmRenderedScanoutOwner> {
        let lease = self.0.take().expect("one frame");
        let rendered = LiveRenderedScanoutBufferExport::new(
            LiveRendererScanoutBufferExportStatus::Exported,
            LiveRendererScanoutBufferExportDetail::Exported,
            Some(lease.descriptor()),
            Some(NativeGbmRenderedScanoutOwner::Worker(lease)),
        );
        plan().admit_export(target.size, rendered, DonorScanoutFrame::import_only)
    }
}

/// The startup preparation, which also sets the mode.
fn prepare(
    card: &Device,
    lease: NativeGbmRendererWorkerScanoutLease,
) -> Prepared<NativeGbmRenderedScanoutOwner> {
    let handle = |raw| std::num::NonZeroU32::new(raw).unwrap();
    crate::prepare_rendered_primary_plane_topology_head_from_target_and_selection_with(
        crate::LiveKmsScanoutTargetStatus::Ready,
        Some(LiveGbmEglFrameTargetRecord::new(SIZE)),
        crate::LibdrmNativePrimaryPlaneSelectionResult {
            status: crate::LibdrmNativePrimaryPlaneSelectionStatus::Selected,
            selection: Some(crate::LibdrmNativePrimaryPlaneSelection::new(
                handle(11).into(),
                handle(12).into(),
                handle(13).into(),
                SIZE,
                None,
            )),
        },
        None,
        card,
        &mut WorkerDonor(Some(lease)),
    )
}

#[test]
fn a_worker_frame_reaches_the_display_cards_import_and_its_framebuffer() {
    let (files, peers) = watched_files(1);
    let (lease, mut released) = lease_with_files(descriptor(LINEAR), Some(Ok(files)));
    let card = Device::new();
    let prepared = prepare(&card, lease)
        .prepared
        .expect("the display card takes the frame");
    assert_eq!((card.imports.get(), card.addfb_calls.get()), (1, 1));
    assert_eq!(released(), 0, "the worker keeps the buffer meanwhile");

    // A frame that is cancelled before any commit gives everything back.
    let cancelled = crate::cancel_prepared_rendered_primary_plane_scanout(&card, prepared);
    assert!(cancelled.cleanup.is_none());
    drop(cancelled);
    assert_eq!(*card.closed.borrow(), [200]);
    assert_eq!(released(), 1);
    assert!(peers.iter().all(closed));
}

#[test]
fn a_frame_whose_export_failed_is_released_and_keeps_its_error() {
    let failed = Err(std::io::Error::from_raw_os_error(24));
    let (lease, mut released) = lease_with_files(descriptor(LINEAR), Some(failed));
    let card = Device::new();
    let result = prepare(&card, lease);
    let refusal = result.refusal().unwrap();
    assert_eq!(
        (refusal.reason, refusal.errno),
        (Reason::BufferExportFailed, Some(24))
    );
    assert_eq!((card.imports.get(), card.addfb_calls.get()), (0, 0));
    assert_eq!(released(), 1);
}

#[test]
fn a_frame_the_display_card_refuses_is_released_and_closed() {
    let (files, peers) = watched_files(1);
    let (lease, mut released) = lease_with_files(descriptor(LINEAR), Some(Ok(files)));
    let card = Device::new();
    card.import_failure.set(Some(1));
    let refusal = prepare(&card, lease).refusal().unwrap();
    assert_eq!(
        (refusal.reason, refusal.errno),
        (Reason::BufferImportFailed, Some(22))
    );
    assert_eq!(released(), 1);
    assert!(peers.iter().all(closed));
}

#[test]
fn handed_over_files_match_the_planes_and_outlive_the_frame() {
    for count in 1..=4 {
        let (files, peers) = watched_files(count);
        let (lease, mut released) = lease_with_files(descriptor(LINEAR), Some(Ok(files)));
        let donor =
            DonorScanoutFrame::import_only(NativeGbmRenderedScanoutOwner::Worker(lease)).unwrap();
        let mut copies = [(); 2].map(|()| {
            let files = donor.export_scanout_dma_buf_fds().unwrap().unwrap();
            assert_eq!(files.plane_count(), count);
            files.into_plane_fds()
        });
        for files in &copies {
            assert_eq!(files.iter().flatten().count(), usize::from(count));
            assert!(files[usize::from(count)..].iter().all(Option::is_none));
        }
        drop(donor);
        assert_eq!(released(), 1);
        copies[0] = [const { None }; 4];
        assert!(peers.iter().all(|peer| !closed(peer)), "one copy remains");
        drop(copies);
        assert!(peers.iter().all(closed));
    }
}

#[test]
fn a_frame_for_its_own_card_still_has_no_files() {
    let (lease, _released) = lease_with_files(descriptor(LINEAR), None);
    let owner = NativeGbmRenderedScanoutOwner::Worker(lease);
    assert!(owner.shares_kms_drm_file());
    assert!(owner.export_scanout_dma_buf_fds().unwrap().is_none());
}

/// The frame as the display card would get it: admitted by the donor's plan
/// as linear XRGB8888 in one plane, without the renderer's GEM handle.
fn admitted(
    export: LiveRenderedScanoutBufferExport<NativeGbmRenderedScanoutOwner>,
) -> Result<
    (
        LiveRendererScanoutBufferDescriptor,
        NativeGbmRenderedScanoutOwner,
    ),
    (LiveRendererScanoutBufferExportDetail, Option<Reason>),
> {
    let (Some(frame), Some(owner)) = (export.descriptor, export.owner) else {
        return Err((export.detail, export.donor_refusal));
    };
    assert_eq!(
        export.status,
        LiveRendererScanoutBufferExportStatus::Exported
    );
    assert_eq!(
        (frame.format, frame.modifier, frame.plane_count),
        (sophia_protocol::DRM_FORMAT_XRGB8888, Some(LINEAR), 1)
    );
    let imported = LiveRendererScanoutBufferDescriptor::for_imported_dma_buf_planes(
        frame.size,
        frame.format,
        1,
        frame.plane_pitches,
        frame.plane_offsets,
        Some(LINEAR),
    );
    assert_eq!(frame, imported, "no GEM handle crosses");
    assert!(matches!(owner, NativeGbmRenderedScanoutOwner::Donor(_)));
    assert!(!owner.shares_kms_drm_file());
    Ok((frame, owner))
}

/// One plane is not enough: every layout the renderer may fall back to can
/// have one as well.
#[test]
fn a_fallback_layout_is_refused_before_its_files_are_counted() {
    let export = |frame| {
        let (files, peers) = watched_files(1);
        let (lease, released) = lease_with_files(frame, Some(Ok(files)));
        let target = LiveGbmEglFrameTargetRecord::new(SIZE);
        let export = WorkerDonor(Some(lease)).export_rendered_scanout_buffer(target);
        (admitted(export), released, peers)
    };
    let linear = descriptor(LINEAR);
    let (frame, _released, _peers) = export(linear);
    assert!(frame.is_ok());

    let (mut unstated, mut tiled, mut alpha) = (linear, linear, linear);
    unstated.modifier = None;
    tiled.modifier = Some(0x0200_0000_28a6_bf04);
    alpha.format = sophia_protocol::DRM_FORMAT_ARGB8888;
    for (frame, reason) in [
        (unstated, Reason::DonorNotLinear),
        (tiled, Reason::DonorNotLinear),
        (alpha, Reason::DonorFormatMismatch),
    ] {
        let (refused, mut released, peers) = export(frame);
        let (detail, refusal) = refused.unwrap_err();
        assert_eq!(
            (detail, refusal),
            (
                LiveRendererScanoutBufferExportDetail::InvalidBufferDescriptor,
                Some(reason)
            )
        );
        assert_eq!(released(), 1);
        assert!(peers.iter().all(closed));
    }
}

/// Only a render node: the type is checked before the open, because opening
/// a card's primary node could make this process its master.
fn render_node(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _, OpenOptionsExt as _};
    let check = |node: std::fs::Metadata| {
        let (major, minor) = (
            rustix::fs::major(node.rdev()),
            rustix::fs::minor(node.rdev()),
        );
        (node.file_type().is_char_device() && major == 226 && (128..192).contains(&minor))
            .then_some(node.rdev())
            .ok_or_else(|| std::io::Error::other("not a DRM render node"))
    };
    let expected = check(std::fs::symlink_metadata(path)?)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)?;
    if check(file.metadata()?)? != expected {
        return Err(std::io::Error::other("the render node changed"));
    }
    Ok(file)
}

#[test]
fn the_native_test_opens_nothing_but_a_render_node() {
    for path in ["/dev/null", "/dev", "/nonexistent"] {
        assert!(render_node(path.as_ref()).is_err(), "{path}");
    }
}

/// Two real frames through the production exporter and one worker: one for
/// another card, one for the card that drew it. No display, KMS or import.
#[test]
#[ignore = "requires SOPHIA_TEST_RENDER_NODE; a real linear frame for another card"]
fn native_donor_exporter_hands_over_an_admitted_linear_frame() {
    use std::io::Seek as _;
    use std::time::{Duration, Instant};
    let path = std::env::var_os("SOPHIA_TEST_RENDER_NODE").expect("explicit render-node grant");
    let core = NativeGbmRendererWorkerCore::spawn(render_node(path.as_ref())).unwrap();
    let render = |key, donor: bool| {
        let mut exporter = NativeGbmRenderedScanoutBufferDiscoveryExporter::new(NoDevice);
        exporter.set_output(crate::LiveRendererWorkerOutputKey::from_raw(key));
        if donor {
            exporter = exporter.with_donor_frame_plan(plan());
        }
        exporter.attach_shared_worker(&core);
        exporter.set_pending_mixed_frame(sophia_renderer_live::LiveOwnedMixedCompositionFrame {
            layers: vec![
                sophia_renderer_live::LiveOwnedMixedCompositionLayer::Solid {
                    geometry: sophia_protocol::Rect {
                        x: 0,
                        y: 0,
                        width: SIZE.width,
                        height: SIZE.height,
                    },
                    color: sophia_engine::CompositorRgb8 {
                        red: 17,
                        green: 23,
                        blue: 45,
                    },
                },
            ],
            ..Default::default()
        });
        let start = Instant::now();
        let export = loop {
            let export = exporter
                .export_rendered_scanout_buffer_measured(LiveGbmEglFrameTargetRecord::new(SIZE));
            if export.status != LiveRendererScanoutBufferExportStatus::Pending {
                break export;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no frame");
            std::thread::sleep(Duration::from_millis(1));
        };
        (exporter, export)
    };

    let (donor, export) = render(902, true);
    let (frame, owner) = admitted(export).expect("a frame the donor's plan admits");
    eprintln!("donor frame: {frame:?}");
    let files = owner.export_scanout_dma_buf_fds().unwrap().unwrap();
    assert_eq!(files.plane_count(), frame.plane_count);
    let [Some(file), None, None, None] = files.into_plane_fds() else {
        panic!("one file for one plane");
    };
    let needed = u64::from(frame.plane_offsets[0])
        + u64::from(frame.plane_pitches[0]) * u64::try_from(SIZE.height).unwrap();
    drop(owner);
    // The file outlives the lease, and holds the whole picture.
    let held = std::fs::File::from(file)
        .seek(std::io::SeekFrom::End(0))
        .unwrap();
    eprintln!("file bytes: {held}, needed: {needed}");
    assert!(held >= needed);

    let (own, export) = render(903, false);
    let owner = export.owner.expect("a frame for the card that drew it");
    assert!(owner.shares_kms_drm_file());
    assert!(owner.export_scanout_dma_buf_fds().unwrap().is_none());
    drop(owner);

    for exporter in [donor, own] {
        let metrics = exporter.worker_metrics().unwrap();
        assert_eq!(metrics.release_enqueue_failures, 0);
    }
    core.request_shutdown();
    let start = Instant::now();
    while !core.poll_shutdown().unwrap() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "worker still runs"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}
