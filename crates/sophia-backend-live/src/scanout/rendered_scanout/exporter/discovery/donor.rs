//! Frames that another card's render device draws for this output (t552).

use super::*;

/// An admitted linear frame in the donor's memory. It keeps the renderer's
/// owner, and so its slot, until the display card has retired the frame. Its
/// GEM handles belong to the donor's file, so only its plane files may cross.
#[derive(Debug)]
pub struct DonorScanoutFrame(Box<NativeGbmRenderedScanoutOwner>);

impl DonorScanoutFrame {
    /// Only a frame that the renderer drew. A client's buffer never was.
    pub(in crate::scanout::rendered_scanout) fn import_only(
        owner: NativeGbmRenderedScanoutOwner,
    ) -> Option<NativeGbmRenderedScanoutOwner> {
        matches!(
            owner,
            NativeGbmRenderedScanoutOwner::Inline(_) | NativeGbmRenderedScanoutOwner::Worker(_)
        )
        .then(|| NativeGbmRenderedScanoutOwner::Donor(Self(Box::new(owner))))
    }

    pub(in super::super) fn rendered(&self) -> &NativeGbmRenderedScanoutOwner {
        &self.0
    }
}

impl NativeGbmRenderedScanoutOwner {
    /// The worker frame behind this owner, whichever card displays it.
    pub(crate) fn worker_lease(&self) -> Option<&NativeGbmRendererWorkerScanoutLease> {
        match self {
            Self::Worker(lease) => Some(lease),
            Self::Donor(frame) => frame.rendered().worker_lease(),
            _ => None,
        }
    }
}

impl<R: RenderDeviceDiscoveryBackend> NativeGbmRenderedScanoutBufferDiscoveryExporter<R> {
    /// This output's renderer belongs to another card. It allocates only what
    /// the plan asks for, and no client buffer goes to the plane uncomposed.
    pub(crate) fn with_donor_frame_plan(mut self, plan: crate::DonorFramePlan) -> Self {
        debug_assert!(
            self.worker.is_none(),
            "a worker learns this when it attaches"
        );
        self = self.with_preferred_modifiers(plan.modifiers());
        self.donor_frame = Some(plan);
        self
    }

    /// Whether another card's GPU draws this output.
    pub(crate) const fn borrows_renderer(&self) -> bool {
        self.donor_frame.is_some()
    }

    pub(in super::super) fn export_rendered_scanout_buffer_measured(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
    ) -> LiveRenderedScanoutBufferExport<NativeGbmRenderedScanoutOwner> {
        let export = self.export_from_renderer(target);
        let Some(plan) = self.donor_frame else {
            return export;
        };
        let export = plan.admit_export(target.size, export, DonorScanoutFrame::import_only);
        self.last_export_status = Some(export.status);
        export
    }
}

#[path = "../../../../../tests/support/donor_scanout_owner.rs"]
mod donor_tests;
