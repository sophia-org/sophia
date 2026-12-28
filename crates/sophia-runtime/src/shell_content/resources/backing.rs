//! Accepted storage, independent of renderer contexts and completion receipts.
use super::*;

#[cfg(feature = "experimental-shell-capture")]
pub use sophia_renderer_image::CapturedImage as ContentCapturedImage;

#[cfg(feature = "experimental-panel-transfer")]
#[path = "reader_wake.rs"]
mod reader_wake;

// Field order is significant. A clone takes its pixel hold first and
// drops that hold before the optional last-reader notification.
#[derive(Clone)]
struct CpuLease {
    owner: Arc<CpuPixels>,
    #[cfg(feature = "experimental-panel-transfer")]
    wake: Option<reader_wake::ReaderWake>,
}

struct CpuPixels {
    version: Option<std::num::NonZeroU64>,
    description: ContentResourceBegin,
    pixels: Pixels,
}

#[cfg(not(any(
    test,
    feature = "test-support",
    feature = "experimental-panel-transfer"
)))]
type Pixels = super::super::ValidatedCpuPixels;

#[cfg(any(
    test,
    feature = "test-support",
    feature = "experimental-panel-transfer"
))]
enum Pixels {
    Validated(super::super::ValidatedCpuPixels),
    Panel(crate::WindowImageRef, bool),
}

#[cfg(any(
    test,
    feature = "test-support",
    feature = "experimental-panel-transfer"
))]
impl Pixels {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Validated(pixels) => pixels.bytes(),
            Self::Panel(image, _) => image.bytes(),
        }
    }
    fn opaque(&self) -> bool {
        match self {
            Self::Validated(pixels) => pixels.opaque(),
            Self::Panel(_, opaque) => *opaque,
        }
    }
}

#[cfg(feature = "experimental-shell-capture")]
struct CapturedPixels {
    description: ContentResourceBegin,
    image: Arc<ContentCapturedImage>,
}

#[cfg(feature = "experimental-panel-loan")]
struct SheetPixels(ContentResourceBegin);

/// A private destination is identified by this exact store generation, never
/// by the public numeric resource name. The renderer must not pin a retired
/// store entry just by keeping its slot lookup alive.
#[cfg(feature = "experimental-panel-loan")]
pub struct SheetKey(std::sync::Weak<SheetPixels>);

#[cfg(feature = "experimental-panel-loan")]
impl SheetKey {
    pub fn alive(&self) -> bool {
        self.0.strong_count() != 0
    }

    pub fn matches(&self, lease: &ContentResourceLease) -> bool {
        matches!(&lease.0, Backing::Sheet(p, _) if std::ptr::eq(self.0.as_ptr(), Arc::as_ptr(p)))
    }
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
impl ContentResourceStore {
    /// The GPU copy is complete. Physical storage is pre-funded by the
    /// renderer. Apply the ordinary logical extent, ID and retirement limits
    /// atomically, without opening a data stream or advancing the store clock.
    pub(crate) fn accept_sheet(
        &mut self,
        transaction: TransactionId,
        generation: u64,
        placement: &crate::ContentAllocationSnapshot,
        wake: Option<sophia_wake::Notifier>,
    ) -> Result<SheetKey, ContentStoreError> {
        let resource = ContentResourceId { id: 1, generation };
        let width = placement.pixel.width;
        let height = placement.pixel.height;
        let stride = width.checked_mul(4).ok_or(ContentStoreError::Malformed)?;
        let rows = self
            .limits
            .max_chunk_bytes
            .checked_div(stride)
            .filter(|n| *n != 0)
            .ok_or(ContentStoreError::Malformed)?;
        let description = ContentResourceBegin {
            grant: self.limits.grant,
            resource,
            width_px: width,
            height_px: height,
            rendered_scale_numerator: placement.scale_numerator,
            rendered_scale_denominator: placement.scale_denominator,
            pixel_format: 1,
            chunk_count: height.div_ceil(rows),
            total_bytes: u64::from(stride) * u64::from(height),
        };
        self.begin_isb(transaction, description.clone(), self.last_now)?;
        let pixels = Arc::new(SheetPixels(description));
        let key = SheetKey(Arc::downgrade(&pixels));
        self.install(resource, |_| {
            ContentResourceLease(Backing::Sheet(
                pixels,
                wake.map(reader_wake::ReaderWake::new),
            ))
        });
        Ok(key)
    }
}

#[derive(Clone)]
enum Backing {
    Cpu(CpuLease),
    #[cfg(feature = "experimental-panel-loan")]
    Sheet(Arc<SheetPixels>, Option<reader_wake::ReaderWake>),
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
pub struct ContentCpuResourceLease(CpuLease);

impl ContentCpuResourceLease {
    pub fn pixel_version(&self) -> Option<std::num::NonZeroU64> {
        self.0.owner.version
    }
    pub fn bytes(&self) -> &[u8] {
        self.0.owner.pixels.bytes()
    }
    /// Whole-backing opacity established before this immutable resource was accepted.
    pub fn opaque(&self) -> bool {
        self.0.owner.pixels.opaque()
    }
    pub fn description(&self) -> &ContentResourceBegin {
        &self.0.owner.description
    }
}

impl ContentResourceLease {
    pub(super) fn cpu(
        description: ContentResourceBegin,
        pixels: super::super::ValidatedCpuPixels,
    ) -> Self {
        #[cfg(any(
            test,
            feature = "test-support",
            feature = "experimental-panel-transfer"
        ))]
        let pixels = Pixels::Validated(pixels);
        Self(Backing::Cpu(CpuLease {
            owner: Arc::new(CpuPixels {
                description,
                pixels,
                version: crate::next_cpu_pixel_version(),
            }),
            #[cfg(feature = "experimental-panel-transfer")]
            wake: None,
        }))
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

    #[cfg(any(
        test,
        feature = "test-support",
        feature = "experimental-panel-transfer"
    ))]
    pub(super) fn panel(
        description: ContentResourceBegin,
        image: crate::WindowImageRef,
        opaque: bool,
        #[cfg(feature = "experimental-panel-transfer")] wake: Option<sophia_wake::Notifier>,
    ) -> Self {
        Self(Backing::Cpu(CpuLease {
            owner: Arc::new(CpuPixels {
                description,
                version: Some(image.id().generation),
                pixels: Pixels::Panel(image, opaque),
            }),
            #[cfg(feature = "experimental-panel-transfer")]
            wake: wake.map(reader_wake::ReaderWake::new),
        }))
    }

    #[cfg(feature = "experimental-panel-loan")]
    pub fn is_panel_sheet(&self) -> bool {
        matches!(self.0, Backing::Sheet(..))
    }

    pub fn cpu_bytes(&self) -> Option<&[u8]> {
        match &self.0 {
            #[cfg(feature = "experimental-panel-loan")]
            Backing::Sheet(..) => None,
            Backing::Cpu(resource) => Some(resource.owner.pixels.bytes()),
            #[cfg(feature = "experimental-shell-capture")]
            Backing::Captured(_) => None,
        }
    }

    pub fn into_cpu(self) -> Result<ContentCpuResourceLease, Self> {
        match self.0 {
            #[cfg(feature = "experimental-panel-loan")]
            backing @ Backing::Sheet(..) => Err(Self(backing)),
            Backing::Cpu(pixels) => Ok(ContentCpuResourceLease(pixels)),
            #[cfg(feature = "experimental-shell-capture")]
            backing @ Backing::Captured(_) => Err(Self(backing)),
        }
    }

    pub fn description(&self) -> &ContentResourceBegin {
        match &self.0 {
            #[cfg(feature = "experimental-panel-loan")]
            Backing::Sheet(pixels, _) => &pixels.0,
            Backing::Cpu(pixels) => &pixels.owner.description,
            #[cfg(feature = "experimental-shell-capture")]
            Backing::Captured(pixels) => &pixels.description,
        }
    }

    #[cfg(feature = "experimental-shell-capture")]
    pub fn captured_image(&self) -> Option<&Arc<ContentCapturedImage>> {
        match &self.0 {
            #[cfg(feature = "experimental-panel-loan")]
            Backing::Sheet(..) => None,
            Backing::Cpu(_) => None,
            Backing::Captured(pixels) => Some(&pixels.image),
        }
    }

    pub(super) fn custody_is_exclusive(&self) -> bool {
        match &self.0 {
            #[cfg(feature = "experimental-panel-loan")]
            Backing::Sheet(pixels, wake) => {
                if let Some(wake) = wake {
                    wake.arm();
                }
                Arc::strong_count(pixels) == 1
            }
            Backing::Cpu(pixels) => {
                #[cfg(feature = "experimental-panel-transfer")]
                if let Some(wake) = &pixels.wake {
                    wake.arm();
                }
                Arc::strong_count(&pixels.owner) == 1
            }
            #[cfg(feature = "experimental-shell-capture")]
            Backing::Captured(pixels) => {
                Arc::strong_count(pixels) == 1
                    && ContentCapturedImage::custody_is_exclusive(&pixels.image)
            }
        }
    }
}
