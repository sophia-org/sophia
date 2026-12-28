//! Borrow Session's current projection only at the delivery decision.
//! This trial accepts one completed, untransformed disposable output.
use sophia_9p::Errno;
use sophia_9p_authority::driver::{DriverService, Outcome, Window, WindowOutput};
use sophia_9p_authority::driver::{Presented, Target};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_engine::{InputFocusState, PresentedKeyboardScope};
use sophia_protocol::{
    AuthorityClientSurfaceRoutes, CommittedSurfaceState, InputEventKind, InputEventPacket,
    LayerSnapshot, NamespaceProfile, OutputId, Point, Rect, RoutedInputRequest, SeatId, SurfaceId, Transform,
};
use sophia_protocol::geometry::region_algebra::intersect;
use sophia_x_authority::{XWindowIngress, XWindowInput, XWindowRefusal, XWindowTicket};

/// The owner withholds the scene during lock, trusted review, an output
/// transition or loss of the protected activity indicator.
pub struct DriverScene<'a> {
    pub routes: &'a AuthorityClientSurfaceRoutes,
    pub focused: &'a InputFocusState,
    pub committed: &'a [CommittedSurfaceState],
    pub head: &'a LivePresentedInputProjection,
    pub keyboard_grab: Option<SurfaceId>,
    pub pointer_grab: Option<SurfaceId>,
    /// Also the windows of an X group that applications share. Only for a host
    /// program with the whole desktop: a signed grant names one confined window.
    pub shared_groups: bool,
}

impl DriverScene<'_> {
    pub(crate) fn single_head(
        heads: &[LivePresentedInputProjection],
    ) -> Option<&LivePresentedInputProjection> {
        let [head] = heads else { return None };
        Some(head)
    }

    /// The one screen of an ordinary desktop that shows all of `surface`. None if
    /// any part of it is on another one or on none, or if a panel or launcher on
    /// any screen holds the keyboard. A projection can list windows that its
    /// screen does not show, so their place decides.
    pub fn showing<'a>(
        heads: &'a [LivePresentedInputProjection],
        viewports: &[(OutputId, Rect)],
        surface: SurfaceId,
    ) -> Option<&'a LivePresentedInputProjection> {
        let mut shown = None;
        for head in heads {
            if head.presented_keyboard != PresentedKeyboardScope::None {
                return None;
            }
            let (_, screen) = viewports.iter().find(|(id, _)| *id == head.output)?;
            let Some(layer) = head.layers.iter().find(|l| l.surface == surface) else {
                continue;
            };
            let seen = intersect(&[layer.geometry], &[*screen]).ok()?;
            if seen.is_empty() {
                continue;
            }
            if shown.is_some() || seen != [layer.geometry] {
                return None;
            }
            shown = Some(head);
        }
        shown
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn only_window(&self, seat: SeatId) -> Option<Target> {
        let [window] = self.committed else { return None };
        self.keyboard(seat).filter(|target| target.surface == window.surface)
    }

    /// Only a fully exposed, focused window can share semantic state.
    pub(crate) fn semantic_target(&self, seat: SeatId) -> Option<Target> {
        let h = self.head;
        if h.policy_visible
            || !h.content.is_empty()
            || h.chrome_occlusion.is_some()
            || h.descriptor_occlusion.is_some()
            || !h.tab_occlusions.is_empty()
            || self.keyboard_grab.is_some()
            || self.pointer_grab.is_some()
        {
            return None;
        }
        let target = self.keyboard(seat)?;
        let layer = self.layer(target)?;
        if layer.geometry.is_empty() || layer.opacity != 1.0 {
            return None;
        }
        // The fixture has no transformed or overlapping windows.
        for other in &h.layers {
            if other.surface != target.surface
                && (other.transform != Transform::IDENTITY
                    || other.translation.is_some()
                    || intersect(&[layer.geometry], &[other.geometry]) != Ok(Vec::new()))
            {
                return None;
            }
        }
        Some(target)
    }

    /// Where a target that takes input now is on its screen.
    pub(crate) fn place(&self, target: Target) -> Option<Rect> {
        self.layer(target).map(|layer| layer.geometry)
    }

    fn layer(&self, target: Target) -> Option<&LayerSnapshot> {
        let head = self.head;
        if !head.frame_completed
            || head.epoch == 0
            || !head.output.is_valid()
            || head.presented_keyboard != PresentedKeyboardScope::None
            || !(self.shared_groups
                || target.application.namespace.profile == NamespaceProfile::Confined)
            || self.routes.admission_for_surface(target.surface) != Some(target.application)
            || !self.committed.iter().any(|c| c.surface == target.surface)
            || !sophia_engine::scene_contains_input_surface(&head.layers, target.surface)
        {
            return None;
        }
        let mut matches = head.layers.iter().filter(|l| l.surface == target.surface);
        let layer = matches.next()?;
        (matches.next().is_none()
            && layer.namespace == Some(target.application.namespace.id)
            && layer.output.is_none_or(|id| id == head.output)
            && layer.transform == Transform::IDENTITY
            && layer.translation.is_none()
            && layer.opacity > 0.0)
            .then_some(layer)
    }
}

impl Presented for DriverScene<'_> {
    fn keyboard(&self, seat: SeatId) -> Option<Target> {
        let surface = self.focused.focused_surface(seat)?;
        if self.keyboard_grab.is_some_and(|s| s != surface) {
            return None;
        }
        let target = Target {
            surface,
            application: self.routes.admission_for_surface(surface)?,
        };
        self.layer(target)?;
        Some(target)
    }

    fn protected(&self, _: Target, kind: InputEventKind) -> bool {
        // Pause is a physical stop. Do not synthesize it for an application.
        matches!(kind, InputEventKind::Key { keycode: 119, .. })
            || self.head.presented_keyboard != PresentedKeyboardScope::None
    }

    fn pointer(
        &self,
        target: Target,
        request: &RoutedInputRequest,
        captured: bool,
    ) -> Option<Point> {
        let head = self.head;
        if self.pointer_grab.is_some_and(|s| s != target.surface) {
            return None;
        }
        // A program with the whole desktop has the focus as its limit, as for keys.
        // What it holds comes up in any case.
        let release = matches!(request.kind, InputEventKind::PointerButton { pressed: false, .. });
        if self.shared_groups
            && !release
            && self.focused.focused_surface(request.seat) != Some(target.surface)
        {
            return None;
        }
        let layer = self.layer(target)?;
        let local = request.local_position;
        let global = Point {
            x: f64::from(layer.geometry.x) + local.x,
            y: f64::from(layer.geometry.y) + local.y,
        };
        // As for a physical pointer, stale shell pixels cover their whole screen.
        if sophia_engine::content_binding_at_point(&head.content, Some(global)).is_some() {
            return None;
        }
        let event = InputEventPacket {
            serial: request.serial,
            seat: request.seat,
            device: request.device,
            time_msec: request.time_msec,
            kind: request.kind,
            global_position: Some(global),
            target_surface: None,
            local_position: None,
        };
        let route = if captured {
            sophia_engine::route_scene_surface_for_input(&event, &head.layers, target.surface)
        } else {
            super::presented_application_scope(
                &event,
                &head.layers,
                &head.chrome_targets,
                head.chrome_occlusion,
                &head.descriptor_targets,
                head.descriptor_occlusion,
                &head.tab_occlusions,
                self.routes,
            )?;
            sophia_engine::hit_test_scene_surface_for_input(&event, &head.layers)
        };
        (route.target_surface == Some(target.surface) && route.local_position == Some(local))
            .then_some(global)
    }
}

/// Bind the X destination before requesting a signature over the window name.
pub fn register_x_window(
    service: &mut DriverService,
    target: Target,
    ingress: XWindowIngress,
) -> Result<Window, Errno> {
    service.register_output(target, x_output(target, ingress)?)
}

pub(crate) fn x_output(
    target: Target,
    ingress: XWindowIngress,
) -> Result<Box<dyn WindowOutput>, Errno> {
    let input = ingress
        .bind(target.surface, target.application)
        .map_err(admission_error)?;
    Ok(Box::new(XOutput {
        input,
        ticket: None,
    }))
}

fn admission_error(error: XWindowRefusal) -> Errno {
    match error {
        XWindowRefusal::Busy => Errno::EAGAIN,
        XWindowRefusal::Gone => Errno::ESTALE,
        XWindowRefusal::Protected | XWindowRefusal::Closed => Errno::EACCES,
        _ => Errno::EIO,
    }
}

struct XOutput {
    input: XWindowInput,
    ticket: Option<XWindowTicket>,
}

impl WindowOutput for XOutput {
    fn submit(
        &mut self,
        route: sophia_protocol::AuthorityRoutedInput,
        deadline: std::time::Instant,
    ) -> Result<(), Errno> {
        if self.ticket.is_some() {
            return Err(Errno::EAGAIN);
        }
        self.ticket = Some(
            self.input
                .submit(route, deadline)
                .map_err(admission_error)?,
        );
        Ok(())
    }

    fn commit(&mut self, global: Point) -> Option<Outcome> {
        let Some(ticket) = self.ticket.as_mut() else {
            return Some(Outcome::Unavailable);
        };
        Some(match self.input.commit(ticket, global) {
            Ok(()) => Outcome::Applied,
            Err(XWindowRefusal::Busy) => return None,
            Err(XWindowRefusal::Closed) => Outcome::EpochChanged,
            Err(XWindowRefusal::Expired) => Outcome::Expired,
            Err(XWindowRefusal::Gone) => Outcome::TargetRetired,
            Err(XWindowRefusal::Unavailable) => Outcome::Unavailable,
            Err(XWindowRefusal::Protected) => Outcome::Protected,
            Err(XWindowRefusal::Unfocused) => Outcome::NotTargetable,
        })
    }

    fn finish(&mut self) {
        self.ticket = None;
    }

    fn release(&mut self, kind: InputEventKind, time_msec: u64) -> bool {
        !matches!(
            self.input.release(kind, time_msec),
            Err(XWindowRefusal::Busy)
        )
    }
}

/// A separate clock keeps injected keys out of the physical repeat target.
pub struct DriverRepeat {
    clock: sophia_engine::KeyRepeatState,
    held: Option<sophia_9p_authority::driver::HeldKey>,
}

impl DriverRepeat {
    pub fn new(config: sophia_engine::KeyRepeatConfig) -> Self {
        Self {
            clock: sophia_engine::KeyRepeatState::new(config),
            held: None,
        }
    }

    /// Visit after every transition and on timer expiry. Session supplies
    /// repeatability from its active keymap. The sender has no repeat flag.
    pub fn advance(
        &mut self,
        driver: &mut sophia_9p_authority::driver::DriverService,
        scene: &DriverScene<'_>,
        now_msec: u64,
        repeatable: impl FnOnce(u32) -> bool,
    ) {
        let current = driver.held_key();
        if self.held != current {
            if let Some(old) = self.held.take() {
                self.clock.cancel_seat(old.seat);
            }
            self.held = current;
            if let Some(key) = current {
                self.clock.arm(
                    sophia_engine::KeyRepeatTarget {
                        seat: key.seat,
                        device: key.device,
                        surface: key.surface,
                        keycode: key.keycode,
                        source_time_msec: key.time_msec,
                    },
                    now_msec,
                    repeatable(key.keycode),
                );
            }
        }
        if let Some(key) = current
            && self.clock.take_due(key.seat, now_msec).is_some()
            && !driver.repeat(key, scene)
        {
            self.clock.cancel_seat(key.seat);
            self.held = None;
        }
    }
}
