//! Only a registered personal Assistant may reserve a request key. A
//! release requests review or invocation. It never confirms that review.
use super::*;
use crate::diagnostics::assistant::Recorder;

pub(in crate::operator::admission) struct Button {
    key: RequestKey,
    state: State,
    status: Option<Recorder>,
}

enum State {
    Idle,
    Down {
        gesture: Gesture,
        end: Instant,
        cue_attempted: bool,
    },
    Ready(Instant),
    Waiting(Instant, u8),
    Unavailable(Option<Instant>),
}

impl Button {
    pub(in crate::operator::admission) fn release_cue_due(&self) -> bool {
        matches!(&self.state, State::Down { gesture: Gesture::Pressed(_, at), end, .. }
            if self.key == RequestKey::F9 && Instant::now() < *end
                && (1000..4500).contains(&monotonic_ms().wrapping_sub(*at)))
    }

    pub(in crate::operator::admission) fn show_release_cue(
        &mut self,
        screen: &mut dyn OperatorDisplay,
    ) -> bool {
        if self.key != RequestKey::F9 {
            return false;
        }
        // The cue can expire between needs_notice and this turn. Never turn
        // its expiry or a failed paint into a decision about the hold.
        let due = self.release_cue_due();
        let State::Down { cue_attempted, .. } = &mut self.state else {
            return false;
        };
        if due
            && !std::mem::replace(cue_attempted, true)
            && let Some(cue) =
                sophia_backend_live::LiveSessionNotice::new(vec!["Release F9 now".into()])
        {
            let _ = screen.set_notice(Some(cue));
        }
        true
    }
}

impl AuthenticatedSeat {
    pub(in crate::operator::admission) fn enable_button(&mut self) {
        self.button = Some(Button {
            key: RequestKey::Assistant,
            state: State::Idle,
            status: None,
        });
    }

    pub(crate) fn record_assistant(&mut self, status: Recorder) -> io::Result<()> {
        self.button.as_mut().ok_or_else(denied)?.status = Some(status);
        Ok(())
    }

    pub(crate) fn report_assistant(&self, stage: AssistantStage) {
        if let Some(status) = self.button.as_ref().and_then(|b| b.status.as_ref()) {
            status.record(stage);
        }
    }

    pub(crate) fn set_request_key(&mut self, key: RequestKey) -> io::Result<()> {
        self.button.as_mut().ok_or_else(denied)?.key = key;
        // Only the attended check uses F9. Its observer cannot stop a second action.
        if key == RequestKey::F9 {
            self.command_budget.get_or_insert(1);
        }
        Ok(())
    }

    pub(crate) fn request_key(&self, seat: SeatId, device: DeviceId) -> Option<RequestKey> {
        let key = self.button.as_ref()?.key;
        self.owner_keyboard(seat, device).then_some(key)
    }

    pub(crate) fn assistant_key(
        &mut self,
        device: DeviceId,
        pressed: bool,
        time_msec: u64,
    ) -> Result<(), AssistantStage> {
        let button = self
            .button
            .as_mut()
            .ok_or(AssistantStage::InputInterrupted)?;
        let at = u32::try_from(time_msec).map_err(|_| AssistantStage::HoldStale)?;
        let now = monotonic_ms();
        let age = now.wrapping_sub(at);
        if self.pending.is_some() || self.holder.is_some() {
            return Err(AssistantStage::InputInterrupted);
        }
        if age > 500 {
            return Err(AssistantStage::HoldStale);
        }
        // Retained deadlines must not wrap with libinput's millisecond clock.
        let fresh_until = Instant::now() + Duration::from_millis(u64::from(500 - age));
        button.state = match &mut button.state {
            State::Idle | State::Unavailable(_) if pressed => State::Down {
                gesture: Gesture::Pressed(device, at),
                end: fresh_until + Duration::from_secs(5),
                cue_attempted: false,
            },
            State::Down { gesture, end, .. } if !pressed => {
                if Instant::now() >= *end {
                    return Err(AssistantStage::HoldTooLong);
                }
                gesture.advance(device, false, at, now)?;
                State::Ready(fresh_until)
            }
            _ => return Err(AssistantStage::InputInterrupted),
        };
        if !pressed {
            self.report_assistant(AssistantStage::Requested);
        }
        Ok(())
    }

    pub(crate) fn stop_idle_assistant(&mut self, seat: SeatId, device: DeviceId) -> bool {
        if !self.owner_keyboard(seat, device) {
            return false;
        }
        let Some(principal) = self.assistant_principal else {
            return false;
        };
        if self
            .record(principal)
            .is_none_or(|r| r.policy.consent != AssistantConsent::AlwaysAllowWhileUnlocked)
        {
            return false;
        }
        self.stop(principal);
        true
    }

    pub(crate) fn cancel_button(&mut self, reason: AssistantStage) {
        if let Some(button) = self.button.as_mut()
            && let State::Down { end, .. } = std::mem::replace(&mut button.state, State::Idle)
        {
            // Input used to leave the session may be the first event after
            // the release deadline. It couldn't have interrupted a valid hold.
            self.report_assistant(
                if matches!(reason, AssistantStage::InputInterrupted) && Instant::now() >= end {
                    AssistantStage::HoldExpired
                } else {
                    reason
                },
            );
        }
    }

    pub(crate) fn assistant_unavailable(&mut self) {
        if let Some(button) = &mut self.button {
            button.state = State::Unavailable(None);
            self.report_assistant(AssistantStage::Unavailable);
        }
    }

    pub(in crate::operator::admission) fn unavailable_notice(&self) -> bool {
        matches!(self.button.as_ref().map(|b| &b.state),
            Some(State::Unavailable(until)) if until.is_none_or(|end| Instant::now() < end))
    }

    pub(in crate::operator::admission) fn show_unavailable(
        &mut self,
        screen: &mut dyn OperatorDisplay,
    ) -> io::Result<()> {
        if let Some(State::Unavailable(end @ None)) = self.button.as_mut().map(|b| &mut b.state) {
            let notice = sophia_backend_live::LiveSessionNotice::new(vec![
                "Assistant unavailable for this login".into(),
            ])
            .ok_or_else(denied)?;
            screen.set_notice(Some(notice))?;
            *end = Some(Instant::now() + Duration::from_secs(3));
        }
        Ok(())
    }

    pub(crate) fn button_pending(&self) -> bool {
        matches!(self.button.as_ref().map(|b| &b.state),
            Some(State::Ready(end) | State::Waiting(end, _)) if Instant::now() < *end)
    }

    pub(in crate::operator::admission) fn request_button(&mut self, kind: u8) -> bool {
        let Some(button) = self.button.as_mut() else {
            return false;
        };
        let State::Ready(end) = button.state else {
            return false;
        };
        if Instant::now() >= end {
            button.state = State::Idle;
            return false;
        }
        if self.command_budget == Some(0) {
            button.state = State::Idle;
            self.report_assistant(AssistantStage::RequestRejected);
            return false;
        }
        button.state = State::Waiting(end, kind);
        true
    }

    pub(in crate::operator::admission) fn take_button(&mut self, kind: u8) -> bool {
        let Some(button) = self.button.as_mut() else {
            return false;
        };
        matches!(std::mem::replace(&mut button.state, State::Idle),
            State::Waiting(end, expected) if kind == expected && Instant::now() < end)
    }
}
