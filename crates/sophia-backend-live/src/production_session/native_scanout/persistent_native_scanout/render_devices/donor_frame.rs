//! What a borrowed render device must allocate for another card's plane, and
//! which of its frames that card may import. This makes no device call.

use crate::{
    LibdrmNativePlaneFormatSnapshot, LibdrmNativePlaneFormatSnapshotUnknown,
    LibdrmNativePlaneFormatSupport, LiveRenderedScanoutBufferExport,
};
use ::drm::buffer::{DrmFourcc, DrmModifier};
use sophia_protocol::{DRM_FORMAT_XRGB8888, Size};
use sophia_renderer_live::{
    LiveRendererScanoutBufferDescriptor, LiveRendererScanoutBufferExportDetail,
    LiveRendererScanoutBufferExportStatus, LiveScanoutRefusalReason,
};

const LINEAR: u64 = 0;
const BYTES_PER_PIXEL: u32 = 4;

/// One linear XRGB8888 plane. Equal tiled modifier numbers on two devices do
/// not prove that both read the same layout, so none is offered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DonorFramePlan(());

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DonorFrameRefusal {
    /// The plane lists its layouts, and linear XRGB8888 is not one of them.
    LinearUnsupported,
    /// The plane's layouts could not be read, so nothing is known of them.
    LayoutUnknown,
    InvalidFrame,
    SizeMismatch,
    FormatMismatch,
    /// Tiled, or without a statement of its layout.
    NotLinear,
    /// Not a frame that the donor drew.
    NotRendered,
}

impl From<DonorFrameRefusal> for LiveScanoutRefusalReason {
    fn from(refusal: DonorFrameRefusal) -> Self {
        match refusal {
            DonorFrameRefusal::LinearUnsupported => Self::DonorLinearUnsupported,
            DonorFrameRefusal::LayoutUnknown => Self::DonorLayoutUnknown,
            DonorFrameRefusal::InvalidFrame => Self::DonorInvalidFrame,
            DonorFrameRefusal::SizeMismatch => Self::DonorSizeMismatch,
            DonorFrameRefusal::FormatMismatch => Self::DonorFormatMismatch,
            DonorFrameRefusal::NotLinear => Self::DonorNotLinear,
            DonorFrameRefusal::NotRendered => Self::DonorNotRendered,
        }
    }
}

impl DonorFramePlan {
    /// `addfb2_modifiers` is the card's own capability. Only a card that is
    /// known to have no modifiers may lack a list. Its plane then takes linear.
    pub(crate) fn new(
        plane: &LibdrmNativePlaneFormatSnapshot,
        addfb2_modifiers: Option<bool>,
    ) -> Result<Self, DonorFrameRefusal> {
        match plane.support(DrmFourcc::Xrgb8888, DrmModifier::Linear) {
            LibdrmNativePlaneFormatSupport::Supported => Ok(Self(())),
            LibdrmNativePlaneFormatSupport::Unsupported => {
                Err(DonorFrameRefusal::LinearUnsupported)
            }
            LibdrmNativePlaneFormatSupport::Unknown
                if addfb2_modifiers == Some(false)
                    && plane.unknown_reason()
                        == Some(LibdrmNativePlaneFormatSnapshotUnknown::Unavailable) =>
            {
                Ok(Self(()))
            }
            LibdrmNativePlaneFormatSupport::Unknown => Err(DonorFrameRefusal::LayoutUnknown),
        }
    }

    /// Never empty: without a list the renderer allocates in its own layout.
    pub(crate) const fn modifiers(&self) -> [u64; 1] {
        [LINEAR]
    }

    /// Check every frame before its import. The renderer may fall back to
    /// another layout when it cannot allocate the one that was asked for. The
    /// result names no GEM handle: the donor's mean nothing to another card.
    pub(crate) fn admit(
        &self,
        size: Size,
        frame: &LiveRendererScanoutBufferDescriptor,
    ) -> Result<LiveRendererScanoutBufferDescriptor, DonorFrameRefusal> {
        if !frame.is_valid_scanout_buffer() {
            return Err(DonorFrameRefusal::InvalidFrame);
        }
        if frame.size != size {
            return Err(DonorFrameRefusal::SizeMismatch);
        }
        if frame.format != DRM_FORMAT_XRGB8888 {
            return Err(DonorFrameRefusal::FormatMismatch);
        }
        if frame.modifier != Some(LINEAR) || frame.plane_count != 1 {
            return Err(DonorFrameRefusal::NotLinear);
        }
        let row = u32::try_from(size.width)
            .ok()
            .and_then(|width| width.checked_mul(BYTES_PER_PIXEL));
        if row.is_none_or(|row| frame.plane_pitches[0] < row) {
            return Err(DonorFrameRefusal::InvalidFrame);
        }
        Ok(
            LiveRendererScanoutBufferDescriptor::for_imported_dma_buf_planes(
                size,
                frame.format,
                frame.plane_count,
                frame.plane_pitches,
                frame.plane_offsets,
                frame.modifier,
            ),
        )
    }

    /// Turns a renderer's export into one that the display card must import.
    /// `import_only` keeps the owner, and with it the renderer's slot, until
    /// the frame retires. A refused frame gives both back at once.
    pub(crate) fn admit_export<Owner>(
        &self,
        size: Size,
        export: LiveRenderedScanoutBufferExport<Owner>,
        import_only: impl FnOnce(Owner) -> Option<Owner>,
    ) -> LiveRenderedScanoutBufferExport<Owner> {
        let export = export.normalized();
        let (Some(frame), Some(owner)) = (export.descriptor, export.owner) else {
            return LiveRenderedScanoutBufferExport::new(export.status, export.detail, None, None);
        };
        let admitted = self.admit(size, &frame).and_then(|frame| {
            Ok((
                frame,
                import_only(owner).ok_or(DonorFrameRefusal::NotRendered)?,
            ))
        });
        match admitted {
            Ok((frame, owner)) => LiveRenderedScanoutBufferExport::new(
                export.status,
                export.detail,
                Some(frame),
                Some(owner),
            )
            .with_correlation(export.correlation),
            Err(reason) => {
                tracing::warn!(?reason, ?frame, "donor frame refused before import");
                let mut refused = LiveRenderedScanoutBufferExport::new(
                    LiveRendererScanoutBufferExportStatus::Degraded,
                    LiveRendererScanoutBufferExportDetail::InvalidBufferDescriptor,
                    None,
                    None,
                );
                refused.donor_refusal = Some(reason.into());
                refused
            }
        }
    }
}

#[path = "../../../../../tests/support/donor_frame.rs"]
mod tests;
