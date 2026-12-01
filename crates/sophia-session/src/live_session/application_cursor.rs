//! Which cursor the pointer shows over an application's surface.
//!
//! The Session decides which presented surface the pointer is over and
//! whether an application's cursor may show at all. The surface's authority
//! says which cursor it asks for there. Nothing here delivers input, moves
//! focus or touches a lease.
use std::collections::BTreeMap;

use sophia_engine::CursorAsset;
use sophia_protocol::{
    AuthorityCursorAppearance, AuthorityPointerCursor, AuthorityPointerCursorContext, DeviceId,
    Point, SeatId, SurfaceId,
};

use super::*;

/// The application surface the pointer is over, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PresentedCursorTarget {
    pub(crate) seat: SeatId,
    pub(crate) device: DeviceId,
    pub(crate) surface: SurfaceId,
    pub(crate) global: Point,
    pub(crate) local: Point,
}

// Pointer positions are finite; the route report that carries this is `Eq`.
impl Eq for PresentedCursorTarget {}

#[derive(Debug, Default)]
pub(crate) struct ApplicationCursor {
    /// Raised each time the surface under the pointer changes, back to an
    /// earlier one included, so an answer for an earlier visit is told from
    /// a current one.
    generation: u64,
    target: Option<PresentedCursorTarget>,
    /// The generation and point the authority last accepted from us.
    told: Option<(u64, Point)>,
    selected: Option<CursorAsset>,
    /// One asset per standard name, until the configured theme changes.
    named: BTreeMap<&'static str, Option<CursorAsset>>,
    /// An application asset the hardware declined; not offered again.
    refused: Option<CursorAsset>,
}

impl ApplicationCursor {
    /// What the pointer is over now. A different surface, or none, drops the
    /// cursor that was showing: the configured one shows until the new
    /// surface's authority answers.
    pub(crate) fn observe(&mut self, target: Option<PresentedCursorTarget>) {
        let same = match (&self.target, &target) {
            (Some(held), Some(new)) => held.seat == new.seat && held.surface == new.surface,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.generation = self.generation.wrapping_add(1);
            self.selected = None;
            self.told = None;
        }
        self.target = target;
    }

    pub(crate) fn clear(&mut self) {
        self.observe(None);
    }

    /// The context the authority should be told, if it has not been.
    ///
    /// A new generation is always told. Within one, the authority follows
    /// delivered motion itself; only once the pointer rests is its point
    /// repaired, because the last motion may have been coalesced away.
    pub(crate) fn untold(&self, pointer_moved: bool) -> Option<(u64, PresentedCursorTarget)> {
        let target = self.target?;
        let told = match self.told {
            Some((generation, point)) if generation == self.generation => {
                pointer_moved || point == target.local
            }
            _ => false,
        };
        (!told).then_some((self.generation, target))
    }

    /// The authority's ingress took the context. A refused one is not told.
    pub(crate) fn told(&mut self, generation: u64, local: Point) {
        if generation == self.generation {
            self.told = Some((generation, local));
        }
    }

    /// Takes an authority's answer. Only an answer for the context held now
    /// is used: a delayed one for an earlier visit, another seat or a
    /// surface the pointer has left changes nothing.
    pub(crate) fn answer(
        &mut self,
        cursor: &AuthorityPointerCursor,
        named: impl FnOnce(&'static str) -> Option<CursorAsset>,
    ) -> bool {
        let current = self.target.map(|target| AuthorityPointerCursorContext {
            seat: target.seat,
            surface: target.surface,
            generation: self.generation,
        });
        if current != Some(cursor.context) {
            return false;
        }
        self.selected = match &cursor.appearance {
            AuthorityCursorAppearance::Image(image) => CursorAsset::new(
                u32::from(image.width),
                u32::from(image.height),
                u32::from(image.hotspot_x),
                u32::from(image.hotspot_y),
                cursor.identity,
                image.premultiplied_bgra.clone(),
            )
            .ok(),
            AuthorityCursorAppearance::Named(name) => self
                .named
                .entry(name)
                .or_insert_with(|| named(name))
                .clone(),
            AuthorityCursorAppearance::Unresolved => None,
        };
        true
    }

    /// The configured theme changed: its named assets are resolved afresh.
    pub(crate) fn forget_named(&mut self) {
        self.named.clear();
    }

    /// The hardware declined the asset now selected.
    pub(crate) fn refuse(&mut self) {
        self.refused = self.selected.clone();
    }

    /// The application's cursor, or the configured one.
    pub(crate) fn desired<'a>(&'a self, base: &'a CursorAsset) -> &'a CursorAsset {
        self.selected
            .as_ref()
            .filter(|asset| self.refused.as_ref() != Some(asset))
            .unwrap_or(base)
    }
}

/// What the owner loop keeps for the cursor between passes.
#[derive(Debug, Default)]
pub(crate) struct CursorService {
    pub(crate) application: ApplicationCursor,
    /// Whether the router saw pointer motion this pass.
    pub(crate) moved: bool,
    /// The device of the last real pointer motion.
    pub(crate) device: Option<DeviceId>,
    /// What the last still-pointer lookup was made against.
    pub(crate) looked: Option<(
        u64,
        bool,
        Option<sophia_protocol::ApplicationRouteLeaseIdentity>,
        bool,
    )>,
    /// The asset in the scene and on the hardware. `None` forces a reinstall.
    pub(crate) installed: Option<CursorAsset>,
    pub(crate) shake_enlarged: bool,
}

impl CursorService {
    /// The router's own account of where this pass's last motion went.
    pub(crate) fn routed(&mut self, last: Option<(DeviceId, Option<PresentedCursorTarget>)>) {
        if let Some((device, target)) = last {
            self.device = Some(device);
            self.application.observe(target);
            self.moved = true;
        }
    }

    /// An authority's answer, used only for a surface still presented to an
    /// admitted client and only in the context held now.
    pub(crate) fn answer(
        &mut self,
        cursor: Option<&AuthorityPointerCursor>,
        client_routes: &AuthorityClientSurfaceRoutes,
        configured: &sophia_renderer_live::CursorResolution,
    ) {
        if let Some(cursor) = cursor
            && client_routes
                .admission_for_surface(cursor.context.surface)
                .is_some()
        {
            self.application.answer(cursor, |name| {
                sophia_renderer_live::resolve_application_cursor(
                    &configured.requested_theme,
                    configured.requested_size,
                    name,
                    0,
                )
            });
        }
    }
}

/// What the Session presents under a pointer that is not moving.
pub(crate) struct PresentedPointerFacts<'a> {
    pub(crate) seat: SeatId,
    pub(crate) device: DeviceId,
    pub(crate) position: Point,
    pub(crate) layers: &'a [LayerSnapshot],
    pub(crate) chrome_targets: &'a [sophia_engine::IndicatorChromeHitTarget],
    pub(crate) chrome_occlusion: Option<sophia_protocol::Rect>,
    pub(crate) descriptor_targets: &'a [sophia_engine::PresentedChromeTarget],
    pub(crate) descriptor_occlusion: Option<sophia_protocol::Rect>,
    pub(crate) content: &'a [sophia_engine::PresentedContentBinding],
    pub(crate) client_routes: &'a AuthorityClientSurfaceRoutes,
    pub(crate) leases: &'a ApplicationRouteLeaseState,
}

/// The application surface presented under a still pointer, read only.
///
/// The hit test and the eligibility facts are the router's own. Nothing is
/// routed: no event is made, no focus moves and no lease is bound, pinned or
/// cancelled. Anything covered or not plainly an admitted application's gives
/// `None`, and the configured cursor shows. Under an application's grab the
/// target is the one the router would choose, and only for a lease that is
/// ready and still its owner's; a waiting, releasing or stale lease gives
/// `None`.
pub(crate) fn presented_cursor_target(
    facts: &PresentedPointerFacts<'_>,
) -> Option<PresentedCursorTarget> {
    let event = sophia_protocol::InputEventPacket {
        serial: 0,
        seat: facts.seat,
        device: facts.device,
        time_msec: 0,
        kind: sophia_protocol::InputEventKind::PointerMotion,
        global_position: Some(facts.position),
        target_surface: None,
        local_position: None,
    };
    if sophia_engine::content_binding_at_point(facts.content, event.global_position).is_some() {
        return None;
    }
    let scope = presented_application_scope(
        &event,
        facts.layers,
        facts.chrome_targets,
        facts.chrome_occlusion,
        facts.descriptor_targets,
        facts.descriptor_occlusion,
        &[],
        facts.client_routes,
    )?;
    let hit = sophia_engine::hit_test_scene_surface_for_input(&event, facts.layers);
    let route = match facts.leases.lease(facts.seat) {
        None => hit,
        Some(lease) => {
            let owner = facts
                .client_routes
                .admission_for_surface(lease.target_surface)?;
            let current = facts.leases.routing_readiness(facts.seat)
                == Some(sophia_engine::ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation)
                && lease.scope.covers(scope)
                && owner.client_id == lease.admission
                && owner.auth_provenance.session_generation == lease.authority_session_epoch
                && lease.identity.control_epoch == facts.leases.control_epoch();
            if !current {
                return None;
            }
            let grabbed = grab_routed_surface(
                hit.target_surface,
                lease.target_surface,
                lease.admission,
                |surface| {
                    facts
                        .client_routes
                        .admission_for_surface(surface)
                        .map(|admission| admission.client_id)
                },
            );
            sophia_engine::route_scene_surface_for_input(&event, facts.layers, grabbed)
        }
    };
    Some(PresentedCursorTarget {
        seat: facts.seat,
        device: facts.device,
        surface: route.target_surface?,
        global: facts.position,
        local: route.local_position?,
    })
}

/// The same lookup from what the owner loop holds: the projection of the
/// output the pointer is on, as the router takes it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn still_pointer_cursor_target(
    seat: SeatId,
    device: DeviceId,
    position: Point,
    output_index: Option<usize>,
    projections: &[sophia_backend_live::LivePresentedInputProjection],
    outputs: &[sophia_engine::HeadlessOutput],
    fallback: (&[LayerSnapshot], Option<sophia_protocol::OutputId>, u64),
    client_routes: &AuthorityClientSurfaceRoutes,
    leases: &ApplicationRouteLeaseState,
) -> Option<PresentedCursorTarget> {
    let (
        layers,
        chrome_targets,
        chrome_occlusion,
        descriptor_targets,
        descriptor_occlusion,
        content,
        output,
        epoch,
    ) = input_projection_for_pointer(
        Some(projections),
        Some(outputs),
        output_index,
        fallback.0,
        fallback.1,
        fallback.2,
    );
    if epoch == 0 {
        return None;
    }
    let descriptor_occlusion = descriptor_occlusion.or_else(|| {
        projections
            .iter()
            .filter(|projection| Some(projection.output) == output)
            .flat_map(|projection| projection.tab_occlusions.iter())
            .find(|rect| point_is_inside_rect(position, **rect))
            .copied()
    });
    presented_cursor_target(&PresentedPointerFacts {
        seat,
        device,
        position,
        layers,
        chrome_targets,
        chrome_occlusion,
        descriptor_targets,
        descriptor_occlusion,
        content,
        client_routes,
        leases,
    })
}

/// Installs a cursor asset in the scene and on the hardware. Every writer
/// goes through here: startup, reload, shake, a rebuilt native owner and an
/// application's cursor.
///
/// A refusal is not a session failure. The configured asset is put back in
/// both places, so the two never disagree, and the error is returned for the
/// caller to report once.
pub(crate) fn install_cursor(
    scene: &mut LiveProductionCpuScene,
    asset: &CursorAsset,
    base: &CursorAsset,
    native: Option<&mut dyn FnMut(CursorAsset) -> Result<(), Box<dyn std::error::Error>>>,
) -> Result<(), Box<dyn std::error::Error>> {
    scene.set_cursor_asset(asset.clone());
    let Some(native) = native else {
        return Ok(());
    };
    native(asset.clone()).inspect_err(|_| {
        let _ = native(base.clone());
        scene.set_cursor_asset(base.clone());
    })
}
