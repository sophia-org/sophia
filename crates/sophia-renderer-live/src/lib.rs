//! Live renderer boundary.
//!
//! This crate is the future home for renderer-private resources such as GBM,
//! EGL, DMA-BUF import, explicit sync fences, and upload caches. Public types
//! stay reduced so backend-live can prove scanout behavior without leaking
//! native renderer identity into the engine.

pub use sophia_protocol::{BufferSource, Size};
mod cpu_composition;
pub use cpu_composition::*;

#[cfg(not(target_os = "macos"))]
pub use sophia_engine::BufferImportPath;
/// Passive damage records the worker fills in and the renderer consumes.
/// Re-exported here so backend-live keeps a single renderer dependency. Gated
/// with the renderer itself, which is optional.
#[cfg(feature = "gbm-probe")]
pub use sophia_renderer_native_egl::{
    NATIVE_IMAGE_IMPORT_DEVICE_CAPACITY, NativeCompositionDamageRect, NativeCompositionDamageStats,
    NativeCompositionRepaintTable, NativeDamageCause, NativeDamageCauses, NativeFrameTargetSetId,
    NativeFullRepaintReason, NativeGlIdentity, NativeGlIdentityState, NativeImageTransferStats,
    NativeRepaintPlan,
};
#[cfg(feature = "gbm-probe")]
pub use sophia_renderer_native_egl::{
    NativeDmaBufCapabilityError as LiveDmaBufCapabilityError,
    NativeDmaBufImportFormat as LiveDmaBufImportFormat,
    query_native_dmabuf_import_formats as query_dma_buf_import_formats,
};

#[cfg(not(target_os = "macos"))]
mod buffer_registry;
#[cfg(not(target_os = "macos"))]
mod cpu_buffer_registry;
#[cfg(not(target_os = "macos"))]
mod cursor_theme;
#[cfg(not(target_os = "macos"))]
mod frame_target;
#[cfg(not(target_os = "macos"))]
mod import;
#[cfg(not(target_os = "macos"))]
mod indicator_strip;
#[cfg(not(target_os = "macos"))]
mod presentation;
#[cfg(not(target_os = "macos"))]
mod production_cpu_scene;
#[cfg(not(target_os = "macos"))]
mod renderer_image;
#[cfg(not(target_os = "macos"))]
mod scanout_buffer;
#[cfg(not(target_os = "macos"))]
mod text_raster;

#[cfg(feature = "egl-probe")]
mod egl_probe;
#[cfg(feature = "gbm-probe")]
mod gbm_probe;
#[cfg(feature = "gbm-probe")]
mod head_composition;
#[cfg(feature = "gbm-probe")]
mod native_scanout;
#[cfg(not(target_os = "macos"))]
mod shared_buffer;
#[cfg(feature = "gbm-probe")]
mod shared_pixmap;
#[cfg(feature = "experimental-shell-capture")]
mod shell_capture_jobs;
#[cfg(feature = "experimental-shell-capture")]
pub use shell_capture_jobs::api::*;

#[cfg(any(feature = "egl-probe", feature = "gbm-probe"))]
pub use renderer_image::LiveRendererImageCustody;
#[cfg(not(target_os = "macos"))]
pub use renderer_image::LiveRendererImageId;
#[cfg(not(target_os = "macos"))]
pub use {
    buffer_registry::*, cpu_buffer_registry::*, cursor_theme::*, frame_target::*, import::*,
    indicator_strip::*, presentation::*, production_cpu_scene::*,
};
#[cfg(not(target_os = "macos"))]
pub use {scanout_buffer::*, text_raster::*};

#[cfg(feature = "egl-probe")]
pub use egl_probe::{
    EglCapabilityProbeReport, EglCapabilityProbeStatus, EglContextProbeStatus, EglDrawSmokeReport,
    EglDrawSmokeStatus, EglPlatformStatus, FakeEglCapabilityProbe, FakeEglDrawSmoke,
    NativeEglCapabilityProbe, NativeEglDrawSmoke,
};
#[cfg(all(feature = "egl-probe", feature = "gbm-probe"))]
pub use egl_probe::{
    NativeGbmBackedEglDrawSmoke, NativeGbmBackedEglFrameTargetAllocator,
    NativeGbmBackedEglPlatformProbe, NativeGbmBackedEglPresentationSmoke,
};

#[cfg(feature = "gbm-probe")]
pub use gbm_probe::{
    FakeGbmCapabilityProbe, GbmCapabilityProbeReport, GbmCapabilityProbeStatus,
    GbmRenderDeviceToken, NativeGbmCapabilityProbe,
};
#[cfg(feature = "gbm-probe")]
pub use head_composition::*;
#[cfg(feature = "gbm-probe")]
pub use native_scanout::*;
#[cfg(feature = "gbm-probe")]
pub use shared_buffer::allocate_shared_buffer;
#[cfg(not(target_os = "macos"))]
pub use shared_buffer::{LiveSharedBufferAllocation, LiveSharedBufferError};
#[cfg(feature = "gbm-probe")]
pub use shared_pixmap::*;

pub const LIVE_RENDERER_SCANOUT_FORMAT_ARGB8888: u32 = 875_713_089;
pub const LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888: u32 = 875_713_112;
