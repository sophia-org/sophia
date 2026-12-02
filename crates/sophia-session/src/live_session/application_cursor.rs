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
    /// The generation the authority last accepted a context for.
    told: Option<u64>,
    /// Whether the pointer has moved in this visit since the authority was
    /// last told a resting point. Delivered motion may have been coalesced,
    /// deferred or dropped, so a context query does not settle it.
    unsettled: bool,
    selected: Option<CursorAsset>,
    /// The standard name the selected asset was drawn for, if it was one.
    selected_name: Option<&'static str>,
    /// One asset per standard name, until the configured theme changes.
    named: BTreeMap<&'static str, Option<CursorAsset>>,
    /// An application asset the hardware declined; not offered again.
    refused: Option<CursorAsset>,
}

impl ApplicationCursor {
    /// What the pointer is over now, and whether it moved to get there. A
    /// different surface, or none, ends the visit: the cursor that was
    /// showing is dropped and an answer for it is no longer accepted.
    pub(crate) fn observe(&mut self, target: Option<PresentedCursorTarget>, moved: bool) {
        let same = match (&self.target, &target) {
            (Some(held), Some(new)) => held.seat == new.seat && held.surface == new.surface,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.generation = self.generation.wrapping_add(1);
            self.selected = None;
            self.selected_name = None;
            self.told = None;
            self.unsettled = false;
        }
        self.unsettled |= same
            && target.is_some()
            && (moved || self.target.map(|held| held.local) != target.map(|new| new.local));
        self.target = target;
    }

    pub(crate) fn clear(&mut self) {
        self.observe(None, false);
    }

    pub(crate) fn surface(&self) -> Option<SurfaceId> {
        self.target.map(|target| target.surface)
    }

    /// The context the authority should be told now, if any.
    ///
    /// A new visit is always told. Within one, the authority follows
    /// delivered motion itself; once the pointer is `at_rest`, with no
    /// motion this pass and none still held back, the final point is told
    /// once more in the same generation.
    pub(crate) fn untold(&self, at_rest: bool) -> Option<(u64, PresentedCursorTarget)> {
        let target = self.target?;
        (self.told != Some(self.generation) || (at_rest && self.unsettled))
            .then_some((self.generation, target))
    }

    /// The authority's ingress took the context. A refused one is not told.
    pub(crate) fn told(&mut self, generation: u64, at_rest: bool) {
        if generation == self.generation {
            self.told = Some(generation);
            if at_rest {
                self.unsettled = false;
            }
        }
    }

    /// Takes an authority's answer. Only an answer for the visit held now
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
        self.selected_name = None;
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
            AuthorityCursorAppearance::Named(name) => {
                self.selected_name = Some(name);
                self.named
                    .entry(name)
                    .or_insert_with(|| named(name))
                    .clone()
            }
            AuthorityCursorAppearance::Unresolved => None,
        };
        true
    }

    /// The configured theme or size changed. A named role that is showing
    /// is drawn again at once; an application's own image is not the
    /// theme's and stays.
    pub(crate) fn retheme(&mut self, named: impl FnOnce(&'static str) -> Option<CursorAsset>) {
        self.named.clear();
        if let Some(name) = self.selected_name {
            self.selected = named(name);
            self.named.insert(name, self.selected.clone());
        }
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

/// What a still pointer's target depends on: the output the pointer is on,
/// that output's projection revision, and the lease on the seat with
/// whether it is ready. A change on another head is not one of them.
pub(crate) type CursorScene = (
    Option<sophia_protocol::OutputId>,
    u64,
    Option<sophia_protocol::ApplicationRouteLeaseIdentity>,
    bool,
);

/// What one owner pass knows after its whole input drain.
pub(crate) struct CursorPass {
    /// Lock, a lost seat, or a routing mode that gives applications nothing.
    pub(crate) protected: bool,
    /// Something takes the pointer before any application: chrome, shell
    /// content, a WM presentation or gesture, a launcher, a focus handoff.
    pub(crate) taken: bool,
    pub(crate) scene: CursorScene,
    /// Routed motion is still held back for a frame.
    pub(crate) motion_held: bool,
}

/// What the owner loop keeps for the cursor between passes.
#[derive(Debug, Default)]
pub(crate) struct CursorService {
    pub(crate) application: ApplicationCursor,
    /// Whether the router saw pointer motion this pass.
    moved: bool,
    /// The device of the last real pointer motion.
    pub(crate) device: Option<DeviceId>,
    /// What the last still-pointer lookup was made against.
    looked: Option<(CursorScene, bool)>,
    /// The asset in the scene and on the hardware. `None` forces a reinstall.
    installed: Option<CursorAsset>,
    pub(crate) shake_enlarged: bool,
    /// The hardware declined the enlarged raster: a property of the card,
    /// said once and not asked again until the hardware changes.
    pub(crate) shake_refused: bool,
    /// A refusal the configured asset could not be restored after. What the
    /// hardware shows is not known until it is reconfigured.
    pub(crate) hardware_unknown: bool,
}

impl CursorService {
    /// The router's own account of where this pass's last motion went.
    pub(crate) fn routed(&mut self, last: Option<(DeviceId, Option<PresentedCursorTarget>)>) {
        if let Some((device, target)) = last {
            self.device = Some(device);
            self.application.observe(target, true);
            self.moved = true;
        }
    }

    /// Ends the visit and forgets what the last lookup was made against, so
    /// the next unprotected pass looks again even if the scene, the lease
    /// and the pointer are exactly as they were. For lock, seat loss and a
    /// terminal switch.
    pub(crate) fn invalidate(&mut self) {
        self.application.clear();
        self.looked = None;
    }

    /// A surface can no longer answer input: hidden, removed, or its client
    /// gone. A visit to it ends here, at the boundary, so a reply still on
    /// its way is refused even if the surface is mapped again before the
    /// next pass. A visit to any other surface is untouched.
    pub(crate) fn surface_ineligible(&mut self, surface: SurfaceId) {
        if self.application.surface() == Some(surface) {
            self.invalidate();
        }
    }

    /// Decides what the pointer is over, after the pass's whole drain.
    ///
    /// Precedence is applied here and not per event, so motion followed in
    /// the same drain by a capture or a press that starts one leaves no
    /// application's cursor behind. `presented` says whether a surface is
    /// input-eligible, an admitted client's and on the pointer's output; a
    /// visit to one that is not ends, and the lookup may not select one.
    /// `still` is the read-only lookup, made only when the pointer did not
    /// move and what it depends on changed. Returns whether the pointer is
    /// at rest.
    pub(crate) fn pass(
        &mut self,
        facts: CursorPass,
        presented: impl Fn(SurfaceId) -> bool,
        still: impl FnOnce() -> Option<PresentedCursorTarget>,
    ) -> bool {
        let moved = std::mem::take(&mut self.moved);
        if facts.protected {
            self.invalidate();
        } else if facts.taken {
            self.application.clear();
            self.looked = Some((facts.scene, true));
        } else {
            if self
                .application
                .surface()
                .is_some_and(|surface| !presented(surface))
            {
                self.invalidate();
            }
            if !moved && self.looked != Some((facts.scene, false)) {
                let target = still().filter(|target| presented(target.surface));
                self.application.observe(target, false);
            }
            self.looked = Some((facts.scene, false));
        }
        !moved && !facts.motion_held
    }

    /// An authority's answer, used only for a surface still presented to an
    /// admitted client and only in the visit held now.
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
            self.application
                .answer(cursor, |name| themed(configured, name));
        }
    }

    /// The configured cursor was reloaded: named roles are drawn again and
    /// everything is installed afresh, a declined asset included.
    pub(crate) fn reloaded(&mut self, configured: &sophia_renderer_live::CursorResolution) {
        self.application.retheme(|name| themed(configured, name));
        self.reconfigured();
    }

    /// The hardware changed: a new native owner, or a reload. What an old
    /// owner declined, or left unknown, says nothing about this one.
    pub(crate) fn reconfigured(&mut self) {
        self.installed = None;
        self.application.refused = None;
        self.shake_refused = false;
        self.hardware_unknown = false;
    }

    /// The asset that should show now, or `None` when it already does.
    /// `admits` is the hardware's own size test, asked before anything is
    /// uploaded: an asset it would refuse is declined here, untried.
    pub(crate) fn wanted(
        &mut self,
        base: &CursorAsset,
        shake: Option<&CursorAsset>,
        admits: impl Fn(&CursorAsset) -> bool,
    ) -> Option<CursorAsset> {
        let wanted = match shake {
            Some(shake) if self.shake_enlarged && !self.shake_refused => {
                self.shake_refused = !admits(shake);
                if self.shake_refused { base } else { shake }
            }
            _ => {
                let application = self.application.desired(base).clone();
                if application != *base && !admits(&application) {
                    self.application.refuse();
                }
                self.application.desired(base)
            }
        };
        (self.installed.as_ref() != Some(wanted)).then(|| wanted.clone())
    }

    /// Records what an install did. Returns what to report, once.
    pub(crate) fn installed(
        &mut self,
        wanted: CursorAsset,
        base: &CursorAsset,
        outcome: CursorInstall,
    ) -> Option<String> {
        let (report, unknown) = match outcome {
            CursorInstall::Installed => {
                self.installed = Some(wanted);
                self.hardware_unknown = false;
                return None;
            }
            CursorInstall::FellBack(refused) => {
                (format!("status=declined detail={refused}"), false)
            }
            CursorInstall::Unknown { refused, restore } => (
                format!(
                    "status=hardware_unknown detail={refused} restore={}",
                    restore.map_or_else(|| "not_attempted".to_owned(), |error| error.to_string())
                ),
                true,
            ),
        };
        // Not asked again until the hardware is reconfigured.
        if self.shake_enlarged && !self.shake_refused {
            self.shake_refused = true;
        } else {
            self.application.refuse();
        }
        self.hardware_unknown = unknown;
        self.installed = Some(base.clone());
        Some(report)
    }
}

fn themed(configured: &sophia_renderer_live::CursorResolution, name: &str) -> Option<CursorAsset> {
    sophia_renderer_live::resolve_application_cursor(
        &configured.requested_theme,
        configured.requested_size,
        name,
        0,
    )
}

/// What the Session presents under a pointer that is not moving.
pub(crate) struct PresentedPointerFacts<'a> {
    pub(crate) seat: SeatId,
    pub(crate) device: DeviceId,
    pub(crate) position: Point,
    pub(crate) output: Option<sophia_protocol::OutputId>,
    pub(crate) revision: u64,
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
/// target is the one the router would choose, and only for a lease the
/// router would authorize here: ready, bound to this output, from its
/// initiating device, with its anchor presented and still its owner's.
/// Tab chrome is composed below applications, so an application hit above
/// a tab stands, as it does for the router.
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
            // The router's own authorization, with nothing recorded: the
            // bound output, the initiating device, the presented anchor,
            // its owner and the scope.
            let evidence = presented_lease_evidence(
                lease,
                facts.device,
                facts.client_routes,
                scope,
                facts.output?,
                facts.revision,
                facts.layers,
            )
            .ok()?;
            facts
                .leases
                .would_authorize(lease.identity, &evidence)
                .ok()?;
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
    presented_cursor_target(&PresentedPointerFacts {
        seat,
        device,
        position,
        output,
        revision: epoch,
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

/// What installing an asset did.
#[derive(Debug)]
pub(crate) enum CursorInstall {
    Installed,
    /// The hardware declined it and the configured asset was put back, in
    /// the scene and on every head.
    FellBack(Box<dyn std::error::Error>),
    /// The hardware declined it and the configured asset could not be put
    /// back, or it was the configured asset that was declined. Some heads
    /// may already show the declined one.
    Unknown {
        refused: Box<dyn std::error::Error>,
        restore: Option<Box<dyn std::error::Error>>,
    },
}

type NativeCursorResult = Result<(), Box<dyn std::error::Error>>;

/// Installs a cursor asset in the scene and on the hardware. Every writer
/// goes through here: startup, reload, shake, a rebuilt native owner and an
/// application's cursor.
///
/// A refusal is not a session failure. The scene goes back to the
/// configured asset, and the outcome says whether the hardware did too.
pub(crate) fn install_cursor(
    scene: &mut LiveProductionCpuScene,
    asset: &CursorAsset,
    base: &CursorAsset,
    native: Option<&mut dyn FnMut(CursorAsset) -> NativeCursorResult>,
) -> CursorInstall {
    scene.set_cursor_asset(asset.clone());
    let Some(native) = native else {
        return CursorInstall::Installed;
    };
    let Err(refused) = native(asset.clone()) else {
        return CursorInstall::Installed;
    };
    scene.set_cursor_asset(base.clone());
    if asset == base {
        return CursorInstall::Unknown {
            refused,
            restore: None,
        };
    }
    match native(base.clone()) {
        Ok(()) => CursorInstall::FellBack(refused),
        Err(restore) => CursorInstall::Unknown {
            refused,
            restore: Some(restore),
        },
    }
}
