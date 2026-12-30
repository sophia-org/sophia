//! Admission on the ordinary Session path. Test-only requests own no presentation.
use super::{
    LiveProductionNativeScanout, composition_installation::CompositionInstallation,
    composition_queue::LiveProductionQueuedMirrorHeadFrame,
};
use sophia_protocol::{Rect, Size, Transform};
use sophia_renderer_live::{
    LiveCompositionPlacement, LiveCpuPixelStorage, LiveOwnedMixedCompositionLayer as Layer,
};
mod kms;

#[derive(Default)]
pub(super) struct CardPanelProbe {
    #[cfg(feature = "experimental-panel-overlay-flip")]
    pub(super) reserved: Option<std::sync::Arc<crate::drm::panel_flip::Plane>>,
    #[cfg(feature = "experimental-sustained-panel")]
    attempted: Option<(u64, u64, u64, Rect)>,
    visits: usize,
    admitted: usize,
}

struct Panel<'a> {
    opacity: Option<bool>,
    rect: Rect,
    bytes: &'a [u8],
    stride: usize,
}

impl Panel<'_> {
    fn is_opaque(&self) -> bool {
        self.opacity.unwrap_or_else(|| {
            self.bytes.chunks_exact(self.stride).all(|row| {
                row[..self.rect.width as usize * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[3] == 255)
            })
        })
    }
}

fn placement_matches(size: Size, placement: LiveCompositionPlacement, output: Size) -> bool {
    let r = placement.target;
    let contained = |outer: Rect| {
        r.x >= outer.x
            && r.y >= outer.y
            && i64::from(r.x) + i64::from(r.width) <= i64::from(outer.x) + i64::from(outer.width)
            && i64::from(r.y) + i64::from(r.height) <= i64::from(outer.y) + i64::from(outer.height)
    };
    size.width > 0
        && size.height > 0
        && r.width == size.width
        && r.height == size.height
        && contained(Rect {
            x: 0,
            y: 0,
            width: output.width,
            height: output.height,
        })
        && placement.clip.is_none_or(contained)
        && placement.transform == Transform::IDENTITY
        && placement.alpha == 1.0
        && placement.sampling == sophia_engine::HeadSamplingClass::Exact
}

fn admit(layers: &[Layer], output: Size) -> Result<Panel<'_>, &'static str> {
    let full = Rect {
        x: 0,
        y: 0,
        width: output.width,
        height: output.height,
    };
    let (buffer, placement) = match layers {
        // Native composition clears to black before drawing the scene layers.
        [Layer::Cpu { buffer, placement }] => (buffer, placement),
        [
            Layer::Solid { geometry, .. },
            Layer::Cpu { buffer, placement },
        ] => {
            if *geometry != full {
                return Err("background");
            }
            (buffer, placement)
        }
        _ => return Err("layers"),
    };
    if !placement_matches(buffer.size, *placement, output) {
        return Err("placement");
    }
    let LiveCpuPixelStorage::Content(lease) = &buffer.bytes else {
        return Err("custody");
    };
    let desc = lease.description();
    if buffer.pixel_version.is_none()
        || buffer.pixel_version.map(|revision| revision.id()) != lease.pixel_version()
    {
        return Err("version");
    }
    if !cfg!(target_endian = "little")
        || ![
            drm::buffer::DrmFourcc::Xrgb8888 as u32,
            drm::buffer::DrmFourcc::Argb8888 as u32,
        ]
        .contains(&buffer.format)
    {
        return Err("format");
    }
    let stride = buffer.stride as usize;
    let w = buffer.size.width as usize;
    let h = buffer.size.height as usize;
    if usize::try_from(desc.width_px) != Ok(w)
        || usize::try_from(desc.height_px) != Ok(h)
        || w.checked_mul(4).is_none_or(|n| n > stride)
        || stride.checked_mul(h) != Some(lease.bytes().len())
    {
        return Err("layout");
    }
    Ok(Panel {
        // With padding the visible rows can be opaque even if the backing isn't.
        opacity: if buffer.format == drm::buffer::DrmFourcc::Xrgb8888 as u32 {
            Some(true)
        } else {
            (stride == w * 4).then(|| lease.opaque())
        },
        rect: placement.target,
        bytes: lease.bytes(),
        stride,
    })
}

// An overlay belongs to the DRM file submitting it. A card with multiple heads
// needs plane arbitration, and a logical mirror needs joint retirement.
fn independent_panel_head(
    card_heads: &[sophia_engine::RenderHeadId],
    target: sophia_engine::RenderHeadId,
    mirrored: bool,
) -> bool {
    !mirrored && card_heads == [target]
}

impl LiveProductionNativeScanout {
    pub(super) fn observe_panel_overlay(
        &mut self,
        installation: CompositionInstallation,
        queued: &LiveProductionQueuedMirrorHeadFrame,
    ) {
        let head = &self.heads[queued.head_index];
        let group = &mut self.groups[head.group];
        let stats = &mut group.panel_overlay;
        #[cfg(feature = "experimental-sustained-panel")]
        {
            self.exporters[queued.head_index].panel_trial.eligible = None;
        }
        stats.visits += 1;
        let result =
            if !independent_panel_head(group.session.heads(), head.head, installation.mirrored) {
                Err("outputs")
            } else if head.selection.size
                != (Size {
                    width: 1920,
                    height: 1080,
                })
            {
                Err("mode")
            } else if queued.capture_reservation.is_some() {
                Err("capture")
            } else if head.presented_content.is_none() {
                Err("bootstrap")
            } else {
                admit(&queued.frame.layers, head.selection.size)
            };
        let class = match result {
            Ok(panel) => {
                stats.admitted += 1;
                // Wait for steady presentation before querying the target. Earlier offers
                // can legitimately arrive while the primary is still being established.
                // The hardware qualification holds shade 127 at generations 255 and 383.
                #[cfg(feature = "experimental-sustained-panel")]
                let start = {
                    let trial = &mut self.exporters[queued.head_index].panel_trial;
                    trial.pending = None;
                    // The Session requires a nonblack renderer sample before clean shutdown.
                    let eligible = head.nonzero_exports > 0
                        && !(cfg!(feature = "experimental-sustained-panel-check")
                            && stats.admitted == 383)
                        && matches!(queued.frame.layers.as_slice(), [Layer::Cpu { .. }])
                        && panel.rect.width == 1920
                        && panel.rect.height == 24
                        && panel.is_opaque();
                    if let Some(pool) = &mut trial.pool
                        && eligible
                        && pool.matches(queued.identity, panel.rect)
                    {
                        if !trial.refused {
                            trial.eligible = Some(queued.identity);
                        }
                        false
                    } else {
                        let key = (
                            queued.identity.owner(),
                            queued.identity.head().raw(),
                            queued.identity.target_generation(),
                            panel.rect,
                        );
                        let attempt = eligible
                            && !trial.plane.as_ref().is_some_and(|p| p.active())
                            && stats.attempted != Some(key);
                        if attempt {
                            stats.attempted = Some(key);
                        }
                        attempt
                    }
                };
                #[cfg(not(feature = "experimental-sustained-panel"))]
                let start = stats.admitted
                    == if cfg!(feature = "experimental-panel-overlay-flip") {
                        255
                    } else {
                        32
                    };
                if start {
                    let card = group.session.card();
                    let result = if panel.is_opaque() {
                        kms::validate(card, head.selection, panel.rect)
                    } else {
                        Err(std::io::Error::other("panel contains transparency"))
                    };
                    match result {
                        Ok(plane) => {
                            #[cfg(feature = "experimental-panel-overlay-flip")]
                            if let [Layer::Cpu { .. }] = queued.frame.layers.as_slice() {
                                let trial = crate::drm::panel_flip::PanelBuffers::allocate(
                                    card,
                                    head.selection,
                                    plane,
                                    queued.identity,
                                    panel.rect,
                                    panel.bytes,
                                    panel.stride,
                                );
                                match trial {
                                    Ok(buffers) => {
                                        #[cfg(feature = "experimental-sustained-panel")]
                                        let Ok(pool) = crate::drm::panel_flip::Pool::new(&buffers)
                                        else {
                                            return;
                                        };
                                        #[cfg(feature = "experimental-sustained-panel")]
                                        tracing::info!(
                                            "sophia_panel_pool allocated=3 frame={}",
                                            queued.identity.frame()
                                        );
                                        let plane = buffers.plane.clone();
                                        stats.reserved = Some(plane.clone());
                                        self.exporters[queued.head_index].panel_trial =
                                            crate::drm::panel_flip::Trial {
                                                plane: Some(plane),
                                                pending: Some(buffers),
                                                #[cfg(feature = "experimental-sustained-panel")]
                                                pool: Some(pool),
                                                ..Default::default()
                                            };
                                    }
                                    Err(e) => tracing::warn!(
                                        "sophia_panel_flip outcome=allocation_failed error={e}"
                                    ),
                                }
                            }
                            tracing::info!(
                                "sophia_panel_overlay_probe outcome=accepted plane={} frame={} head={} target_generation={} width={} height={}",
                                plane,
                                queued.identity.frame(),
                                head.head.raw(),
                                queued.identity.target_generation(),
                                panel.rect.width,
                                panel.rect.height
                            );
                        }
                        Err(e) => tracing::warn!(
                            "sophia_panel_overlay_probe outcome=rejected frame={} error={}",
                            queued.identity.frame(),
                            e
                        ),
                    }
                }
                "admitted"
            }
            Err(reason) => reason,
        };
        if stats.visits.is_power_of_two() || stats.visits.is_multiple_of(256) {
            tracing::info!(
                "sophia_panel_overlay_scene visits={} admitted={} class={} layers={} shape={:?}",
                stats.visits,
                stats.admitted,
                class,
                queued.frame.layers.len(),
                queued
                    .frame
                    .layers
                    .iter()
                    .take(8)
                    .map(|layer| match layer {
                        Layer::Solid { .. } => "solid",
                        Layer::Cpu { .. } => "cpu",
                        Layer::DmaBuf { .. } => "dmabuf",
                        Layer::RendererImage { .. } => "image",
                        #[cfg(all(
                            feature = "experimental-panel-loan",
                            target_os = "linux",
                            target_pointer_width = "64",
                            target_has_atomic = "64"
                        ))]
                        Layer::Panel { .. } => "private_panel",
                        Layer::Snapshot { .. } => "snapshot",
                        #[cfg(feature = "experimental-shell-capture")]
                        Layer::ManagedCapture { .. } => "capture",
                    })
                    .collect::<Vec<_>>()
            );
        }
    }
}

mod tests;
