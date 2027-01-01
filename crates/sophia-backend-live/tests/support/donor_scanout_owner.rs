#![cfg(test)]

use super::*;
use crate::{
    LibdrmNativePlaneFormatSnapshot as Snapshot, LibdrmNativePlaneFormatSnapshotUnknown as Unknown,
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
