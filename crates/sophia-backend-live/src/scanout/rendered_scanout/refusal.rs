//! Reduces a failed preparation to the one reason that stopped it.

use super::*;
use crate::{
    LibdrmNativePrimaryPlanePropertyDiscoveryStatus as Property,
    LibdrmNativePrimaryPlaneResourceCreateStatus as Resource,
    LibdrmNativePrimaryPlaneScanoutSubmitStatus as Submit,
};
use sophia_renderer_live::{
    LiveRendererScanoutBufferExportDetail as Detail, LiveRendererScanoutBufferExportStatus,
    LiveScanoutRefusal, LiveScanoutRefusalReason as Reason,
};

impl<Owner> LiveRenderedPrimaryPlaneScanoutPrepareResult<Owner> {
    /// None while the frame is still being drawn, and once it is prepared.
    pub fn refusal(&self) -> Option<LiveScanoutRefusal> {
        use LiveRenderedPrimaryPlaneScanoutPrepareStatus as Status;
        let reason = match self.status {
            Status::Prepared | Status::ScanoutExportPending => return None,
            Status::ScanoutTargetNotReady => Reason::TargetNotReady,
            Status::FrameTargetUnavailable => Reason::TargetMissing,
            Status::ScanoutExportFailed => {
                if let Some(reason) = self.donor_refusal {
                    reason
                } else if self.export == Some(LiveRendererScanoutBufferExportStatus::Exported)
                    && self.export_detail == Some(Detail::InvalidBufferDescriptor)
                {
                    Reason::BufferExportFailed
                } else {
                    return Some(LiveScanoutRefusal {
                        reason: Reason::RendererExportFailed,
                        detail: self.export_detail,
                        errno: None,
                    });
                }
            }
            Status::PrimaryPlanePrepareFailed => self.plane_refusal(),
        };
        Some(LiveScanoutRefusal::new(reason, self.errno))
    }

    fn plane_refusal(&self) -> Reason {
        match self.resources {
            Some(Resource::Created) => return Reason::AtomicRequestBuildFailed,
            Some(Resource::InvalidSelectionSize) => return Reason::InvalidSize,
            Some(Resource::BufferSizeMismatch) => return Reason::BufferSizeMismatch,
            Some(Resource::InvalidBuffer) => return Reason::InvalidBuffer,
            Some(Resource::BufferImportFailed) => return Reason::BufferImportFailed,
            Some(Resource::MissingMode) => return Reason::ModeRefused,
            Some(Resource::ModeBlobCreateFailed) => return Reason::ModeBlobCreateFailed,
            Some(Resource::FramebufferCreateFailed) => return Reason::FramebufferCreateFailed,
            None => {}
        }
        match self.properties {
            Some(Property::ReadFailed) => Reason::PropertyReadFailed,
            Some(Property::MissingConnectorProperty) => Reason::ConnectorPropertyMissing,
            Some(Property::MissingCrtcProperty) => Reason::CrtcPropertyMissing,
            Some(Property::MissingPlaneProperty) => Reason::PlanePropertyMissing,
            Some(Property::Discovered) | None => match self.submit {
                Some(Submit::ScanoutBufferUnavailable) => Reason::InvalidBuffer,
                _ => Reason::TargetMissing,
            },
        }
    }
}
