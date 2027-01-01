//! What a borrowed render device must allocate for another card's plane, and
//! which of its frames that card may import. This makes no device call.

use crate::{
    LibdrmNativePlaneFormatSnapshot, LibdrmNativePlaneFormatSnapshotUnknown,
    LibdrmNativePlaneFormatSupport,
};
use ::drm::buffer::{DrmFourcc, DrmModifier};
use sophia_protocol::{DRM_FORMAT_XRGB8888, Size};
use sophia_renderer_live::LiveRendererScanoutBufferDescriptor;

const LINEAR: u64 = 0;
const BYTES_PER_PIXEL: u32 = 4;

/// One linear XRGB8888 plane. Equal tiled modifier numbers on two devices do
/// not prove that both read the same layout, so none is offered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct DonorFramePlan {
    size: Size,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum DonorFrameRefusal {
    InvalidSize,
    /// The plane lists its layouts, and linear XRGB8888 is not one of them.
    LinearUnsupported,
    /// The plane's layouts could not be read, so nothing is known of them.
    LayoutUnknown,
    InvalidFrame,
    SizeMismatch,
    FormatMismatch,
    /// Tiled, or without a statement of its layout.
    NotLinear,
}

impl DonorFramePlan {
    /// `addfb2_modifiers` is the card's own capability. Only a card that is
    /// known to have no modifiers may lack a list. Its plane then takes linear.
    pub(super) fn new(
        size: Size,
        plane: &LibdrmNativePlaneFormatSnapshot,
        addfb2_modifiers: Option<bool>,
    ) -> Result<Self, DonorFrameRefusal> {
        if size.width <= 0 || size.height <= 0 {
            return Err(DonorFrameRefusal::InvalidSize);
        }
        match plane.support(DrmFourcc::Xrgb8888, DrmModifier::Linear) {
            LibdrmNativePlaneFormatSupport::Supported => Ok(Self { size }),
            LibdrmNativePlaneFormatSupport::Unsupported => {
                Err(DonorFrameRefusal::LinearUnsupported)
            }
            LibdrmNativePlaneFormatSupport::Unknown
                if addfb2_modifiers == Some(false)
                    && plane.unknown_reason()
                        == Some(LibdrmNativePlaneFormatSnapshotUnknown::Unavailable) =>
            {
                Ok(Self { size })
            }
            LibdrmNativePlaneFormatSupport::Unknown => Err(DonorFrameRefusal::LayoutUnknown),
        }
    }

    /// Never empty: without a list the renderer allocates in its own layout.
    pub(super) const fn modifiers(&self) -> [u64; 1] {
        [LINEAR]
    }

    /// Check every frame before its import. The renderer may fall back to
    /// another layout when it cannot allocate the one that was asked for.
    pub(super) fn admit(
        &self,
        frame: &LiveRendererScanoutBufferDescriptor,
    ) -> Result<(), DonorFrameRefusal> {
        if !frame.is_valid_scanout_buffer() {
            return Err(DonorFrameRefusal::InvalidFrame);
        }
        if frame.size != self.size {
            return Err(DonorFrameRefusal::SizeMismatch);
        }
        if frame.format != DRM_FORMAT_XRGB8888 {
            return Err(DonorFrameRefusal::FormatMismatch);
        }
        if frame.modifier != Some(LINEAR) || frame.plane_count != 1 {
            return Err(DonorFrameRefusal::NotLinear);
        }
        let row = (self.size.width as u32).checked_mul(BYTES_PER_PIXEL);
        if row.is_none_or(|row| frame.plane_pitches[0] < row) {
            return Err(DonorFrameRefusal::InvalidFrame);
        }
        Ok(())
    }
}

#[path = "../../../../../tests/support/donor_frame.rs"]
mod tests;
