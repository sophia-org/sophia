use std::{
    ffi::c_void,
    os::fd::{AsFd, AsRawFd, OwnedFd},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

mod attempts;
pub use attempts::{
    NativeScanoutAttempt, NativeScanoutAttemptStage, NativeScanoutAttempts,
    NativeScanoutModifierMode, NativeScanoutRequest, take_native_scanout_attempts,
};
use attempts::{note_refusal, refused_allocation};
mod import_cache;
pub(crate) use import_cache::create_dma_buf_image;
#[path = "scanout/context/image_transfer_policy.rs"]
mod image_transfer_policy;
mod output_candidates;
mod output_format;
use output_format::CompositionFormatAdmission;
mod snapshot_custody;
mod types;
use super::{NativeCompositionRepaintTable, NativeFullRepaintReason};
use output_candidates::{RenderedScanoutCandidate, rendered_scanout_candidates};
pub use snapshot_custody::*;

pub use import_cache::*;
pub use types::*;

use crate::gbm_platform::{
    EGL_BUFFER_AGE_EXT, EGL_EXT_BUFFER_AGE_NAME, EGL_PLATFORM_GBM_KHR,
    config::{window_config_attributes, xrgb_window_config_attributes},
};
use crate::gl::{
    GlCompositionRect, PersistentXrgb8888GlPipeline, context_attributes,
    draw_xrgb8888_current_gl_context_with_loader, smoke_current_gl_context_with_loader,
};
use crate::{
    NATIVE_COMPOSITION_PIXEL_PROOF_ATTEMPTS, NativeCompositionPixelMetrics,
    NativeGbmRenderedScanoutContextStatus, NativeGbmScanoutBufferExportDetail,
    NativeGbmScanoutBufferExportStatus, native_composition_pixel_proof_capture,
    retain_native_composition_nonzero_proof,
};

include!("scanout/buffer.rs");
include!("scanout/context.rs");
include!("scanout/export.rs");
include!("scanout/render.rs");
include!("scanout/candidates.rs");

#[cfg(all(target_os = "linux", feature = "experimental-native-exchange"))]
mod sheet;
#[cfg(all(target_os = "linux", feature = "experimental-native-exchange"))]
pub use sheet::{CopyBudget, NativeSheet, SheetRequest, start_native_copy};

#[cfg(all(target_os = "linux", feature = "experimental-native-exchange"))]
mod panel_read;

#[cfg(all(target_os = "linux", feature = "experimental-native-exchange"))]
mod panel_sample;
