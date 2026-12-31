//! Resolve once against the presented stack, including layers that only occlude.
use super::*;
use ContentPointerCause as Cause;
use ContentPointerDisposition as Disposition;
use ContentPointerEvent as Event;
use ContentPressOutcome as Outcome;

const SECONDARY: u32 = 0x111;

/// All references come from this one presented picture, never a prepared image.
struct Hit<'a> {
    position: Option<Point>,
    bindings: &'a [PresentedContentBinding],
    binding: Option<&'a PresentedContentBinding>,
    target: Option<&'a PresentedContentTarget>,
    popout: Option<(&'a PresentedContentBinding, &'a PresentedContentPopout)>,
    outside: bool,
}

impl<'a> Hit<'a> {
    fn new(
        position: Option<Point>,
        bindings: &'a [PresentedContentBinding],
        elsewhere: Option<&'a PresentedContentBinding>,
    ) -> Self {
        let binding = content_binding_at_point(bindings, position);
        let popout = bindings
            .iter()
            .rev()
            .find(|b| b.authority_current && !b.popouts.is_empty())
            .or_else(|| elsewhere.filter(|b| b.authority_current))
            .and_then(|owner| Some((owner, owner.popouts.last()?)));
        let local = binding.and_then(|b| b.transform.local(position?));
        let outside = popout.is_some_and(|(owner, top)| {
            !binding.is_some_and(|b| std::ptr::eq(b, owner))
                || !local.is_some_and(|point| {
                    owner.allocations.iter().any(|(id, rect, _)| {
                        *id == top.allocation && logical_contains(*rect, point)
                    })
                })
        });
        let target = binding.zip(local).and_then(|(b, point)| {
            b.targets.iter().find(|t| {
                b.authority_current
                    && t.grant == b.grant
                    && t.output == b.output
                    && (outside || popout.is_none_or(|(_, top)| top.allocation == t.allocation))
                    && target_contains(t, point)
            })
        });
        Self {
            position,
            bindings,
            binding,
            target,
            popout,
            outside,
        }
    }

    fn current(&self, capture: &ContentCapture) -> Result<&'a PresentedContentTarget, Cause> {
        if let Some(reason) = capture.invalidated {
            return Err(reason);
        }
        let held = &capture.target;
        if self
            .popout
            .is_some_and(|(owner, _)| owner.grant != held.grant)
        {
            return Err(Cause::Transient);
        }
        // A drag may extend beyond its track. A different layer over the
        // track itself still prevents click-through.
        if self.binding.is_some_and(|b| {
            !b.authority_current
                || (b.grant != held.grant
                    && (!held.pointer.press
                        || self
                            .position
                            .and_then(|p| capture.transform.local(p))
                            .is_some_and(|p| target_contains(held, p))))
        }) {
            return Err(Cause::Replaced);
        }
        self.bindings
            .iter()
            .find(|b| {
                b.authority_current
                    && b.grant == held.grant
                    && b.output == held.output
                    && b.transform == capture.transform
            })
            .and_then(|b| b.targets.iter().find(|t| content_target_continues(t, held)))
            .ok_or(Cause::Replaced)
    }
}

/// Compatibility entry for consumers that only need primary activation.
pub fn resolve_content_pointer_stack(
    state: &mut ContentCaptureState,
    seat: SeatId,
    device: DeviceId,
    kind: InputEventKind,
    position: Option<Point>,
    bindings: &[PresentedContentBinding],
    popout_elsewhere: Option<&PresentedContentBinding>,
    application_owned: bool,
) -> Disposition {
    resolve_content_pointer_input(
        state,
        seat,
        device,
        kind,
        position,
        bindings,
        popout_elsewhere,
        application_owned,
    )
    .disposition
}

pub fn resolve_content_pointer_event(
    state: &mut ContentCaptureState,
    seat: SeatId,
    device: DeviceId,
    kind: InputEventKind,
    position: Option<Point>,
    binding: Option<&PresentedContentBinding>,
    application_owned: bool,
) -> Disposition {
    let mut hit = Hit::new(position, binding.map_or(&[], std::slice::from_ref), None);
    // One component alone cannot dismiss from beyond its viewport.
    if hit.binding.is_none() {
        hit.popout = None;
        hit.outside = false;
    }
    state
        .route(seat, device, kind, &hit, application_owned)
        .disposition
}

/// Session admits the tentative press (including the initial value) or calls
/// refuse_content_press on the same seat before routing another input.
pub fn resolve_content_pointer_input(
    state: &mut ContentCaptureState,
    seat: SeatId,
    device: DeviceId,
    kind: InputEventKind,
    position: Option<Point>,
    bindings: &[PresentedContentBinding],
    popout_elsewhere: Option<&PresentedContentBinding>,
    application_owned: bool,
) -> ContentPointerInput {
    let hit = Hit::new(position, bindings, popout_elsewhere);
    state.route(seat, device, kind, &hit, application_owned)
}

fn result(disposition: Disposition) -> ContentPointerInput {
    ContentPointerInput {
        disposition,
        event: None,
        discard_steps: false,
        hover: Default::default(),
    }
}

impl ContentCaptureState {
    /// Consume the matching release, without affecting the wheel accumulator.
    pub fn refuse_content_press(&mut self, seat: SeatId) {
        if let Some(capture) = self.captures.remove(&seat) {
            self.remember_suppressed(seat, capture.device, capture.button);
        }
    }

    /// End input before an external interruption such as a lock or seat loss.
    pub fn cancel_content_pointer(&mut self, seat: SeatId) -> ContentPointerInput {
        let mut input = self.cancel(seat, Cause::Interrupted, false);
        input.discard_steps = self.wheels.remove(&seat).is_some();
        input.hover.clear = self
            .hovered
            .remove(&seat)
            .map(|h| (h.target.grant, Cause::Interrupted));
        input
    }

    /// Settle only the departing device's obligations before remove_device
    /// forgets them. A wheel can own a count without a held button.
    pub fn departing_pointer_input(
        &mut self,
        seat: SeatId,
        device: DeviceId,
    ) -> Option<ContentPointerInput> {
        let held = self.captures.get(&seat).is_some_and(|c| c.device == device);
        let source = self.pointer_sources.get_mut(&seat);
        let owner = source.as_deref() == Some(&PointerSource::Device(device));
        if (owner || held)
            && let Some(source) = source
        {
            *source = PointerSource::Departed;
        }
        if held {
            return Some(self.cancel_content_pointer(seat));
        }
        let mut change = result(Disposition::Consumed);
        change.discard_steps = self
            .wheels
            .get(&seat)
            .is_some_and(|w| w.steps_from == Some(device));
        if owner {
            change.hover.clear = self
                .hovered
                .remove(&seat)
                .map(|h| (h.target.grant, Cause::Interrupted));
        }
        (change.discard_steps || change.hover.clear.is_some()).then_some(change)
    }

    /// A lock or question owns this release. Settle only a known button debt.
    /// An unmatched release cannot lift quarantine or report any feedback.
    pub fn observe_covered_release(&mut self, seat: SeatId, device: DeviceId, button: u32) {
        self.suppressed.remove(&(seat, device, button));
    }

    fn awaiting_dismissal(&self, seat: SeatId, hit: &Hit<'_>) -> bool {
        self.dismissals.get(&seat).is_some_and(|d| {
            self.suppressed.contains(&(seat, d.device, d.button))
                || self.quarantines_motion(d.device)
                || hit.popout.is_some_and(|(owner, top)| {
                    owner.grant == d.grant && top.allocation == d.allocation
                })
        })
    }

    fn cancel(&mut self, seat: SeatId, cause: Cause, released: bool) -> ContentPointerInput {
        let Some(capture) = self.captures.remove(&seat) else {
            return result(Disposition::Consumed);
        };
        // Global quarantine already counted every button down at overflow.
        if !released && self.global_quarantine.is_none() {
            self.remember_suppressed(seat, capture.device, capture.button);
        }
        capture.finish(Outcome::Cancelled(cause), Disposition::Cancelled)
    }

    /// Revalidate a held press at presentation, even when the pointer is still.
    pub fn refresh_content_pointer(
        &mut self,
        seat: SeatId,
        position: Option<Point>,
        bindings: &[PresentedContentBinding],
        popout_elsewhere: Option<&PresentedContentBinding>,
    ) -> ContentPointerInput {
        let position = position.filter(|_| !self.position_quarantined(seat));
        let hit = Hit::new(position, bindings, popout_elsewhere);
        let mut input = if let Some(capture) = self.captures.get(&seat)
            && let Err(cause) = hit.current(capture)
        {
            self.cancel(seat, cause, false)
        } else {
            result(Disposition::Consumed)
        };
        self.observe(seat, &hit, None, &mut input);
        input
    }

    fn route(
        &mut self,
        seat: SeatId,
        device: DeviceId,
        kind: InputEventKind,
        hit: &Hit<'_>,
        application_owned: bool,
    ) -> ContentPointerInput {
        let blocked = self.quarantines_motion(device);
        if kind == InputEventKind::PointerMotion && !blocked {
            self.observe_pointer_motion(seat, device);
        }
        let mut input = if let Some(disposition) = self.route_existing_sequence(seat, device, kind)
        {
            // A dismissing release can be the last barrier to hover.
            if !blocked && !self.dismissals.contains_key(&seat) {
                return result(disposition);
            }
            result(disposition)
        } else if self.captures.contains_key(&seat) {
            self.held(seat, device, kind, hit)
        } else if application_owned {
            let mut input = self.cancel_content_pointer(seat);
            input.disposition = Disposition::Pass;
            return input;
        } else {
            self.start(seat, device, kind, hit)
        };
        // This packet can start quarantine or be the release that ends it.
        // Neither is a new position, a wheel step or a drag sample.
        if blocked || self.quarantines_motion(device) {
            self.quarantine_position(seat);
            if let Some(capture) = self.captures.get_mut(&seat)
                && (capture.device == device || self.global_quarantine.is_some())
            {
                let released = capture.device == device
                    && matches!(kind, InputEventKind::PointerButton { button, pressed: false } if button == capture.button);
                if capture.reports_press() || released {
                    input = self.cancel(seat, Cause::Interrupted, released);
                } else {
                    // A legacy click still consumes its matching release.
                    capture.invalidated = Some(Cause::Interrupted);
                }
            }
        }
        self.observe(seat, hit, Some((device, kind)), &mut input);
        input
    }

    fn position_quarantined(&self, seat: SeatId) -> bool {
        self.global_quarantine.is_some()
            || match self.pointer_sources.get(&seat) {
                Some(source) => *source == PointerSource::Quarantined,
                None => self.pointer_sources.len() >= MAX_CONTENT_CAPTURE_SEATS,
            }
    }

    fn start(
        &mut self,
        seat: SeatId,
        device: DeviceId,
        kind: InputEventKind,
        hit: &Hit<'_>,
    ) -> ContentPointerInput {
        let down = match kind {
            InputEventKind::PointerButton {
                button,
                pressed: true,
            } => Some(button),
            _ => None,
        };
        // Only a new press can take the position from a different mouse
        // without motion. A wheel can supply the first input on a seat.
        if down.is_some()
            || matches!(kind, InputEventKind::PointerAxis { .. })
                && matches!(
                    self.pointer_sources.get(&seat),
                    None | Some(PointerSource::Departed)
                )
        {
            self.observe_pointer_motion(seat, device);
        }
        // A popout still lets applications receive motion and scrolling
        // over uncovered pixels while withdrawal is pending.
        if matches!(
            kind,
            InputEventKind::PointerMotion | InputEventKind::PointerAxis { .. }
        ) && !hit.binding.is_some_and(|b| {
            !b.authority_current || hit.position.is_some_and(|point| covers(b, point))
        }) {
            return result(Disposition::Pass);
        }
        if self.awaiting_dismissal(seat, hit) || hit.binding.is_some_and(|b| !b.authority_current) {
            if let Some(button) = down {
                self.remember_suppressed(seat, device, button);
            }
            return result(Disposition::Consumed);
        }
        if let Some(button) = down
            && hit.outside
            && hit.position.is_some()
            && let Some((owner, popout)) = hit.popout
        {
            // Retain the release debt even if Session cannot notify the peer.
            self.remember_suppressed(seat, device, button);
            if owner.presentation_epoch == 0 || owner.candidate_generation == 0 {
                return result(Disposition::Consumed);
            }
            if self.dismissals.len() < MAX_CONTENT_CAPTURE_SEATS {
                self.dismissals.entry(seat).or_insert(Dismissal {
                    device,
                    button,
                    grant: owner.grant,
                    allocation: popout.allocation,
                });
            }
            return result(Disposition::OutsideDismiss(PresentedContentDismissal {
                grant: owner.grant,
                output: owner.output,
                candidate_generation: owner.candidate_generation,
                presentation_epoch: owner.presentation_epoch,
                interaction_generation: owner.interaction_generation,
                allocation: popout.allocation,
            }));
        }
        let Some(binding) = hit.binding else {
            return result(Disposition::Pass);
        };
        let Some(button) = down else {
            return result(Disposition::Consumed);
        };
        let Some(target) = hit.target.filter(|t| {
            t.continuity.is_some()
                && (button == crate::CHROME_PRIMARY_BUTTON
                    || (button == SECONDARY && t.pointer.press && !t.pointer.is_drag()))
                && self.captures.len() < MAX_CONTENT_CAPTURE_SEATS
        }) else {
            self.remember_suppressed(seat, device, button);
            return result(Disposition::Consumed);
        };
        let mut capture = ContentCapture {
            device,
            button,
            target: target.clone(),
            transform: binding.transform.clone(),
            invalidated: None,
            drag: None,
        };
        capture.update_drag(hit.position);
        let mut input = result(Disposition::Captured);
        if capture.reports_press() {
            input.event = Some(Event::Press {
                target: target.clone(),
                drag: capture.drag,
            });
        }
        self.captures.insert(seat, capture);
        input
    }

    fn held(
        &mut self,
        seat: SeatId,
        device: DeviceId,
        kind: InputEventKind,
        hit: &Hit<'_>,
    ) -> ContentPointerInput {
        let capture = self.captures.get_mut(&seat).expect("held press");
        let release = device == capture.device
            && matches!(kind, InputEventKind::PointerButton { button, pressed: false } if button == capture.button);
        let current = hit.current(capture);
        if let InputEventKind::PointerButton {
            button,
            pressed: true,
        } = kind
            && (device != capture.device || button != capture.button)
        {
            self.remember_suppressed(seat, device, button);
        }
        let current = match current {
            Ok(target) => target,
            Err(cause) => return self.cancel(seat, cause, release),
        };
        if release {
            let mut capture = self.captures.remove(&seat).expect("held press");
            if hit.position.is_some() {
                self.observe_pointer_motion(seat, device);
            }
            capture.update_drag(hit.position);
            if !hit
                .target
                .is_some_and(|t| content_target_continues(t, current))
            {
                return capture.finish(Outcome::Outside, Disposition::Consumed);
            }
            if capture.button == SECONDARY {
                let mut input = result(Disposition::Consumed);
                input.event = Some(Event::Secondary(current.clone()));
                return input;
            }
            let disposition = if current.pointer.is_drag() {
                Disposition::Consumed
            } else {
                Disposition::Activated(current.clone())
            };
            return capture.finish(Outcome::Inside, disposition);
        }
        let mut input = result(Disposition::Consumed);
        if kind == InputEventKind::PointerMotion {
            let capture = self.captures.get_mut(&seat).expect("held press");
            if capture.update_drag(hit.position) {
                input.event = capture.drag.map(Event::Drag);
            }
        }
        input
    }

    fn observe(
        &mut self,
        seat: SeatId,
        hit: &Hit<'_>,
        packet: Option<(DeviceId, InputEventKind)>,
        input: &mut ContentPointerInput,
    ) {
        let transient = hit
            .popout
            .map(|(owner, popout)| (owner.grant, popout.allocation));
        let dismissing = self.awaiting_dismissal(seat, hit);
        if !dismissing {
            self.dismissals.remove(&seat);
        }
        let held = self.captures.get(&seat);
        let on_target = hit.target.filter(|t| {
            !dismissing
                && !self.position_quarantined(seat)
                && t.continuity.is_some()
                && held.is_none_or(|capture| content_target_continues(t, &capture.target))
        });
        // Loss of the position source blocks a fresh over. Another wheel
        // may still own a count on the same uninterrupted track.
        let hover = on_target.filter(|t| {
            t.pointer.hover
                && (!hit.outside || held.is_some())
                && self.pointer_sources.get(&seat) != Some(&PointerSource::Departed)
        });
        // A held target on its own bar survives the popout. Until release,
        // only motion or replacement can end that highlight.
        let blocking = transient.filter(|_| held.is_none());
        let tentative = matches!(input.event, Some(Event::Press { .. }));
        let dragging = (!tentative && held.is_some_and(|capture| capture.drag.is_some()))
            || matches!(input.event, Some(Event::End { drag: Some(_), .. }));
        input.hover = self.hover(seat, hover, hit.bindings, blocking, dismissing);
        // Release can itself be the first return to the held bar. Session
        // restores over for the inside release, then clears it after the end.
        if hit.outside
            && let Some(t) = on_target.filter(|t| t.pointer.hover)
            && (matches!(input.disposition, Disposition::Activated(_))
                || matches!(
                    input.event,
                    Some(
                        Event::End {
                            outcome: Outcome::Inside,
                            ..
                        } | Event::Secondary(_)
                    )
                ))
        {
            input.hover.clear = Some((t.grant, Cause::Transient));
        }
        let wheel = on_target.filter(|t| {
            !hit.outside && !dragging && (t.pointer.steps_vertical || t.pointer.steps_horizontal)
        });
        self.wheel(seat, wheel, packet, input);
    }
}

impl ContentCapture {
    fn reports_press(&self) -> bool {
        self.button == crate::CHROME_PRIMARY_BUTTON && self.target.pointer.press
    }

    fn finish(self, outcome: Outcome, disposition: Disposition) -> ContentPointerInput {
        let mut input = result(disposition);
        if self.reports_press() {
            input.event = Some(Event::End {
                target: self.target,
                outcome,
                drag: self.drag,
            });
        }
        input
    }

    /// Map the unclipped point through the transform held at the press.
    /// Leaving the viewport never hands the drag to another target.
    fn update_drag(&mut self, point: Option<Point>) -> bool {
        let policy = self.target.pointer;
        if !policy.is_drag() || !self.reports_press() {
            return false;
        }
        let Some(point) = point.filter(|p| p.x.is_finite() && p.y.is_finite()) else {
            return false;
        };
        let viewport = self.transform.viewport;
        let logical = self.target.allocation_logical;
        let pixel = self.target.allocation_pixel;
        let bounds = self.target.bounds_px;
        let steps = f64::from(policy.drag_axis_steps);
        let value =
            |offset: f64, span: f64| ((offset / span).clamp(0.0, 1.0) * steps).round() as u16;
        let drag = ContentDragValue {
            x: if policy.drag_x {
                let x = (point.x - f64::from(viewport.x) - f64::from(logical.x))
                    * f64::from(pixel.width)
                    / f64::from(logical.width);
                value(x - f64::from(bounds.x), f64::from(bounds.width))
            } else {
                0
            },
            y: if policy.drag_y {
                let y = (point.y - f64::from(viewport.y) - f64::from(logical.y))
                    * f64::from(pixel.height)
                    / f64::from(logical.height);
                value(y - f64::from(bounds.y), f64::from(bounds.height))
            } else {
                0
            },
        };
        self.drag.replace(drag) != Some(drag)
    }
}
