//! Why a screen got no prepared picture, and its diagnostic record. Every
//! value is a fixed word or a bounded integer.

use crate::LiveRendererScanoutBufferExportDetail as Detail;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveScanoutRefusalStage {
    Target,
    Renderer,
    /// The checks on a frame that another card's GPU drew.
    DonorFrame,
    BufferExport,
    Properties,
    Buffer,
    Import,
    ModeBlob,
    Framebuffer,
    AtomicRequest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveScanoutRefusalReason {
    TargetNotReady,
    TargetMissing,
    RendererStartFailed,
    RendererExportFailed,
    DonorLinearUnsupported,
    DonorLayoutUnknown,
    DonorInvalidFrame,
    DonorSizeMismatch,
    DonorFormatMismatch,
    DonorNotLinear,
    DonorNotRendered,
    BufferExportFailed,
    PropertyReadFailed,
    ConnectorPropertyMissing,
    CrtcPropertyMissing,
    PlanePropertyMissing,
    InvalidSize,
    BufferSizeMismatch,
    InvalidBuffer,
    BufferImportFailed,
    /// The mode is missing, or the kernel called it invalid. Only the latter
    /// has an error number.
    ModeRefused,
    ModeBlobCreateFailed,
    FramebufferCreateFailed,
    AtomicRequestBuildFailed,
}

impl LiveScanoutRefusalReason {
    pub const fn stage(self) -> LiveScanoutRefusalStage {
        use LiveScanoutRefusalStage as Stage;
        match self {
            Self::TargetNotReady | Self::TargetMissing => Stage::Target,
            Self::RendererStartFailed | Self::RendererExportFailed => Stage::Renderer,
            Self::DonorLinearUnsupported
            | Self::DonorLayoutUnknown
            | Self::DonorInvalidFrame
            | Self::DonorSizeMismatch
            | Self::DonorFormatMismatch
            | Self::DonorNotLinear
            | Self::DonorNotRendered => Stage::DonorFrame,
            Self::BufferExportFailed => Stage::BufferExport,
            Self::PropertyReadFailed
            | Self::ConnectorPropertyMissing
            | Self::CrtcPropertyMissing
            | Self::PlanePropertyMissing => Stage::Properties,
            Self::InvalidSize | Self::BufferSizeMismatch | Self::InvalidBuffer => Stage::Buffer,
            Self::BufferImportFailed => Stage::Import,
            Self::ModeRefused | Self::ModeBlobCreateFailed => Stage::ModeBlob,
            Self::FramebufferCreateFailed => Stage::Framebuffer,
            Self::AtomicRequestBuildFailed => Stage::AtomicRequest,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveScanoutRefusal {
    pub reason: LiveScanoutRefusalReason,
    /// The renderer's own word, when the renderer gave no frame.
    pub detail: Option<Detail>,
    /// From the call that failed. None when no call did, or it gave no number.
    pub errno: Option<i32>,
}

impl LiveScanoutRefusal {
    pub const fn new(reason: LiveScanoutRefusalReason, errno: Option<i32>) -> Self {
        Self {
            reason,
            detail: None,
            errno,
        }
    }

    pub fn record(&self, output: u64, head: u64) -> String {
        let mut record = format!(
            "sophia_live_scanout_prepare schema=1 status=refused output={output} head={head} stage={:?} reason={:?}",
            self.reason.stage(),
            self.reason,
        );
        if let Some(detail) = self.detail {
            record.push_str(&format!(" detail={detail:?}"));
        }
        if let Some(errno) = self.errno.and_then(|errno| u32::try_from(errno).ok()) {
            record.push_str(&format!(" errno={errno}"));
        }
        record
    }
}
