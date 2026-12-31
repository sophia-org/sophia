use super::{LiveCpuBufferSource, LiveCpuBufferSourceRef, LiveSharedCpuBufferSource};
use std::sync::Arc;

/// Immutable bytes with their actual allocation owner. A shell source carries
/// the resource lease itself, not an independently cloned inner allocation.
/// Renderer-owned copies use Shared and are accounted by their backing owner.
#[derive(Clone)]
pub enum LiveCpuPixelStorage {
    Shared(Arc<Vec<u8>>),
    Content(sophia_runtime::ContentCpuResourceLease),
    /// A lock provider's image, shared with Session's custody.
    Bytes(Arc<[u8]>),
    /// An application's window image. The last clone gone releases it.
    Window(sophia_runtime::WindowImageRef),
    /// Immutable lock backing, including a retained validated sealed mapping.
    Lock(sophia_runtime::SharedPixels),
    Background(Arc<dyn sophia_engine::BackgroundPixels>),
    /// A combined frame job's validated pixels, shared by every occurrence
    /// for one render. No pixel version: a bound layer always uploads.
    /// Dropping the last clone frees memory or unmaps a sealed mapping only.
    #[cfg(feature = "experimental-combined-frame-job")]
    Validated(Arc<sophia_runtime::ValidatedIsbPixels>),
}

impl LiveCpuPixelStorage {
    pub fn pixel_version(&self) -> Option<std::num::NonZeroU64> {
        match self {
            Self::Content(lease) => lease.pixel_version(),
            Self::Background(image) => Some(image.pixel_version()),
            Self::Lock(pixels) => pixels.pixel_version(),
            Self::Shared(_) | Self::Bytes(_) | Self::Window(_) => None,
            #[cfg(feature = "experimental-combined-frame-job")]
            Self::Validated(_) => None,
        }
    }

    pub fn as_slice(&self) -> &[u8] {
        self
    }
}

impl From<Arc<Vec<u8>>> for LiveCpuPixelStorage {
    fn from(bytes: Arc<Vec<u8>>) -> Self {
        Self::Shared(bytes)
    }
}

impl TryFrom<sophia_engine::CompositorImageSource> for LiveCpuPixelStorage {
    type Error = sophia_engine::CompositorImageSource;
    fn try_from(source: sophia_engine::CompositorImageSource) -> Result<Self, Self::Error> {
        match source {
            sophia_engine::CompositorImageSource::Background(image) => Ok(Self::Background(image)),
            sophia_engine::CompositorImageSource::Shell(lease) => lease
                .into_cpu()
                .map(Self::Content)
                .map_err(sophia_engine::CompositorImageSource::Shell),
            sophia_engine::CompositorImageSource::Lock(image) => Ok(Self::Lock(image.pixels)),
            // No pixels exist yet; conventional lowering refuses it.
            #[cfg(feature = "experimental-combined-frame-job")]
            source @ sophia_engine::CompositorImageSource::Provisional(_) => Err(source),
        }
    }
}
impl TryFrom<sophia_runtime::ContentResourceLease> for LiveCpuPixelStorage {
    type Error = sophia_runtime::ContentResourceLease;
    fn try_from(lease: sophia_runtime::ContentResourceLease) -> Result<Self, Self::Error> {
        lease.into_cpu().map(Self::Content)
    }
}

impl core::ops::Deref for LiveCpuPixelStorage {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Self::Shared(bytes) => bytes,
            Self::Content(lease) => lease.bytes(),
            Self::Bytes(bytes) => bytes,
            Self::Window(image) => image.bytes(),
            Self::Background(image) => image.bytes(),
            Self::Lock(pixels) => pixels,
            #[cfg(feature = "experimental-combined-frame-job")]
            Self::Validated(pixels) => pixels.bytes(),
        }
    }
}

impl core::fmt::Debug for LiveCpuPixelStorage {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LiveCpuPixelStorage")
            .field("len", &self.len())
            .finish_non_exhaustive()
    }
}

impl PartialEq for LiveCpuPixelStorage {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}
impl Eq for LiveCpuPixelStorage {}

/// The texture handle of a lock provider image. Lock images take the space
/// with both top bits set, apart from surface buffers and the shell's
/// handles; every part of the identity moves it, so a replaced provider never
/// reuses a texture.
pub fn lock_image_handle(identity: sophia_engine::SessionLockImageIdentity) -> u64 {
    let mixed = identity.output.raw().rotate_left(48)
        ^ identity.connection_epoch.rotate_left(32)
        ^ identity.resource_id.rotate_left(16)
        ^ identity.resource_generation;
    (0b11 << 62) | (mixed & ((1 << 62) - 1))
}

impl PartialEq for LiveCpuBufferSource {
    fn eq(&self, other: &Self) -> bool {
        (
            self.handle,
            self.size,
            self.stride,
            self.format,
            self.generation,
            &self.bytes,
        ) == (
            other.handle,
            other.size,
            other.stride,
            other.format,
            other.generation,
            &other.bytes,
        )
    }
}
impl Eq for LiveCpuBufferSource {}

impl PartialEq for LiveSharedCpuBufferSource {
    fn eq(&self, other: &Self) -> bool {
        (
            self.handle,
            self.size,
            self.stride,
            self.format,
            self.generation,
            &self.bytes,
        ) == (
            other.handle,
            other.size,
            other.stride,
            other.format,
            other.generation,
            &other.bytes,
        )
    }
}
impl Eq for LiveSharedCpuBufferSource {}

impl PartialEq for LiveCpuBufferSourceRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        (
            self.handle,
            self.size,
            self.stride,
            self.format,
            self.generation,
            &self.bytes,
        ) == (
            other.handle,
            other.size,
            other.stride,
            other.format,
            other.generation,
            &other.bytes,
        )
    }
}
impl Eq for LiveCpuBufferSourceRef<'_> {}
