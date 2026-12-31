//! Resolve opacity from the same owned sources that will lower the plan.
use sophia_engine::{
    HeadCompositionPlan, HeadCompositionPlanError, HeadLayerBinding, HeadRenderTarget,
    OutputSceneSnapshot, build_output_head_plans_with_source_opacity,
};
use sophia_renderer_live::{
    LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888, LiveOwnedHeadCompositionSource,
    LiveOwnedHeadCompositionSourceKind,
};

pub(super) fn build(
    snapshot: &OutputSceneSnapshot,
    targets: &[HeadRenderTarget],
    sources: &[LiveOwnedHeadCompositionSource],
) -> Result<Vec<HeadCompositionPlan>, HeadCompositionPlanError> {
    build_output_head_plans_with_source_opacity(snapshot, targets, &|layer| {
        opaque_source(layer, sources)
    })
}

fn opaque_source(layer: &HeadLayerBinding, sources: &[LiveOwnedHeadCompositionSource]) -> bool {
    // A retained renderer image can have the same logical DMA-BUF handle.
    // Only an unambiguous match to the actual frame proves pixel opacity.
    let mut matches = sources
        .iter()
        .filter(|source| source.surface == layer.surface && source.source == layer.source);
    let Some(source) = matches.next() else {
        return false;
    };
    let LiveOwnedHeadCompositionSourceKind::DmaBuf { frame, .. } = &source.kind else {
        return false;
    };
    matches.next().is_none()
        && frame.format == LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888
        && i32::try_from(frame.width) == Ok(layer.source_pixel_size.width)
        && i32::try_from(frame.height) == Ok(layer.source_pixel_size.height)
}
