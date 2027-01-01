use super::*;
use std::num::NonZeroU64;
use std::sync::Arc;

/// A trusted compositor owner supplies a complete immutable, opaque BGRA image.
/// Its exact allocation and debit live together through the last renderer use.
/// The version is unique in the renderer's immutable CPU pixel namespace.
pub trait BackgroundPixels: Send + Sync {
    fn size(&self) -> Size;
    fn bytes(&self) -> &[u8];
    fn pixel_version(&self) -> NonZeroU64;
}

impl CompositorDisplayList {
    /// Insert the base layer once, before every window and decoration.
    pub fn prepend_background(
        &mut self,
        output_size_px: Size,
        pixels: Arc<dyn BackgroundPixels>,
    ) -> Result<(), CompositorDisplayListError> {
        if self.commands.len() >= MAX_COMPOSITOR_DISPLAY_COMMANDS {
            return Err(CompositorDisplayListError::CapacityExceeded);
        }
        if self
            .content_images()
            .any(|image| matches!(image.node, CompositorNodeId::Background { .. }))
        {
            return Err(CompositorDisplayListError::InvalidOutput);
        }
        let image = CompositorContentImage::background(self.output, output_size_px, pixels)?;
        self.commands
            .insert(0, CompositorDisplayCommand::ContentImage(image));
        Ok(())
    }
}

impl CompositorContentImage {
    /// Validate the base image once, before deriving any scaled placements.
    pub fn background(
        output: OutputId,
        output_size_px: Size,
        pixels: Arc<dyn BackgroundPixels>,
    ) -> Result<Self, CompositorDisplayListError> {
        let size = pixels.size();
        let stride = u32::try_from(size.width)
            .ok()
            .and_then(|w| w.checked_mul(4))
            .ok_or(CompositorDisplayListError::InvalidOutput)?;
        let len = usize::try_from(size.height)
            .ok()
            .and_then(|h| h.checked_mul(stride as usize));
        if output_size_px.width <= 0
            || output_size_px.height <= 0
            || (size != output_size_px
                && size
                    != (Size {
                        width: 1,
                        height: 1,
                    }))
            || len != Some(pixels.bytes().len())
        {
            return Err(CompositorDisplayListError::InvalidOutput);
        }
        Ok(Self {
            node: CompositorNodeId::Background { output },
            generation: pixels.pixel_version().get(),
            output_size_px,
            geometry_px: Rect {
                x: 0,
                y: 0,
                width: output_size_px.width,
                height: output_size_px.height,
            },
            size_px: size,
            stride,
            format: sophia_renderer_live_format_argb8888(),
            resource: CompositorImageSource::Background(pixels),
        })
    }
}

/// Where a content image's pixels come from. Each source keeps its own
/// identity and its own texture handle space, so no source can name, or be
/// drawn as, another's pixels.
#[derive(Clone)]
pub enum CompositorImageSource {
    Background(Arc<dyn BackgroundPixels>),
    /// A shell component's accepted resource, under its content grant.
    Shell(sophia_runtime::ContentResourceLease),
    /// A lock provider's image, shown only while its lock covers the output.
    Lock(crate::SessionLockImage),
    /// A combined frame job's candidate image, placed by its admitted
    /// description alone (G3-3). It holds no pixels and no lease: nothing can
    /// render, install or admit it, and it grants no authority.
    #[cfg(feature = "experimental-combined-frame-job")]
    Provisional(sophia_protocol::ContentResourceBegin),
}

/// The comparable, non-owning identity of a source: no pixels are retained.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CompositorImageSourceIdentity {
    Background(NonZeroU64),
    Shell(sophia_protocol::ContentResourceBegin),
    Lock(crate::SessionLockImageIdentity),
}

impl CompositorImageSourceIdentity {
    /// The shell resource this names, if it is shell content.
    pub fn shell(&self) -> Option<&sophia_protocol::ContentResourceBegin> {
        match self {
            Self::Shell(begin) => Some(begin),
            Self::Background(_) | Self::Lock(_) => None,
        }
    }
}

impl From<sophia_runtime::ContentResourceLease> for CompositorImageSource {
    fn from(lease: sophia_runtime::ContentResourceLease) -> Self {
        Self::Shell(lease)
    }
}

impl CompositorImageSource {
    pub fn identity(&self) -> CompositorImageSourceIdentity {
        match self {
            Self::Background(image) => {
                CompositorImageSourceIdentity::Background(image.pixel_version())
            }
            Self::Shell(lease) => CompositorImageSourceIdentity::Shell(lease.description().clone()),
            Self::Lock(image) => CompositorImageSourceIdentity::Lock(image.identity),
            // The resource it will be once installed; local to provisional
            // composition, never an installed identity.
            #[cfg(feature = "experimental-combined-frame-job")]
            Self::Provisional(begin) => CompositorImageSourceIdentity::Shell(begin.clone()),
        }
    }

    pub fn cpu_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Background(image) => Some(image.bytes()),
            Self::Shell(lease) => lease.cpu_bytes(),
            Self::Lock(image) => Some(&image.pixels),
            #[cfg(feature = "experimental-combined-frame-job")]
            Self::Provisional(_) => None,
        }
    }

    /// The shell lease, for shell content admission; a lock image is never
    /// shell content.
    pub fn shell(&self) -> Option<&sophia_runtime::ContentResourceLease> {
        match self {
            Self::Shell(lease) => Some(lease),
            Self::Background(_) | Self::Lock(_) => None,
            // Not a lease: shell content admission refuses it.
            #[cfg(feature = "experimental-combined-frame-job")]
            Self::Provisional(_) => None,
        }
    }
}

/// One immutable image placed in output-local physical pixels. The source
/// is carried through every native frame clone so its release cannot precede
/// the last scanout reference.
#[derive(Clone)]
pub struct CompositorContentImage {
    pub node: CompositorNodeId,
    pub generation: u64,
    pub output_size_px: Size,
    pub geometry_px: Rect,
    pub size_px: Size,
    pub stride: u32,
    pub format: u32,
    pub resource: CompositorImageSource,
}

impl core::fmt::Debug for CompositorContentImage {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("CompositorContentImage")
            .field("node", &self.node)
            .field("generation", &self.generation)
            .field("output_size_px", &self.output_size_px)
            .field("geometry_px", &self.geometry_px)
            .field("size_px", &self.size_px)
            .field("stride", &self.stride)
            .field("format", &self.format)
            .finish_non_exhaustive()
    }
}

impl PartialEq for CompositorContentImage {
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node
            && self.generation == other.generation
            && self.output_size_px == other.output_size_px
            && self.geometry_px == other.geometry_px
            && self.size_px == other.size_px
            && self.stride == other.stride
            && self.format == other.format
            && self.resource.identity() == other.resource.identity()
    }
}

impl Eq for CompositorContentImage {}

/// Non-owning facts used by damage and presented-input history. No pixel
/// allocation or renderer lease can be retained by this record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompositorContentIdentity {
    pub node: CompositorNodeId,
    pub generation: u64,
    pub output_size_px: Size,
    pub geometry_px: Rect,
    pub size_px: Size,
    pub stride: u32,
    pub format: u32,
    pub resource: CompositorImageSourceIdentity,
    pub source_bytes: usize,
}

impl CompositorContentIdentity {
    pub(super) fn valid_for<C: CompositorContentMetadata>(
        &self,
        list: &CompositorDisplayList<C>,
        index: usize,
        stamp_owner: Option<u64>,
    ) -> bool {
        let source_valid = match (self.node, &self.resource) {
            (
                CompositorNodeId::Background { output },
                CompositorImageSourceIdentity::Background(version),
            ) => index == 0 && output == list.output && self.generation == version.get(),
            (
                CompositorNodeId::BackgroundPreview {
                    output,
                    owner_epoch,
                    id,
                },
                CompositorImageSourceIdentity::Background(version),
            ) => {
                // Only reuse this output's base pixels under its active stamp.
                let Some(CompositorDisplayCommand::ContentImage(base)) = list.commands.first()
                else {
                    return false;
                };
                let base = base.content_identity();
                output == list.output
                    && id != 0
                    && stamp_owner == Some(owner_epoch)
                    && base.node == CompositorNodeId::Background { output }
                    && base.resource == self.resource
                    && self.generation == version.get()
                    && base.output_size_px == self.output_size_px
                    && base.size_px == self.size_px
            }
            (
                CompositorNodeId::Background { .. } | CompositorNodeId::BackgroundPreview { .. },
                _,
            )
            | (_, CompositorImageSourceIdentity::Background(_)) => false,
            _ => true,
        };
        source_valid
            && self.generation != 0
            && self.output_size_px.width > 0
            && self.output_size_px.height > 0
            && !self.geometry_px.is_empty()
            && self.size_px.width > 0
            && self.size_px.height > 0
            && self.stride
                == u32::try_from(self.size_px.width)
                    .ok()
                    .and_then(|width| width.checked_mul(4))
                    .unwrap_or(0)
            && self.format == sophia_renderer_live_format_argb8888()
            && self.source_bytes
                == usize::try_from(self.stride)
                    .ok()
                    .and_then(|stride| {
                        usize::try_from(self.size_px.height)
                            .ok()
                            .and_then(|height| stride.checked_mul(height))
                    })
                    .unwrap_or(usize::MAX)
    }
}

/// Metadata common to a live composition source and its non-owning history.
pub trait CompositorContentMetadata {
    fn content_identity(&self) -> CompositorContentIdentity;
}

impl CompositorContentMetadata for CompositorContentImage {
    fn content_identity(&self) -> CompositorContentIdentity {
        CompositorContentIdentity {
            node: self.node,
            generation: self.generation,
            output_size_px: self.output_size_px,
            geometry_px: self.geometry_px,
            size_px: self.size_px,
            stride: self.stride,
            format: self.format,
            resource: self.resource.identity(),
            source_bytes: match &self.resource {
                CompositorImageSource::Shell(lease) => {
                    usize::try_from(lease.description().total_bytes).unwrap_or(usize::MAX)
                }
                CompositorImageSource::Background(image) => image.bytes().len(),
                CompositorImageSource::Lock(image) => image.pixels.len(),
                #[cfg(feature = "experimental-combined-frame-job")]
                CompositorImageSource::Provisional(begin) => {
                    usize::try_from(begin.total_bytes).unwrap_or(usize::MAX)
                }
            },
        }
    }
}

impl CompositorContentMetadata for CompositorContentIdentity {
    fn content_identity(&self) -> CompositorContentIdentity {
        self.clone()
    }
}

pub type CompositorDamageList = CompositorDisplayList<CompositorContentIdentity>;

impl From<CompositorDisplayList> for CompositorDamageList {
    fn from(value: CompositorDisplayList) -> Self {
        Self {
            output: value.output,
            commands: value
                .commands
                .into_iter()
                .map(|command| match command {
                    CompositorDisplayCommand::Surface { surface } => {
                        CompositorDisplayCommand::Surface { surface }
                    }
                    CompositorDisplayCommand::SurfaceInstance(instance) => {
                        CompositorDisplayCommand::SurfaceInstance(instance)
                    }
                    CompositorDisplayCommand::PresentationStamp(stamp) => {
                        CompositorDisplayCommand::PresentationStamp(stamp)
                    }
                    CompositorDisplayCommand::Border(value) => {
                        CompositorDisplayCommand::Border(value)
                    }
                    CompositorDisplayCommand::Rect(value) => CompositorDisplayCommand::Rect(value),
                    CompositorDisplayCommand::Text(value) => CompositorDisplayCommand::Text(value),
                    CompositorDisplayCommand::IndicatorStrip(value) => {
                        CompositorDisplayCommand::IndicatorStrip(value)
                    }
                    CompositorDisplayCommand::ContentImage(value) => {
                        CompositorDisplayCommand::ContentImage(value.content_identity())
                    }
                })
                .collect(),
        }
    }
}
