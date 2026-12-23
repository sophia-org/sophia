//! One turn of frames and input for a verified holder behind the lock.
//! The destination set is fixed by the first complete scene. Any change to it
//! ends the holder. Session supplies only the separate offscreen composition.
use super::*;
use sophia_9p_authority::driver::{Outcome, Target};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_protocol::{BufferSource, NamespaceProfile, OutputId, Transform};
use sophia_renderer_live::LiveCpuComposedFrame;
use sophia_x_authority::XWindowIngress;

pub struct View {
    input: bool,
    /// Present only until every pinned window is bound.
    ingress: Option<XWindowIngress>,
    pinned: Option<(NonZeroU64, OutputId, Vec<Target>)>,
    published: Option<LivePresentedInputProjection>,
}

impl View {
    /// Without an ingress the holder can only read frames.
    pub(crate) fn new(ingress: Option<XWindowIngress>) -> Self {
        Self {
            input: ingress.is_some(),
            ingress,
            pinned: None,
            published: None,
        }
    }

    /// Call inside `Offscreen::turn`, after local takeover. `None` repeats the
    /// last published projection. Pass a fresh image whenever it changes, and
    /// do not call this while the composition is unavailable.
    pub fn turn(
        &mut self,
        control: &mut DesktopControl,
        topology: NonZeroU64,
        scene: DriverScene<'_>,
        fresh_image: Option<&LiveCpuComposedFrame>,
    ) -> io::Result<Option<(u64, Outcome)>> {
        let result = self.advance(control, topology, scene, fresh_image);
        if result.is_err() {
            control.stop();
        }
        result
    }

    fn advance(
        &mut self,
        control: &mut DesktopControl,
        topology: NonZeroU64,
        scene: DriverScene<'_>,
        fresh_image: Option<&LiveCpuComposedFrame>,
    ) -> io::Result<Option<(u64, Outcome)>> {
        let head = scene.head;
        let current = (topology, head.output, targets(&scene).ok_or_else(denied)?);
        let pinned = self.pinned.get_or_insert_with(|| current.clone());
        if *pinned != current {
            return Err(denied());
        }
        if let Some(image) = fresh_image {
            if let Some(mut old) = self.published.take() {
                if head.epoch < old.epoch {
                    return Err(denied());
                }
                if head.epoch == old.epoch {
                    // Only a fresh frame may replace pixels without changing input routes.
                    for (before, now) in old.layers.iter_mut().zip(&head.layers) {
                        before.generation = now.generation;
                        before.damage.clone_from(&now.damage);
                        if matches!(before.source, BufferSource::CpuBuffer { .. })
                            && matches!(now.source, BufferSource::CpuBuffer { .. })
                        {
                            before.source = now.source;
                        }
                    }
                    if head != &old {
                        return Err(denied());
                    }
                }
            }
            control.publish(topology.get(), head, image)?;
            self.published = Some(head.clone());
        } else if self.published.as_ref() != Some(head) {
            return Err(denied());
        }
        if let Some(ingress) = &self.ingress {
            match control.bind_x(ingress.clone(), &pinned.2, std::convert::identity) {
                Ok(()) => self.ingress = None,
                // Nothing is bound yet. Leave both streams unread this turn.
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        if !self.input {
            control.pump()?;
            return Ok(None);
        }
        match control.commit(&[scene])? {
            Some((_, Outcome::TargetRetired | Outcome::GrantEnded)) => Err(denied()),
            decision => Ok(decision),
        }
    }
}

/// Every committed window, sorted, or nothing if one is missing, repeated,
/// unrouted, transformed or outside the single confined namespace.
fn targets(scene: &DriverScene<'_>) -> Option<Vec<Target>> {
    let head = scene.head;
    let layers = &head.layers;
    if !head.output.is_valid()
        || layers.len() > sophia_protocol::POLICY_MAX_SURFACES
        || layers.len() != scene.committed.len()
        || head.chrome_occlusion.is_some()
        || head.descriptor_occlusion.is_some()
        || !head.tab_occlusions.is_empty()
        || !head.chrome_targets.is_empty()
        || !head.descriptor_targets.is_empty()
    {
        return None;
    }
    let mut targets = Vec::with_capacity(layers.len());
    for state in scene.committed {
        let mut matches = layers.iter().filter(|l| l.surface == state.surface);
        let (Some(layer), None) = (matches.next(), matches.next()) else {
            return None;
        };
        let application = scene.routes.admission_for_surface(state.surface)?;
        if !state.surface.is_valid()
            || !application.is_valid()
            || application.namespace.profile != NamespaceProfile::Confined
            || layer.namespace != Some(application.namespace.id)
            || layer.output.is_some_and(|id| id != head.output)
            || layer.geometry != state.geometry
            || layer.geometry.is_empty()
            || layer.transform != Transform::IDENTITY
            || layer.translation.is_some()
            || layer.crop.is_some()
            || layer.opacity != 1.0
        {
            return None;
        }
        targets.push(Target {
            surface: state.surface,
            application,
        });
    }
    targets.sort_unstable_by_key(|t| t.surface);
    let namespace = targets.first()?.application.namespace;
    (targets.iter().all(|t| t.application.namespace == namespace)
        && targets.windows(2).all(|t| t[0].surface != t[1].surface))
    .then_some(targets)
}
