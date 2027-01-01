//! Admission and delivery for the bars on a connection. The physical
//! target can change many times while the peer still knows the old one.
use super::*;
use sophia_engine::{
    ContentDragValue as Value, ContentPointerCause as Cause,
    ContentPointerDisposition as Disposition, ContentPointerEvent as Event, ContentPointerInput,
    ContentPressOutcome as Outcome, PresentedContentTarget as Target, content_hover_continues,
    content_target_continues,
};
use sophia_runtime::{
    ContentPointerMessage as Message, ContentPointerPlace as Place,
    ContentPointerProgress as Progress,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

trait Output {
    fn progress(&self) -> Progress;
    fn reserve(&mut self, credits: usize, action: bool) -> bool;
    fn release(&mut self, credits: usize, action: bool) -> Result<()>;
    fn next_id(&self) -> u64;
    fn send(&mut self, message: Message) -> Result<()>;
    fn activate(&mut self, target: &Target, kind: u16) -> Result<()>;
}

fn place(t: &Target) -> Place {
    Place {
        output: t.output,
        candidate_generation: t.candidate_generation,
        presentation_epoch: t.presentation_epoch,
        interaction_generation: t.interaction_generation,
        allocation: t.allocation,
        target_id: t.target_id,
        target_generation: t.target_generation,
        action_id: t.action_id,
    }
}

struct Press {
    id: u64,
    target: Target,
    pending: Option<Value>,
    last: Option<Value>,
}

struct Steps {
    target: Target,
    vertical: i16,
    horizontal: i16,
}

#[derive(Default)]
pub(in crate::live_session::metadata_shell) struct PointerState {
    // A reported target always owns one credit for its eventual none.
    reported: Option<Target>,
    wanted: Option<Target>,
    press: Option<Press>,
    steps: Option<Steps>,
    next_drag_usec: u64,
}

fn reason(cause: Cause, external: u16) -> u16 {
    match cause {
        Cause::Left => 1,
        Cause::Replaced => 2,
        Cause::Transient => 3,
        Cause::Interrupted => external,
    }
}

impl PointerState {
    #[cfg(feature = "experimental-output-bindings")]
    fn retire_output(
        &mut self,
        out: &mut impl Output,
        output: sophia_protocol::ContentOutputId,
        reason: u16,
    ) -> Result<()> {
        if self.reported.as_ref().is_some_and(|t| t.output == output) {
            self.clear(out, reason)?;
        }
        if self.wanted.as_ref().is_some_and(|t| t.output == output) {
            self.wanted = None;
        }
        if self
            .steps
            .as_ref()
            .is_some_and(|s| s.target.output == output)
        {
            self.steps = None;
        }
        if let Some(press) = &self.press
            && press.target.output == output
        {
            let target = press.target.clone();
            let value = press.pending.or(press.last);
            self.finish(
                out,
                &target,
                Outcome::Cancelled(Cause::Interrupted),
                value,
                reason,
            )?;
        }
        Ok(())
    }

    fn over_cost(&self, target: &Target) -> usize {
        if !target.pointer.hover {
            return 0;
        }
        match &self.reported {
            Some(old) if content_hover_continues(old, target) => 0,
            Some(_) => 1,
            None => 2,
        }
    }

    fn clear(&mut self, out: &mut impl Output, reason: u16) -> Result<()> {
        if self.reported.is_some() {
            out.send(Message::Hover { over: None, reason })?;
            self.reported = None;
        }
        Ok(())
    }

    // Caller has already reserved the over and (if needed) its standing none.
    fn current(&mut self, out: &mut impl Output, target: &Target) -> Result<()> {
        if !target.pointer.hover {
            return self.clear(out, 1);
        }
        if self.over_cost(target) != 0 {
            out.send(Message::Hover {
                over: Some(place(target)),
                reason: 0,
            })?;
        }
        self.reported = Some(target.clone());
        Ok(())
    }

    fn admit(
        &mut self,
        out: &mut impl Output,
        target: &Target,
        credits: usize,
        action: bool,
        press: bool,
    ) -> Result<bool> {
        let cost = self.over_cost(target);
        let outstanding = out.progress().hover.outstanding();
        if (cost > 0 && outstanding >= 2)
            || (press && target.pointer.hover && outstanding > 2)
            || !out.reserve(credits + cost, action)
        {
            return Ok(false);
        }
        self.current(out, target)?;
        Ok(true)
    }

    fn start(
        &mut self,
        out: &mut impl Output,
        target: &Target,
        value: Option<Value>,
    ) -> Result<bool> {
        let drag = target.pointer.is_drag();
        // Hold the entire release now. A non-drag also holds an action place.
        let credits = if drag { 3 } else { 4 } + 2 * usize::from(target.pointer.hover);
        if self.press.is_some()
            || (drag && out.progress().drag.outstanding() != 0)
            || !self.admit(out, target, credits, !drag, true)?
        {
            return Ok(false);
        }
        let id = out.next_id();
        out.send(Message::Press {
            place: place(target),
            press_id: id,
        })?;
        if drag {
            self.steps = None;
        }
        self.press = Some(Press {
            id,
            target: target.clone(),
            pending: value,
            last: None,
        });
        Ok(true)
    }

    fn finish(
        &mut self,
        out: &mut impl Output,
        current: &Target,
        outcome: Outcome,
        value: Option<Value>,
        external: u16,
    ) -> Result<()> {
        let press = self.press.take().ok_or("pointer end without admission")?;
        let drag = press.target.pointer.is_drag();
        let inside = outcome == Outcome::Inside;
        let mut unused = 2 * usize::from(press.target.pointer.hover);
        if inside {
            unused -= self.over_cost(current);
            self.current(out, current)?;
        }
        if drag {
            let value = value.ok_or("drag ended without its final value")?;
            out.send(drag_message(press.id, value, true))?;
        }
        let (outcome, reason) = match outcome {
            Outcome::Inside => (1, 0),
            Outcome::Outside => (2, 0),
            Outcome::Cancelled(cause) => (3, reason(cause, external)),
        };
        out.send(Message::PressEnd {
            press_id: press.id,
            outcome,
            reason,
        })?;
        if inside && !drag {
            out.activate(current, ACTION_ACTIVATE)?;
        }
        let return_action = !inside && !drag;
        unused += 2 * usize::from(return_action);
        if unused != 0 {
            out.release(unused, return_action)?;
        }
        Ok(())
    }

    fn accumulate(&mut self, target: &Target, vertical: i16, horizontal: i16) {
        if self.press.as_ref().is_some_and(|p| {
            p.target.pointer.is_drag() || !content_target_continues(&p.target, target)
        }) {
            return;
        }
        if self
            .steps
            .as_ref()
            .is_some_and(|s| !content_target_continues(&s.target, target))
        {
            self.steps = None;
        }
        let count = self.steps.get_or_insert_with(|| Steps {
            target: target.clone(),
            vertical: 0,
            horizontal: 0,
        });
        count.target = target.clone();
        count.vertical = count.vertical.saturating_add(vertical).clamp(-16, 16);
        count.horizontal = count.horizontal.saturating_add(horizontal).clamp(-16, 16);
        if count.vertical == 0 && count.horizontal == 0 {
            self.steps = None;
        }
    }

    // Called on every service turn. A journal read can free credits even
    // if no pointer acknowledgement or new input arrives.
    fn flush(&mut self, out: &mut impl Output, now_usec: u64, rate: u32) -> Result<()> {
        if self.steps.is_some() && out.progress().steps.outstanding() == 0 {
            let count = self.steps.take().unwrap();
            if !self.admit(out, &count.target, 1, false, false)? {
                self.steps = Some(count);
                return Ok(());
            }
            out.send(Message::Steps {
                place: place(&count.target),
                vertical: count.vertical,
                horizontal: count.horizontal,
            })?;
        }
        if let Some(target) = self.wanted.clone() {
            let cost = self.over_cost(&target);
            if cost != 0 && out.progress().hover.outstanding() == 0 && out.reserve(cost, false) {
                self.current(out, &target)?;
            }
        }
        if let Some(press) = &mut self.press
            && let Some(value) = press.pending
            && press.last != Some(value)
            && rate != 0
            && now_usec >= self.next_drag_usec
            && out.progress().drag.outstanding() == 0
            && out.reserve(1, false)
        {
            out.send(drag_message(press.id, value, false))?;
            press.last = Some(value);
            press.pending = None;
            self.next_drag_usec =
                now_usec.saturating_add(1_000_000_000_u64.div_ceil(u64::from(rate)));
        }
        Ok(())
    }
}

fn drag_message(press_id: u64, value: Value, last: bool) -> Message {
    Message::Drag {
        press_id,
        x: u32::from(value.x),
        y: u32::from(value.y),
        last,
    }
}

// The grant owner passes the whole presented set. It must include the old
// reported target when a different over is waiting for an acknowledgement.
struct Observation<'a> {
    grant: sophia_protocol::ContentGrant,
    input: &'a ContentPointerInput,
    permit_new: bool,
    hover: Option<&'a Target>,
    external: u16,
    now_usec: u64,
    rate: u32,
}

impl PointerState {
    fn route<'a>(
        &mut self,
        out: &mut impl Output,
        obs: Observation<'_>,
        presented: impl Iterator<Item = &'a Target> + Clone,
    ) -> Result<bool> {
        let Observation {
            grant,
            input,
            permit_new,
            hover,
            external,
            now_usec,
            rate,
        } = obs;
        self.wanted = hover.filter(|t| t.grant == grant).cloned();
        let activated = match &input.disposition {
            Disposition::Activated(t) if t.grant == grant => Some(t),
            _ => None,
        };
        let inside = activated.is_some()
            || matches!(&input.event,
            Some(Event::End { target, outcome: Outcome::Inside, .. } | Event::Secondary(target))
                if target.grant == grant);
        let clear = input
            .hover
            .clear
            .filter(|(g, _)| *g == grant)
            .map(|(_, cause)| cause);
        let clear_last = inside && clear == Some(Cause::Transient);
        if input.discard_steps {
            self.steps = None;
        } else if let Some(count) = &mut self.steps {
            // A repaint may change the wire identity even when the same
            // physical track survives. Never send the old picture's epoch.
            if let Some(current) = presented
                .clone()
                .find(|t| content_target_continues(&count.target, t))
            {
                count.target = current.clone();
            } else {
                self.steps = None;
            }
        }
        // Compare the last over we sent, not just the target Engine left.
        if let Some(old) = &self.reported {
            let missing = !presented.clone().any(|t| content_hover_continues(old, t));
            if !clear_last && let Some(cause @ (Cause::Interrupted | Cause::Transient)) = clear {
                self.clear(out, reason(cause, external))?;
            } else if missing {
                self.clear(out, 2)?;
            } else if !clear_last
                && self
                    .wanted
                    .as_ref()
                    .map_or_else(|| clear.is_some(), |next| next.output != old.output)
            {
                self.clear(out, 1)?;
            }
        }
        // A denied new target must still settle the old hover and wheel.
        if !permit_new {
            if clear_last {
                self.clear(out, 3)?;
            }
            return Ok(false);
        }
        let mut accepted = true;
        match &input.event {
            Some(Event::Press { target, drag }) if target.grant == grant => {
                if !self.start(out, target, *drag)? {
                    // Engine must refuse the capture before the next input.
                    return Ok(false);
                }
            }
            Some(Event::Drag(value)) => {
                if let Some(p) = &mut self.press {
                    p.pending = Some(*value);
                }
            }
            Some(Event::End {
                target,
                outcome,
                drag,
            }) if target.grant == grant => {
                let current = if *outcome == Outcome::Inside {
                    presented
                        .clone()
                        .find(|t| content_target_continues(target, t))
                        .ok_or("inside release lost its presented target")?
                } else {
                    target
                };
                self.finish(out, current, *outcome, *drag, external)?;
            }
            Some(Event::Steps {
                target,
                vertical,
                horizontal,
            }) if target.grant == grant => {
                self.accumulate(target, *vertical, *horizontal);
            }
            Some(Event::Secondary(target)) if target.grant == grant => {
                accepted = self.admit(out, target, 2, true, false)?;
                if accepted {
                    out.activate(target, 4)?;
                }
            }
            _ => {
                if let Some(target) = activated {
                    accepted = self.admit(out, target, 2, true, false)?;
                    if accepted {
                        out.activate(target, ACTION_ACTIVATE)?;
                    }
                }
            }
        }
        if clear_last {
            self.clear(out, 3)?;
        }
        if accepted {
            self.flush(out, now_usec, rate)?;
        }
        Ok(accepted)
    }
}

struct Connection<'a, 'b> {
    ledger: &'a mut ContentActionLedger,
    transport: &'a mut ShellTransportConnection<'b>,
    transaction: &'a mut dyn FnMut() -> Result<TransactionId>,
    now_msec: u64,
}

impl Output for Connection<'_, '_> {
    fn progress(&self) -> Progress {
        self.transport.pointer_progress()
    }

    fn reserve(&mut self, credits: usize, action: bool) -> bool {
        if action
            && (self.ledger.live.len() >= self.ledger.live.capacity()
                || self.transport.content_limits().is_none_or(|limits| {
                    self.ledger.live.len()
                        + self
                            .ledger
                            .dismissals
                            .iter()
                            .filter(|d| d.notification_sent)
                            .count()
                        >= limits.max_pending_actions as usize
                }))
        {
            return false;
        }
        self.transport.reserve_pointer(credits, action)
    }

    fn release(&mut self, credits: usize, action: bool) -> Result<()> {
        Ok(self.transport.release_pointer(credits, action)?)
    }

    fn next_id(&self) -> u64 {
        self.ledger.next_event_id
    }

    fn send(&mut self, message: Message) -> Result<()> {
        let id = self.next_id();
        let next = id
            .checked_add(1)
            .ok_or(ShellTransportError::InvalidConnectionEpoch)?;
        self.transport
            .send_pointer((self.transaction)()?, id, message)?;
        self.ledger.next_event_id = next;
        Ok(())
    }

    fn activate(&mut self, target: &Target, kind: u16) -> Result<()> {
        let timeout = self
            .transport
            .content_limits()
            .ok_or("missing action limits")?
            .action_ack_timeout_ms;
        let transaction = (self.transaction)()?;
        let authority = if self.transport.is_edge_provider() {
            ActionAuthority::Discrete
        } else {
            ActionAuthority::Indicator
        };
        self.ledger.queue_action(
            target.clone(),
            kind,
            authority,
            self.now_msec,
            u64::from(timeout),
            |action| self.transport.send_reserved_action(transaction, action),
        )?;
        Ok(())
    }
}

impl super::super::LiveContentSession {
    #[cfg(feature = "experimental-output-bindings")]
    pub(in crate::live_session::metadata_shell) fn interrupt_output_pointer(
        &mut self,
        state: &mut PointerState,
        transport: &mut ShellTransportConnection<'_>,
        output: Option<sophia_protocol::ContentOutputId>,
        reason: u16,
        transaction: &mut dyn FnMut() -> Result<TransactionId>,
    ) -> Result<()> {
        let now_msec = self.now_msec();
        let mut out = Connection {
            ledger: &mut self.actions,
            transport,
            transaction,
            now_msec,
        };
        if let Some(output) = output {
            return state.retire_output(&mut out, output, reason);
        }
        for row in &self.published_facts {
            state.retire_output(&mut out, row.output, reason)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::live_session::metadata_shell) fn deliver_pointer(
        &mut self,
        state: &mut PointerState,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &sophia_backend_live::LiveProductionVisualRuntime,
        input: &ContentPointerInput,
        hover: Option<&Target>,
        external: u16,
        transaction: &mut dyn FnMut() -> Result<TransactionId>,
    ) -> Result<bool> {
        let grant = transport
            .content_grant()
            .ok_or(ShellTransportError::WrongContentGrant)?;
        let permissions = transport.pointer_permissions();
        // An output change may have already spent the standing PressEnd.
        // Its later physical release cannot end a press on a different bar.
        #[cfg(feature = "experimental-output-bindings")]
        if self.each_output
            && let Some(Event::End { target, .. }) = &input.event
            && target.grant == grant
            && state.press.as_ref().is_none_or(|p| {
                p.target.output != target.output || p.target.allocation != target.allocation
            })
        {
            return Ok(false);
        }
        // A Presented receipt must precede the first input on that picture.
        if runtime.session_lock().is_none() && external != 8 {
            while self.observe_presentation(transport, runtime)? {}
        }
        let presented = runtime
            .input_projections()
            .iter()
            .flat_map(|p| &p.content)
            .filter(|b| b.authority_current && b.grant == grant)
            .filter(|b| {
                #[cfg(feature = "experimental-output-bindings")]
                if self.revoking_outputs.contains(&b.output) {
                    return false;
                }
                self.presented.get(&b.output).is_some_and(|p| {
                    p.grant == grant
                        && p.candidate_generation == b.candidate_generation
                        && p.presentation_epoch == b.presentation_epoch
                })
            })
            .flat_map(|b| b.targets.iter());
        let new_target = match &input.event {
            Some(
                Event::Press { target, .. }
                | Event::Steps { target, .. }
                | Event::Secondary(target),
            ) => Some(target),
            _ if input.event.is_none() => match &input.disposition {
                Disposition::Activated(t) => Some(t),
                _ => None,
            },
            _ => None,
        };
        let permit_new = new_target
            .filter(|t| t.grant == grant)
            .is_none_or(|target| {
                self.input_requested
                    && presented.clone().any(|t| t == target)
                    && (!target.pointer.hover || permissions.hover)
                    && (!target.pointer.press || permissions.press)
                    && (!target.pointer.is_drag() || permissions.drag)
                    && (!matches!(input.event, Some(Event::Steps { .. })) || permissions.press)
            });
        let hover = hover.filter(|t| permissions.hover && presented.clone().any(|p| p == *t));
        let now_msec = self.now_msec();
        let mut out = Connection {
            ledger: &mut self.actions,
            transport,
            transaction,
            now_msec,
        };
        let obs = Observation {
            grant,
            input,
            permit_new,
            hover,
            external,
            now_usec: action_monotonic_usec(),
            rate: permissions.drag_max_rate_millihz(),
        };
        state.route(&mut out, obs, presented)
    }
}

#[path = "../../../../../tests/support/pointer_admission.rs"]
mod pointer_admission;
