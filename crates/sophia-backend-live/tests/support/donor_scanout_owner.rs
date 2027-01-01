#![cfg(test)]

use super::super::worker::tests::{closed, lease_with_files, watched_files};
use super::*;
use crate::drm::framebuffer_test_device::{Device, SIZE, descriptor};
use crate::{
    LibdrmNativePlaneFormatSnapshot as Snapshot, LibdrmNativePlaneFormatSnapshotUnknown as Unknown,
    LiveRenderedPrimaryPlaneScanoutPrepareResult as Prepared,
};
use sophia_renderer_live::LiveScanoutRefusalReason as Reason;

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
