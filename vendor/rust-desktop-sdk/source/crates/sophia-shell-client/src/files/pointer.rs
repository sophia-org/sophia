//! Private trial of `TARGET_POINTER`, draft shell revision 20, on the panel
//! connection. No Sophia host offers it yet, and nothing falls back to
//! revision 19.
use super::{FileWire, events::Event};
use crate::{Admission, ShellClientError as Error, ShellClientOptions, ShellConnection};
use sophia_shell_protocol::{
    ContentAction, ContentActionAck, ContentTarget, ShellContentRecord, TransactionId,
    shell_files::*,
    shell_r20::{commit::*, pointer::*, *},
};

pub(super) const REQUIRED: u64 = BASE | TARGET_POINTER;
pub(super) const ACK: u16 = 283;
const ACTION: u16 = 37;
const SUBMITTED_BYTES: usize = SHELL_FILE_HEADER_BYTES + 16;

/// One pointer event or `Action`, in the order that Session sent them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PointerInput {
    Event(PointerEvent),
    Action(TransactionId, ContentAction),
}

pub(super) struct Pointer {
    pub(super) limits: Limits,
    state: PointerState,
    /// The state once the encoded record is queued.
    staged: Option<PointerState>,
}

impl Pointer {
    pub(super) fn new(limits: &[u8]) -> Result<Box<Self>, Error> {
        let limits = Limits::decode(limits, TARGET_POINTER)?;
        Ok(Box::new(Self {
            state: PointerState::new(&limits),
            limits,
            staged: None,
        }))
    }
    pub(super) fn commit(&mut self) {
        if let Some(state) = self.staged.take() {
            self.state = state;
        }
    }
    pub(super) fn cancel(&mut self) {
        self.staged = None;
    }
}

fn kind(record: &[u8]) -> u16 {
    u16::from_le_bytes([record[6], record[7]])
}

/// A record whose kind only revision 20 has.
pub(super) fn owns(record: &[u8]) -> bool {
    matches!(kind(record), 60..=64)
}

impl FileWire {
    pub(super) fn decode_pointer_event(
        &self,
        record: &[u8],
    ) -> Result<Option<(u64, Event)>, Error> {
        let Some(pointer) = &self.pointer else {
            return Ok(None);
        };
        let word = |at: usize| u64::from_le_bytes(record[at..at + 8].try_into().unwrap());
        let sequence = word(24);
        let event = match kind(record) {
            60..=64 => Event::Inbound(crate::wire::Inbound::Pointer(PointerInput::Event(
                PointerEvent::decode(record)?,
            ))),
            ACTION => {
                let (transaction, action) = decode_action(&pointer.limits, record)?;
                Event::Inbound(crate::wire::Inbound::Pointer(PointerInput::Action(
                    transaction,
                    action,
                )))
            }
            // The older codec does not know the kind that this receipt names.
            kind if kind == ShellFileKind::Submitted as u16
                && record.len() == SUBMITTED_BYTES
                && record[40..42] == ACK.to_le_bytes() =>
            {
                let mut known = record.to_vec();
                known[40..42].copy_from_slice(&(ShellFileKind::ActionAck as u16).to_le_bytes());
                let value = decode_shell_file_submitted(&known)?;
                Event::Submitted(value.submission_id, ACK)
            }
            _ => return Ok(None),
        };
        if word(8) != self.epoch {
            return Err(Error::Protocol("event from another connection epoch"));
        }
        Ok(Some((sequence, event)))
    }

    /// Once for each input, before the caller sees it.
    pub(super) fn follow_pointer(&mut self, input: &PointerInput) -> Result<(), Error> {
        let pointer = self.pointer.as_mut().ok_or(Error::MissingCapability)?;
        match input {
            PointerInput::Event(event) => pointer.state.event(event)?,
            PointerInput::Action(_, action) => {
                pointer.state.action(action)?;
            }
        }
        Ok(())
    }

    /// Only an action that is still held may be answered.
    pub(super) fn refuse_direct_answer(&self) -> Result<(), Error> {
        if self.pointer.is_some() {
            return Err(Error::InvalidArgument("use enqueue_pointer_answer"));
        }
        Ok(())
    }

    fn live_pointer(&mut self) -> Result<&mut Pointer, Error> {
        if let Some(error) = &self.fatal {
            return Err(error.clone());
        }
        self.cancel_encoded();
        self.pointer.as_deref_mut().ok_or(Error::MissingCapability)
    }

    fn encode_pointer_ack(&mut self, transaction: TransactionId) -> Result<Vec<Vec<u8>>, Error> {
        let submission = self.next_submission_id;
        let pointer = self.live_pointer()?;
        let mut state = pointer.state.clone();
        let Some(ack) = state.ack(transaction, submission) else {
            return Ok(Vec::new());
        };
        let bytes = ack.encode()?;
        pointer.staged = Some(state);
        self.next_submission_id += 1;
        Ok(self.stage_records(vec![bytes]))
    }

    fn encode_pointer_answer(
        &mut self,
        transaction: TransactionId,
        event_id: u64,
        disposition: u16,
    ) -> Result<Vec<Vec<u8>>, Error> {
        let pointer = self.live_pointer()?;
        let mut state = pointer.state.clone();
        let Some(a) = state.answer(event_id) else {
            return Ok(Vec::new());
        };
        let record = ShellContentRecord::ActionAck(ContentActionAck {
            grant: a.grant,
            output: a.output,
            candidate_generation: a.candidate_generation,
            presentation_epoch: a.presentation_epoch,
            interaction_generation: a.interaction_generation,
            allocation: a.allocation,
            target_id: a.target_id,
            target_generation: a.target_generation,
            action_id: a.action_id,
            event_id,
            disposition,
        });
        let header = self.next_header(ShellFileKind::ActionAck);
        let bytes = encode_shell_file_transaction(
            header,
            &ShellFileTransactionRecord {
                transaction,
                record,
            },
        )?;
        self.live_pointer()?.staged = Some(state);
        Ok(self.stage_records(vec![bytes]))
    }

    fn encode_targets(
        &mut self,
        commit: &ShellFrameCommit,
        targets: &[(ContentTarget, u32)],
    ) -> Result<Vec<Vec<u8>>, Error> {
        let limits = self.live_pointer()?.limits.clone();
        let value = ShellFrameRecord::Commit(commit.clone());
        self.check_frame(&value)?;
        let header = self.next_header(ShellFileKind::FrameCommit);
        let bytes = encode_commit(header, &limits, commit, targets).map_err(|e| match e {
            CommitError::Record(error) => error.into(),
            CommitError::OverLimits => Error::InvalidArgument("more targets than granted"),
        })?;
        self.stage_panel_frame(&value, bytes)
    }
}

impl ShellClientOptions {
    /// Exact revision 20 offer for a protected bar with pointer events by
    /// target. Use [`ShellConnection::from_attached`].
    pub const fn panel_pointer(handshake_timeout: std::time::Duration) -> Self {
        Self {
            minimum_revision: REVISION,
            maximum_revision: REVISION,
            required_capabilities: REQUIRED,
            handshake_timeout,
        }
    }
}

impl ShellConnection {
    pub fn pointer_limits(&self) -> Option<&Limits> {
        self.wire.pointer.as_deref().map(|p| &p.limits)
    }

    /// What the caller was told, through the last input it took.
    pub fn pointer_state(&self) -> Option<&PointerState> {
        self.wire.pointer.as_deref().map(|p| &p.state)
    }

    /// The oldest buffered pointer event or `Action`, without socket I/O.
    /// [`Self::take_content`] never returns an `Action` on this connection.
    ///
    /// # Errors
    /// A record that Session may not send closes the connection.
    pub fn take_pointer(&mut self) -> Result<Option<PointerInput>, Error> {
        if self.wire.pointer.is_none() {
            return Err(Error::MissingCapability);
        }
        let at = self
            .inbox
            .iter()
            .position(|item| matches!(item, crate::wire::Inbound::Pointer(_)));
        let Some(crate::wire::Inbound::Pointer(input)) = at.and_then(|i| self.inbox.remove(i))
        else {
            return if self.wire.peer_closed() {
                Err(Error::PeerClosed)
            } else {
                Ok(None)
            };
        };
        if let Err(error) = self.wire.follow_pointer(&input) {
            self.close();
            return Err(error);
        }
        Ok(Some(input))
    }

    /// Queue one `PointerAck` for every record of one kind taken so far. Call
    /// until it returns `None`: none is owed.
    ///
    /// # Errors
    /// A closed connection or a full queue. The ack is then still owed.
    pub fn enqueue_pointer_ack(
        &mut self,
        transaction: TransactionId,
    ) -> Result<Option<Admission>, Error> {
        let units = self.wire.encode_pointer_ack(transaction)?;
        self.admit_pointer(units)
    }

    /// Queue the `ActionAck` of a held action. `None` when it is not held: it
    /// was answered or cancelled, and gets no ack.
    ///
    /// # Errors
    /// A closed connection or a full queue. The action is then still held.
    pub fn enqueue_pointer_answer(
        &mut self,
        transaction: TransactionId,
        event_id: u64,
        disposition: u16,
    ) -> Result<Option<Admission>, Error> {
        let units = self
            .wire
            .encode_pointer_answer(transaction, event_id, disposition)?;
        self.admit_pointer(units)
    }

    fn admit_pointer(&mut self, units: Vec<Vec<u8>>) -> Result<Option<Admission>, Error> {
        if units.is_empty() {
            return Ok(None);
        }
        self.admit_units(units, true).map(Some)
    }

    pub(crate) fn enqueue_targets(
        &mut self,
        commit: &ShellFrameCommit,
        targets: &[(ContentTarget, u32)],
    ) -> Result<Admission, Error> {
        let units = self.wire.encode_targets(commit, targets)?;
        self.admit_units(units, false)
    }
}
