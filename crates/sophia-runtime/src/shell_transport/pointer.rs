//! Revision 20 pointer records on their way to the client. Session decides what
//! is sent and when. This holds the credits, numbers the records and queues them.
use super::control_budget::{CONTROL_RECORD_BYTES, Class};
use super::outbound::OutboundRecord;
use super::{ShellComponentTransport, ShellTransportConnection, ShellTransportError};
use sophia_protocol::TransactionId;
pub use sophia_protocol::shell_r20::pointer::Place as ContentPointerPlace;
use sophia_protocol::shell_r20::{TARGET_POINTER, pointer};

/// What a pointer record says. A `reason` is a number of the contract's table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContentPointerMessage {
    /// Over a target with reason 0, or over none with the reason why.
    Hover {
        over: Option<ContentPointerPlace>,
        reason: u16,
    },
    Press {
        place: ContentPointerPlace,
        press_id: u64,
    },
    /// Outcome 1 is released inside, 2 released outside, 3 cancelled.
    PressEnd {
        press_id: u64,
        outcome: u16,
        reason: u16,
    },
    Drag {
        press_id: u64,
        x: u32,
        y: u32,
        last: bool,
    },
    Steps {
        place: ContentPointerPlace,
        vertical: i16,
        horizontal: i16,
    },
}

/// The highest sequence queued and the highest acknowledged, for one kind. A
/// queued record counts as outstanding before the client can read it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ContentPointerCount {
    pub sent: u64,
    pub acked: u64,
}

impl ContentPointerCount {
    pub const fn outstanding(self) -> u64 {
        self.sent - self.acked
    }
}

/// A press, its end and an action have no sequence and no count.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ContentPointerProgress {
    pub hover: ContentPointerCount,
    pub drag: ContentPointerCount,
    pub steps: ContentPointerCount,
}

#[derive(Default)]
pub(super) struct PointerState {
    /// Credits held for records that Session may still send.
    pub(super) credits: usize,
    /// Places held among `max_pending_actions`.
    pub(super) action_places: usize,
    /// What Limits said. Set once, when the connection is negotiated.
    pub(super) permissions: crate::ContentPointerPermissions,
    progress: ContentPointerProgress,
}

impl ShellComponentTransport {
    /// Whether the peer selected the pointer extension. It grants nothing.
    pub fn pointer_negotiated(&self) -> bool {
        self.serves_pointer()
    }

    pub(super) fn serves_pointer(&self) -> bool {
        // The capabilities outlive the connection; the grant does not.
        self.content_grant.is_some() && self.capabilities & TARGET_POINTER != 0
    }

    /// What this connection's Limits permit: nothing before the negotiation,
    /// after the content ends or without the capability. Limits never change
    /// on a live connection.
    pub fn pointer_permissions(&self) -> crate::ContentPointerPermissions {
        self.pointer.permissions
    }

    /// Holds room for `credits` records, and a pending-action place with
    /// `action_place`. It holds all of it or, with `false`, nothing.
    #[must_use]
    pub fn reserve_pointer(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        credits: usize,
        action_place: bool,
    ) -> bool {
        if !self.serves_pointer()
            || !self.control_capacity_available(epochs, credits)
            || (action_place && !self.action_place_available())
        {
            return false;
        }
        self.pointer.credits += credits;
        self.pointer.action_places += usize::from(action_place);
        true
    }

    /// Returns room that no record used. More than is held is refused whole.
    pub fn release_pointer(
        &mut self,
        credits: usize,
        action_place: bool,
    ) -> Result<(), ShellTransportError> {
        let left = self.pointer.credits.checked_sub(credits);
        let places = self
            .pointer
            .action_places
            .checked_sub(usize::from(action_place));
        let (Some(left), Some(places)) = (left, places) else {
            return Err(ShellTransportError::ContentQueueSaturated);
        };
        self.pointer.credits = left;
        self.pointer.action_places = places;
        Ok(())
    }

    /// Queues one record under a held credit, and returns its sequence if its
    /// kind has one. An error changes nothing: the credit is still held, and
    /// neither `event_id` nor a sequence is spent.
    pub fn send_pointer(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        transaction: TransactionId,
        event_id: u64,
        message: ContentPointerMessage,
    ) -> Result<Option<u64>, ShellTransportError> {
        let grant = self
            .content_grant
            .filter(|_| self.serves_pointer())
            .ok_or(ShellTransportError::MissingCapability)?;
        if self.pointer.credits == 0 {
            return Err(ShellTransportError::ContentQueueSaturated);
        }
        let permitted = self.pointer.permissions;
        let allowed = match message {
            ContentPointerMessage::Hover { .. } => permitted.hover,
            ContentPointerMessage::Drag { x, y, .. } => {
                permitted.drag && x.max(y) <= permitted.drag_axis_steps().into()
            }
            _ => permitted.press,
        };
        if !allowed {
            return Err(ShellTransportError::WrongContentRecord);
        }
        let mut progress = self.pointer.progress;
        let mut next = |count: fn(&mut ContentPointerProgress) -> &mut ContentPointerCount| {
            let count = count(&mut progress);
            count.sent = count
                .sent
                .checked_add(1)
                .ok_or(ShellTransportError::ContentQueueSaturated)?;
            Ok::<_, ShellTransportError>(count.sent)
        };
        let (value, sequence) = match message {
            ContentPointerMessage::Hover { over, reason } => {
                let sequence = next(|p| &mut p.hover)?;
                let value = pointer::PointerValue::Hover {
                    over,
                    reason,
                    sequence,
                };
                (value, Some(sequence))
            }
            ContentPointerMessage::Press { place, press_id } => {
                (pointer::PointerValue::Press { place, press_id }, None)
            }
            ContentPointerMessage::PressEnd {
                press_id,
                outcome,
                reason,
            } => {
                let value = pointer::PointerValue::PressEnd {
                    press_id,
                    outcome,
                    reason,
                };
                (value, None)
            }
            ContentPointerMessage::Drag {
                press_id,
                x,
                y,
                last,
            } => {
                let sequence = next(|p| &mut p.drag)?;
                let value = pointer::PointerValue::Drag {
                    press_id,
                    x,
                    y,
                    last,
                    sequence,
                };
                (value, Some(sequence))
            }
            ContentPointerMessage::Steps {
                place,
                vertical,
                horizontal,
            } => {
                let sequence = next(|p| &mut p.steps)?;
                let value = pointer::PointerValue::Steps {
                    place,
                    vertical,
                    horizontal,
                    sequence,
                };
                (value, Some(sequence))
            }
        };
        let admitted = self.admit_record(
            OutboundRecord::Pointer(pointer::PointerEvent {
                // The journal puts its own number here.
                journal_sequence: 1,
                transaction,
                grant,
                event_id,
                value,
            }),
            Class::Control {
                limit: CONTROL_RECORD_BYTES,
                oversize: ShellTransportError::ContentQueueSaturated,
            },
        )?;
        if !self.record_capacity_available(epochs, admitted.charge, true, true) {
            return Err(ShellTransportError::ContentQueueSaturated);
        }
        self.transfer_record(admitted);
        self.pointer.credits -= 1;
        self.pointer.progress = progress;
        Ok(sequence)
    }

    /// Queues an activation, kind 1 or 4, from room that is already held: two
    /// credits, for it and its possible cancellation, and an action place.
    /// From then on it is a live action like any other. An error changes
    /// nothing.
    pub fn send_reserved_action(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        transaction: TransactionId,
        action: &sophia_protocol::ContentAction,
    ) -> Result<(), ShellTransportError> {
        if !self.serves_pointer() {
            return Err(ShellTransportError::MissingCapability);
        }
        if !matches!(action.kind, 1 | pointer::ACTION_SECONDARY) {
            return Err(ShellTransportError::WrongContentRecord);
        }
        if action.kind == pointer::ACTION_SECONDARY && !self.pointer.permissions.press {
            return Err(ShellTransportError::WrongContentRecord);
        }
        if self.pointer.credits < 2
            || self.pointer.action_places == 0
            || self
                .action_cancellations
                .iter()
                .any(|pending| pending.event_id == action.event_id)
        {
            return Err(ShellTransportError::ContentQueueSaturated);
        }
        self.queue_content_record(
            epochs,
            transaction,
            &sophia_protocol::ShellContentRecord::Action(action.clone()),
            true,
        )?;
        self.pointer.credits -= 2;
        self.pointer.action_places -= 1;
        // The held place counted against the capacity, so this never grows.
        self.action_cancellations.push(action.clone());
        Ok(())
    }

    pub fn pointer_progress(&self) -> ContentPointerProgress {
        self.pointer.progress
    }

    /// Applies every acknowledgement that arrived. One for another grant, or
    /// for a record that was not in the journal yet, ends the connection.
    pub(super) fn apply_pointer_acks(&mut self) -> Result<(), ShellTransportError> {
        while let Some((ack, appended)) = self
            .files_mut()
            .and_then(|files| files.export_mut().take_pointer_ack())
        {
            if Some(ack.grant) != self.content_grant {
                return Err(ShellTransportError::WrongContentGrant);
            }
            let progress = &mut self.pointer.progress;
            let count = match ack.kind {
                pointer::AckKind::Hover => &mut progress.hover,
                pointer::AckKind::Drag => &mut progress.drag,
                pointer::AckKind::Steps => &mut progress.steps,
            };
            if ack.sequence > appended {
                return Err(ShellTransportError::WrongActivation);
            }
            // A late or repeated one changes nothing.
            count.acked = count.acked.max(ack.sequence);
        }
        Ok(())
    }
}

impl ShellTransportConnection<'_> {
    /// See [`ShellComponentTransport::pointer_negotiated`].
    pub fn pointer_negotiated(&self) -> bool {
        self.state.pointer_negotiated()
    }

    /// See [`ShellComponentTransport::pointer_permissions`].
    pub fn pointer_permissions(&self) -> crate::ContentPointerPermissions {
        self.state.pointer_permissions()
    }

    /// See [`ShellComponentTransport::reserve_pointer`].
    #[must_use]
    pub fn reserve_pointer(&mut self, credits: usize, action_place: bool) -> bool {
        self.state
            .reserve_pointer(self.content_epochs, credits, action_place)
    }

    /// See [`ShellComponentTransport::release_pointer`].
    pub fn release_pointer(
        &mut self,
        credits: usize,
        action_place: bool,
    ) -> Result<(), ShellTransportError> {
        self.state.release_pointer(credits, action_place)
    }

    /// See [`ShellComponentTransport::send_pointer`].
    pub fn send_pointer(
        &mut self,
        transaction: TransactionId,
        event_id: u64,
        message: ContentPointerMessage,
    ) -> Result<Option<u64>, ShellTransportError> {
        self.state
            .send_pointer(self.content_epochs, transaction, event_id, message)
    }

    /// See [`ShellComponentTransport::send_reserved_action`].
    pub fn send_reserved_action(
        &mut self,
        transaction: TransactionId,
        action: &sophia_protocol::ContentAction,
    ) -> Result<(), ShellTransportError> {
        self.state
            .send_reserved_action(self.content_epochs, transaction, action)
    }

    pub fn pointer_progress(&self) -> ContentPointerProgress {
        self.state.pointer_progress()
    }
}
