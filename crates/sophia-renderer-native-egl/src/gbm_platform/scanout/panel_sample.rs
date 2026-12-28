//! A private texture lives for just one composition, including all damage passes.
use super::*;
use crate::exchange::{Observation, Uncertain};
use NativeGbmScanoutBufferExportDetail as Detail;
use khronos_egl as egl;
type Egl = egl::DynamicInstance<egl::EGL1_5>;

pub(super) fn count(frame: NativeCompositionFrame<'_>) -> usize {
    frame
        .layers
        .iter()
        .filter(|l| matches!(l, NativeCompositionLayer::Panel(_)))
        .count()
}

pub(super) fn admitted(count: usize, readback: bool) -> bool {
    count == 0 || (count == 1 && !readback)
}

fn intersects(
    size: (u32, u32),
    target: GlCompositionRect,
    clip: Option<GlCompositionRect>,
    pass: Option<GlCompositionRect>,
) -> bool {
    let (mut left, mut top, mut right, mut bottom) = (0, 0, i64::from(size.0), i64::from(size.1));
    for r in [Some(target), clip, pass].into_iter().flatten() {
        left = left.max(i64::from(r.x));
        top = top.max(i64::from(r.y));
        right = right.min(i64::from(r.x) + i64::from(r.width));
        bottom = bottom.min(i64::from(r.y) + i64::from(r.height));
    }
    left < right && top < bottom
}

fn ready(prior: Option<Observation>, sample: bool) -> Result<(), Detail> {
    match prior {
        Some(Observation::Failed) => Err(Detail::InvalidRendererImageId),
        Some(Observation::Pending) if sample => Err(Detail::PanelReadPending),
        _ => Ok(()),
    }
}

pub(super) struct Texture<'a>(&'a PersistentXrgb8888GlPipeline, glow::NativeTexture);
impl Drop for Texture<'_> {
    fn drop(&mut self) {
        // SAFETY: the submitting context remains current throughout this scope.
        unsafe { self.0.delete_texture(self.1) };
    }
}

impl NativePanelCompositionLayer<'_> {
    fn contributes(&self, size: (u32, u32), pass: Option<GlCompositionRect>) -> bool {
        self.alpha > 0.0 && intersects(size, self.target.into(), self.clip.map(Into::into), pass)
    }

    pub(super) fn draw(
        &self,
        pipeline: &PersistentXrgb8888GlPipeline,
        texture: Option<&Texture<'_>>,
        frame: NativeCompositionFrame<'_>,
        pass: Option<GlCompositionRect>,
    ) -> Result<(), Detail> {
        if !self.contributes((frame.width, frame.height), pass) {
            return Ok(());
        }
        if !self.view.visible() {
            return Err(Detail::PanelReadPending);
        }
        pipeline
            .draw_texture_layer(
                texture.ok_or(Detail::InvalidRendererImageId)?.1,
                self.view.size(),
                self.target.into(),
                self.clip.map(Into::into),
                self.alpha,
                crate::NativeCompositionAlphaMode::Opaque,
                self.sampling,
                frame.trace,
            )
            .map_err(|_| Detail::CompositionDrawFailed)
    }
}

pub(super) fn selected<'a>(
    frame: NativeCompositionFrame<'a>,
    passes: &[Option<GlCompositionRect>],
) -> Option<&'a crate::exchange::capture::PanelView> {
    frame.layers.iter().find_map(|l| match l {
        NativeCompositionLayer::Panel(layer)
            if passes
                .iter()
                .any(|p| layer.contributes((frame.width, frame.height), *p)) =>
        {
            Some(layer.view)
        }
        _ => None,
    })
}

pub(super) fn compose(
    egl: &Egl,
    display: egl::Display,
    target: &mut NativeRenderTarget,
    reads: &mut panel_read::PanelReads,
    frame: NativeCompositionFrame<'_>,
    passes: &[Option<GlCompositionRect>],
    draw: impl FnOnce(&PersistentXrgb8888GlPipeline, Option<&Texture<'_>>) -> Result<(), Detail>,
) -> Result<(), Detail> {
    if frame
        .layers
        .iter()
        .any(|layer| matches!(layer, NativeCompositionLayer::Panel(panel) if !panel.view.visible()))
    {
        return Err(Detail::PanelReadPending);
    }
    let view = selected(frame, passes);
    let prior = reads.observe(egl, display, target);
    if prior == Some(Observation::Failed) {
        tracing::error!("lost panel read during composition");
        if view.is_some() {
            return Err(Detail::PanelReadPending);
        }
    } else {
        ready(prior, view.is_some())?;
    }
    let Some(view) = view else {
        return draw(&target.pipeline, None);
    };
    if !view.visible() {
        return Err(Detail::PanelReadPending);
    }
    let result = reads.issue(
        egl,
        display,
        target,
        Some(view.picture()),
        |pipeline, sample| {
            let Some(plane) = view.plane(sample) else {
                return if view.visible() {
                    Err(Uncertain)
                } else {
                    Ok(())
                };
            };
            if !plane.is_valid()
                || (plane.width, plane.height) != view.size()
                || plane.format != 0x3432_5258
                || plane.modifier != 0
                || plane.plane_count != 1
                || !plane.planes[0].is_some_and(|p| {
                    p.offset == 0 && p.stride % 4 == 0 && plane.width <= p.stride / 4
                })
            {
                return Err(Uncertain);
            }
            let image = create_dma_buf_image(egl, display, plane).map_err(|_| Uncertain)?;
            // SAFETY: fresh image of this view, bound on its consuming GL context.
            let texture = unsafe { pipeline.create_egl_image_texture(egl, image.as_ptr()) }
                .map(|t| Texture(pipeline, t));
            // The GL sibling retains storage after the temporary EGLImage is destroyed.
            egl.destroy_image(display, image).map_err(|_| Uncertain)?;
            let texture = texture.map_err(|_| Uncertain)?;
            // A revoked later pass still owes proof for every earlier sample.
            match draw(pipeline, Some(&texture)) {
                Ok(()) | Err(Detail::PanelReadPending) => (),
                Err(_) => return Err(Uncertain),
            }
            drop(texture);
            pipeline.validate_composition().map_err(|_| Uncertain)?;
            Ok(())
        },
    );
    match result {
        Ok(Some(Observation::Pending | Observation::Complete)) if view.visible() => Ok(()),
        Ok(_) => Err(Detail::PanelReadPending),
        _ => Err(Detail::InvalidRendererImageId),
    }
}

impl<T: AsFd> NativeGbmRenderedScanoutContext<T> {
    pub fn panel_read_pending(&self) -> bool {
        self.panel_reads.pending()
    }

    /// One zero-time observation per pending context. True requests another wake.
    pub fn poll_panel_reads(&mut self) -> Result<bool, Detail> {
        if !self.panel_read_pending() {
            return Ok(false);
        }
        let saved = NativeCaptureCurrent::save(&self.egl);
        let result = self.poll_current_panel_targets();
        self.egl
            .make_current(
                saved.display.unwrap_or(self.display),
                saved.draw,
                saved.read,
                saved.context,
            )
            .map_err(|_| Detail::EglMakeCurrentFailed)?;
        result
    }

    fn poll_current_panel_targets(&mut self) -> Result<bool, Detail> {
        let targets = self.composition_target.iter().chain(
            self.target_sets
                .values()
                .flat_map(|set| set.targets.iter().flatten()),
        );
        for p in targets {
            let context = p.target.egl_context;
            if !self.panel_reads.contains(self.display, context) {
                continue;
            }
            let surface = p.surface.egl_surface();
            if self
                .egl
                .make_current(self.display, Some(surface), Some(surface), Some(context))
                .is_err()
            {
                self.panel_reads.abandon(&self.egl, self.display, context);
                return Err(Detail::EglMakeCurrentFailed);
            }
            ready(
                self.panel_reads.observe(&self.egl, self.display, &p.target),
                false,
            )?;
        }
        Ok(self.panel_read_pending())
    }
}

#[cfg(test)]
#[path = "../../../tests/support/panel_sample.rs"]
mod tests;
