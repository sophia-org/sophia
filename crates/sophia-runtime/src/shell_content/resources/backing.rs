//! Accepted storage, independent of renderer contexts and completion receipts.
use super::*;

#[cfg(feature = "experimental-shell-capture")]
pub use sophia_renderer_image::CapturedImage as ContentCapturedImage;

struct CpuPixels {
    version: Option<std::num::NonZeroU64>,
    description: ContentResourceBegin,
    pixels: super::super::ValidatedCpuPixels,
}

#[cfg(feature = "experimental-shell-capture")]
struct CapturedPixels {
    description: ContentResourceBegin,
    image: Arc<ContentCapturedImage>,
}

#[derive(Clone)]
enum Backing {
    Cpu(Arc<CpuPixels>),
    #[cfg(feature = "experimental-shell-capture")]
    Captured(Arc<CapturedPixels>),
}

/// Accepted storage. Each clone is a consumer; GPU imports additionally retain
/// the inner snapshot and its shared physical charge.
#[derive(Clone)]
pub struct ContentResourceLease(Backing);

/// A checked CPU view which retains the original accepted resource owner.
/// GPU backing cannot construct this type or reach its infallible byte view.
#[derive(Clone)]
pub struct ContentCpuResourceLease(Arc<CpuPixels>);

impl ContentCpuResourceLease {
    pub fn pixel_version(&self) -> Option<std::num::NonZeroU64> {
        self.0.version
    }
    pub fn bytes(&self) -> &[u8] {
        self.0.pixels.bytes()
    }
    /// Whole-backing opacity established before this immutable resource was accepted.
    pub fn opaque(&self) -> bool {
        self.0.pixels.opaque()
    }
    pub fn description(&self) -> &ContentResourceBegin {
        &self.0.description
    }
}

impl ContentResourceLease {
    pub(super) fn cpu(
        description: ContentResourceBegin,
        pixels: super::super::ValidatedCpuPixels,
    ) -> Self {
        Self(Backing::Cpu(Arc::new(CpuPixels {
            description,
            pixels,
            version: crate::next_cpu_pixel_version(),
        })))
    }

    #[cfg(feature = "experimental-shell-capture")]
    pub(super) fn captured(
        description: ContentResourceBegin,
        image: Arc<ContentCapturedImage>,
    ) -> Self {
        Self(Backing::Captured(Arc::new(CapturedPixels {
            description,
            image,
        })))
    }

    pub fn cpu_bytes(&self) -> Option<&[u8]> {
        match &self.0 {
            Backing::Cpu(resource) => Some(resource.pixels.bytes()),
            #[cfg(feature = "experimental-shell-capture")]
            Backing::Captured(_) => None,
        }
    }

    pub fn into_cpu(self) -> Result<ContentCpuResourceLease, Self> {
        match self.0 {
            Backing::Cpu(pixels) => Ok(ContentCpuResourceLease(pixels)),
            #[cfg(feature = "experimental-shell-capture")]
            backing @ Backing::Captured(_) => Err(Self(backing)),
        }
    }

    pub fn description(&self) -> &ContentResourceBegin {
        match &self.0 {
            Backing::Cpu(pixels) => &pixels.description,
            #[cfg(feature = "experimental-shell-capture")]
            Backing::Captured(pixels) => &pixels.description,
        }
    }

    #[cfg(feature = "experimental-shell-capture")]
    pub fn captured_image(&self) -> Option<&Arc<ContentCapturedImage>> {
        match &self.0 {
            Backing::Cpu(_) => None,
            Backing::Captured(pixels) => Some(&pixels.image),
        }
    }

    pub(super) fn custody_is_exclusive(&self) -> bool {
        match &self.0 {
            Backing::Cpu(pixels) => Arc::strong_count(pixels) == 1,
            #[cfg(feature = "experimental-shell-capture")]
            Backing::Captured(pixels) => {
                Arc::strong_count(pixels) == 1
                    && ContentCapturedImage::custody_is_exclusive(&pixels.image)
            }
        }
    }
}
