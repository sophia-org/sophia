//! The CPU backing uses the same immutable source as native composition.
use super::*;
use sophia_engine::{CompositorContentImage, CompositorNodeId};

pub(super) fn is_preview(image: &CompositorContentImage) -> bool {
    matches!(image.node, CompositorNodeId::BackgroundPreview { .. })
}

pub(super) fn element(
    content: &CompositorContentImage,
    output: HeadlessOutput,
) -> Result<Option<LiveCpuCompositionElementRef<'_>>, Box<dyn std::error::Error>> {
    if content.output_size_px != output.size {
        // A lock image sized for another head of a mirrored
        // output is left out here: the fill beneath it still
        // covers the head, and the cover never fails closed
        // into an error.
        if matches!(
            content.resource,
            sophia_engine::CompositorImageSource::Lock(_)
        ) {
            return Ok(None);
        }
        return Err("shell content targets a stale output size".into());
    }
    // Ordinary CPU layers copy exact texels. A single opaque
    // fallback texel fills its placement, including in a preview.
    if let sophia_engine::CompositorImageSource::Background(image) = &content.resource
        && let &[blue, green, red, 255] = image.bytes()
    {
        return Ok(Some(LiveCpuCompositionElementRef::Solid {
            opacity: 255,
            geometry: content.geometry_px,
            color: sophia_engine::CompositorRgb8 { red, green, blue },
        }));
    }
    let layer = LiveCpuCompositionLayerRef {
        geometry: content.geometry_px,
        buffer: LiveCpuBufferSourceRef {
            pixel_version: None,
            handle: match &content.resource {
                sophia_engine::CompositorImageSource::Shell(lease) => {
                    lease.description().resource.id
                }
                sophia_engine::CompositorImageSource::Background(image) => {
                    image.pixel_version().get()
                }
                sophia_engine::CompositorImageSource::Lock(image) => {
                    crate::lock_image_handle(image.identity)
                }
                // Its bytes are None below: refused.
                #[cfg(feature = "experimental-combined-frame-job")]
                sophia_engine::CompositorImageSource::Provisional(begin) => begin.resource.id,
            },
            size: content.size_px,
            stride: content.stride,
            format: content.format,
            generation: content.generation,
            bytes: content
                .resource
                .cpu_bytes()
                .ok_or("GPU content is unavailable to the CPU renderer")?,
        },
    };
    Ok(Some(if is_preview(content) {
        LiveCpuCompositionElementRef::ScaledLayer {
            layer,
            clip: content.geometry_px,
            opacity_millis: 1_000,
        }
    } else {
        LiveCpuCompositionElementRef::Layer(layer)
    }))
}
