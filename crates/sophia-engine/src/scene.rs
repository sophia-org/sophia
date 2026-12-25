use sophia_protocol::{BufferSource, LayerSnapshot, Size};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompositorRgb8 {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeadSamplingClass {
    Exact,
    Downsampled,
    Upsampled,
    /// One axis reduces while the other enlarges.
    Mixed,
}

/// Classifies the actual raster extent against the rectangle it will fill.
///
/// Density selects an authority variant; it does not say what the renderer
/// draws. A stale or inset raster may have the requested density while spanning
/// a different extent, so sampling evidence and filter damage must compare the
/// two pixel rectangles directly.
pub const fn head_sampling_class(source: Size, target: Size) -> HeadSamplingClass {
    let reduces = target.width < source.width || target.height < source.height;
    let enlarges = target.width > source.width || target.height > source.height;
    if !reduces && !enlarges {
        HeadSamplingClass::Exact
    } else if reduces && enlarges {
        HeadSamplingClass::Mixed
    } else if reduces {
        HeadSamplingClass::Downsampled
    } else {
        HeadSamplingClass::Upsampled
    }
}

pub(crate) fn should_render(layer: &LayerSnapshot) -> bool {
    layer.opacity > 0.0 && !layer.geometry.is_empty() && layer.source != BufferSource::None
}
