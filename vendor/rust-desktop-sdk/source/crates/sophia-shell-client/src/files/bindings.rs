//! Draft shell revision 22 on a live connection, as far as it goes: the
//! `OutputBindings` object is announced, fetched and delivered, allocations are
//! asked for and granted, `SP2D` is read after both, and pictures are lent and
//! shown. No Sophia host offers the revision yet, and nothing falls back to an
//! older one.
//!
//! shortcut: no input reaches the client, because `TARGET_POINTER` cannot be
//! offered. Allow it and its answers once the pointer records are joined.
use super::{FileWire, O_RDWR, QueuedKind, opening::Opening};
use crate::{
    ShellClientError as Error, ShellClientOptions, ShellConnection, Ticket, wire::Inbound,
};
use sophia_9p_client::pipeline::Reply;
use sophia_9p_records::{Fid, Tag};
use sophia_shell_protocol::{
    ShellContentRecord,
    shell_files::{ShellFileKind, ShellFileNegotiated},
    shell_r20,
    shell_r22::{
        OutputBindings, allocation,
        client::{Ask, Client, Ended, File, NotAsked, Pin, Want},
        discovery::MAX_DISCOVERY_BYTES,
        selection,
    },
};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use super::pointer::PointerInput;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use sophia_shell_protocol::{
    ContentAction, TransactionId,
    shell_files::{ShellFileHeader, ShellFrameRecord},
    shell_r20::pointer::PointerState,
    shell_r22::{discovery::TargetRole, input},
};

pub(super) use selection::REVISION;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const CLICKS_KEPT: usize = 16;

pub(super) struct Bindings {
    pub(super) max_bar_sources: u32,
    pub(super) client: Client,
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub(super) lending: super::lending::Lending,
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    streams: super::streams::Streams,
    /// The last clicks that were answered consumed and not activated, oldest first.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    clicked: Vec<ContentAction>,
    /// Of the one file that is being fetched, with the qid asked for.
    pin: Option<(u64, Pin)>,
    /// The qid of the last `OutputBindings` read.
    read: Option<u64>,
    /// `SP2D` has to be read, once more than what is under way.
    due: bool,
    pull: Pull,
}

/// `pixel-pull-v1`. It is opened for the first read and stays open.
enum Pull {
    Closed,
    Opening(Opening),
    Open(Fid),
    Reading(Fid, Tag),
}

fn file(feed: ShellFileKind) -> Option<File> {
    match feed {
        ShellFileKind::Outputs => Some(File::Outputs),
        ShellFileKind::OutputBindings => Some(File::OutputBindings),
        _ => None,
    }
}

fn refused(ended: Ended) -> Error {
    match ended {
        Ended::Malformed(error) => error.into(),
        Ended::Foreign => Error::Protocol("files or targets from another grant"),
        Ended::WentBack => Error::Protocol("outputs or bindings went back"),
        Ended::Contradicts => Error::Protocol("files or targets contradict"),
    }
}

pub(super) fn offered(options: &ShellClientOptions) -> bool {
    options.required_capabilities & selection::MULTI_OUTPUT_BAR != 0
}

pub(super) fn validate_offer(options: &ShellClientOptions, role: &str) -> Result<(), Error> {
    if role != "bar"
        || ![
            ShellClientOptions::panel_outputs(options.handshake_timeout),
            ShellClientOptions::panel_outputs_pointer(options.handshake_timeout),
        ]
        .contains(options)
    {
        return Err(Error::MissingCapability);
    }
    Ok(())
}

pub(super) fn validate_negotiated(
    options: &ShellClientOptions,
    reply: &ShellFileNegotiated,
) -> Result<(), Error> {
    if reply.welcome.selected_revision != REVISION {
        return Err(Error::UnsupportedRevision);
    }
    let accepted = selection::offer(options.required_capabilities & !selection::BASE)
        .is_some_and(|offer| selection::accepts(offer, reply));
    accepted.then_some(()).ok_or(Error::MissingCapability)
}

impl Bindings {
    pub(super) fn new(
        limits: &[u8],
        capabilities: u64,
    ) -> Result<(Self, shell_r20::Limits), Error> {
        let extensions = capabilities & selection::TARGET_POINTER;
        let limits = selection::Limits::decode(limits, extensions)?;
        // The pull profile numbers its one channel by the content grant.
        let channel = limits.base.base.grant.content_grant_epoch;
        let client = Client::new(&limits, channel).ok_or(Error::Protocol("bar sources"))?;
        let state = Self {
            max_bar_sources: limits.max_bar_sources.into(),
            client,
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            lending: super::lending::Lending::new(&limits, channel)
                .ok_or(Error::Protocol("resource limits"))?,
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            streams: super::streams::Streams::new(&limits),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            clicked: Vec::new(),
            pin: None,
            read: None,
            due: false,
            pull: Pull::Closed,
        };
        Ok((state, limits.base))
    }

    /// One whole `ObjectPublished` event, before anything else is done with it.
    pub(super) fn announced(&mut self, event: &[u8]) -> Result<(), Error> {
        self.client.announced(event).map_err(refused)
    }

    /// The open of `feed` is being sent, and `qid` is the one asked for.
    pub(super) fn opening(&mut self, feed: ShellFileKind, qid: u64) {
        self.pin = file(feed).map(|file| (qid, self.client.opened(file, qid)));
    }

    /// The whole file behind that open, before it is delivered. Other feeds are
    /// not judged here.
    pub(super) fn read(&mut self, feed: ShellFileKind, bytes: &[u8]) -> Result<(), Error> {
        if file(feed).is_none() {
            return Ok(());
        }
        let (qid, pin) = self.pin.take().ok_or(Error::Protocol("no open to read"))?;
        self.client.read(pin, bytes).map_err(refused)?;
        if feed == ShellFileKind::OutputBindings && self.read.replace(qid) != Some(qid) {
            self.due = true;
        }
        Ok(())
    }

    /// One whole `AllocationResult` event, before it is delivered.
    pub(super) fn answered(&mut self, event: &[u8]) -> Result<(), Error> {
        let (result, _) = self.client.answered(event).map_err(refused)?;
        if result.status == 1 {
            self.due = true;
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            self.streams.granted(&self.client, &result);
        }
        Ok(())
    }

    /// Session refused the submission of this whole record.
    pub(super) fn not_taken(&mut self, record: &[u8]) {
        if let Ok(draft) = allocation::decode_request(record)
            && let ShellContentRecord::AllocationRequest(request) = draft.value.record
        {
            self.client.refused(request.allocation_request_id);
        }
        // Every other record here begins with its transaction.
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        if let Some((head, _)) = record.split_first_chunk::<40>() {
            let transaction = u64::from_le_bytes(*head.last_chunk().unwrap_or(&[0; 8]));
            let kinds = [
                ShellFileKind::FrameStreamOpen,
                ShellFileKind::FrameStreamClose,
                ShellFileKind::FrameCommit,
                ShellFileKind::ResourceRetire,
            ];
            let of = |kind: &ShellFileKind| head[6..8] == (*kind as u16).to_le_bytes();
            if let Some(kind) = kinds.into_iter().find(of) {
                self.streams
                    .not_taken(kind, TransactionId::from_raw(transaction));
            }
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub(super) fn pull_fid(&self) -> Option<Fid> {
        match self.pull {
            Pull::Open(fid) | Pull::Reading(fid, _) => Some(fid),
            Pull::Closed | Pull::Opening(_) => None,
        }
    }

    /// One whole event about a resource.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub(super) fn resource(&mut self, event: &[u8], sequence: u64) -> Result<(), Error> {
        if let Some(returned) = self.lending.event(event, sequence)? {
            self.streams.returned(returned);
        }
        Ok(())
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub(super) fn frame(&mut self, record: &ShellFrameRecord) -> Result<(), Error> {
        if !self.streams.event(&self.lending.loans, record) {
            return Err(Error::Protocol("frame event that answers nothing"));
        }
        Ok(())
    }

    /// One input, before the state of the pointer takes it.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub(super) fn input(&self, state: &PointerState, input: &PointerInput) -> Result<(), Error> {
        if !self.lending.has_sources() {
            return Err(Error::Protocol("input before the pixel sources"));
        }
        let last = self.streams.last_candidate();
        match input {
            PointerInput::Event(event) => input::check_event(&self.client, last, state, event)?,
            PointerInput::Action(_, action) => input::check_action(&self.client, last, action)?,
        }
        Ok(())
    }

    /// The commit after this change would have to replace a popout's picture too.
    fn shows_popout(&self, want: Want) -> bool {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        if let Want::Change(id) = want
            && let Some(held) = self
                .client
                .held()
                .iter()
                .find(|held| held.allocation.id == id)
        {
            return held.role == TargetRole::Bar
                && self.streams.shows_popout(held.binding_generation);
        }
        let _ = want;
        false
    }

    /// Session still uses the one pair of destinations for popouts.
    fn popout_in_use(&self) -> bool {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        return self.lending.popout_in_use();
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        false
    }

    pub(super) fn ended(&self) -> bool {
        self.client.ended().is_some()
    }
}

impl FileWire {
    /// Any event that is received and not handled, even a part of one, may be a
    /// newer announcement. One that the caller has not consumed waits as well.
    fn up_to_date(&self) -> bool {
        let found = |bindings: &Bindings| matches!(bindings.pull, Pull::Open(_));
        self.io_interest().is_ok()
            && self.event_buf.is_empty()
            && self.retained_event.is_none()
            && self.bindings.as_ref().is_some_and(found)
    }

    /// The next record could be written at once.
    fn lane_is_free(&self) -> bool {
        self.current.is_none()
            && self.pending.is_empty()
            && self.early_submitted.is_none()
            && self.acked >= self.submitted_sequence
    }

    pub(crate) fn may_ask_for_bar(&self, binding_generation: u64) -> bool {
        let free = |bindings: &Bindings| bindings.client.may_ask_for_bar(binding_generation);
        self.up_to_date() && self.bindings.as_ref().is_some_and(free)
    }

    /// One `SP2D` read at a time.
    pub(super) fn drive_discovery(&mut self) -> Result<bool, Error> {
        let Some(bindings) = self.bindings.as_mut().filter(|bindings| bindings.due) else {
            return Ok(false);
        };
        bindings.pull = match bindings.pull {
            Pull::Closed => Pull::Opening(Opening::start(
                &mut self.pipeline,
                self.root,
                &[b"pixel-pull-v1"],
                O_RDWR,
            )?),
            Pull::Open(fid) => {
                bindings.due = false;
                let count = MAX_DISCOVERY_BYTES as u32;
                Pull::Reading(fid, self.pipeline.read(fid, 0, count)?)
            }
            Pull::Opening(_) | Pull::Reading(..) => return Ok(false),
        };
        Ok(true)
    }

    pub(super) fn on_discovery_reply(&mut self, tag: Tag, reply: &Reply) -> Result<bool, Error> {
        let Some(bindings) = &mut self.bindings else {
            return Ok(false);
        };
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        if bindings.lending.reply(tag, reply)? {
            return Ok(true);
        }
        match &mut bindings.pull {
            Pull::Opening(opening) => {
                let Some(ready) = opening.receive(&mut self.pipeline, tag, reply)? else {
                    return Ok(false);
                };
                // A record is read whole or not at all.
                if let Reply::Lopen { iounit, .. } = reply
                    && (1..MAX_DISCOVERY_BYTES as u32).contains(iounit)
                {
                    return Err(Error::Protocol("pixel-pull-v1 iounit"));
                }
                if ready {
                    bindings.pull = Pull::Open(opening.fid);
                }
            }
            Pull::Reading(fid, read) if *read == tag => {
                let Reply::Read(bytes) = reply else {
                    return Err(Error::Protocol("discovery read refused"));
                };
                bindings.client.discovered(bytes).map_err(refused)?;
                bindings.pull = Pull::Open(*fid);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Every other event belongs to a request that this connection cannot make.
    pub(super) fn check_bindings_event(&self, kind: ShellFileKind) -> Result<(), Error> {
        // Judged by the loans and the streams.
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        if matches!(
            kind,
            ShellFileKind::ResourceStatus
                | ShellFileKind::ResourceReleased
                | ShellFileKind::FrameStreamOpened
                | ShellFileKind::FrameStreamClosed
                | ShellFileKind::FrameRefused
                | ShellFileKind::FrameOutcome
                | ShellFileKind::IndicatorActivationOutcome
        ) {
            return Ok(());
        }
        if self.bindings.is_some()
            && !matches!(
                kind,
                ShellFileKind::Submitted
                    | ShellFileKind::Refused
                    | ShellFileKind::ObjectPublished
                    | ShellFileKind::AllocationResult
            )
        {
            return Err(Error::Protocol("unexpected event kind"));
        }
        Ok(())
    }

    pub(super) fn refuse_submission(&self) -> Result<(), Error> {
        if self.bindings.is_some() {
            return Err(Error::UnsupportedOnWire);
        }
        Ok(())
    }
}

impl ShellClientOptions {
    /// Exact draft revision 22 offer for a protected bar on several outputs,
    /// with no optional extension. It still gets `Action`. Use [`ShellConnection::from_attached`]:
    /// [`Connecting`](crate::Connecting) refuses it. The connection reads
    /// snapshots, lends pictures and shows them. It takes only the submissions
    /// that are made for it: [`ShellConnection::ask_for_allocation`],
    /// `open_stream`, `close_stream`, `commit_scene`, `retire_picture`,
    /// `activate_indicator`, `answer_input` and `acknowledge_pointer`.
    pub const fn panel_outputs(handshake_timeout: std::time::Duration) -> Self {
        Self {
            minimum_revision: REVISION,
            maximum_revision: REVISION,
            required_capabilities: selection::BASE,
            handshake_timeout,
        }
    }

    /// As [`Self::panel_outputs`], with hover, press, steps and drag by target.
    pub const fn panel_outputs_pointer(handshake_timeout: std::time::Duration) -> Self {
        Self {
            required_capabilities: selection::BASE | selection::TARGET_POINTER,
            ..Self::panel_outputs(handshake_timeout)
        }
    }
}

impl ShellConnection {
    /// Whether a bar could be asked for on this binding now: every event that
    /// was received is handled, the newest `Outputs` and `OutputBindings` are
    /// read and agree, `SP2D` is read after them, and the binding is Bound and
    /// has no bar, asked for or granted.
    pub fn may_ask_for_bar(&self, binding_generation: u64) -> bool {
        self.wire.may_ask_for_bar(binding_generation)
    }

    /// How many pictures the last `SP2D` allows. None while a file has to be read,
    /// or something that was received is not handled.
    pub fn pixel_targets(&self) -> Option<usize> {
        let wire = Some(&self.wire).filter(|wire| wire.up_to_date());
        let client = &wire?.bindings.as_ref()?.client;
        let record = client.record().filter(|_| client.to_read().is_none())?;
        Some(record.discovery().targets.len())
    }

    /// Asks for an allocation, for a change of one or for its end. Gives the
    /// `allocation_request_id` that the result will name, and the ticket of the
    /// submission. Without a result none of these is done.
    ///
    /// A release may wait in the queue. Anything else has to be the next record
    /// to go, because a newer file could come while it waits. Session still
    /// decides which was first, and answers a stale request with a refusal.
    ///
    /// # Errors
    /// `QueueSaturated` if files or submissions are under way: try again after
    /// more I/O. `InvalidArgument` if the allocation or binding does not allow
    /// it now. Another error for values that are never valid. None of these
    /// changes anything.
    pub fn ask_for_allocation(&mut self, ask: &Ask) -> Result<(u64, Ticket), Error> {
        let wire = &mut self.wire;
        wire.io_interest()?;
        let bindings = wire.bindings.as_ref().ok_or(Error::UnsupportedOnWire)?;
        let waits = !matches!(ask.want, Want::Release(_));
        let busy = waits && !(wire.up_to_date() && wire.lane_is_free());
        let draft = match bindings.client.draft(ask) {
            Err(NotAsked::Malformed(error)) => return Err(error.into()),
            _ if busy => return Err(Error::QueueSaturated),
            Ok(draft)
                if !(matches!(ask.want, Want::Popout(_)) && bindings.popout_in_use()
                    || bindings.shows_popout(ask.want)) =>
            {
                draft
            }
            _ => {
                return Err(Error::InvalidArgument("allocation request not allowed now"));
            }
        };
        let ShellContentRecord::AllocationRequest(request) = &draft.value.record else {
            return Err(Error::WrongDirection);
        };
        let id = request.allocation_request_id;
        let header = wire.next_header(ShellFileKind::AllocationRequest);
        let bytes = allocation::encode_request(header, &draft)?;
        wire.cancel_encoded();
        wire.staged.push(QueuedKind::Record);
        let ticket = self.admit_units(vec![bytes], true)?.first;
        let wire = &mut self.wire;
        if let Some(bindings) = &mut wire.bindings {
            bindings.client.asked(&draft);
        }
        Ok((id, ticket))
    }

    /// Opens the frame stream of the bar on this binding. What answers it, and
    /// every later event of a stream, comes from `take_frame`, where
    /// `facts_generation` holds the binding generation.
    ///
    /// # Errors
    /// `QueueSaturated` while a submission is under way. `InvalidArgument` if the
    /// binding is not Bound, has no bar, its last stream is not drained, or
    /// Session has not returned what the binding before it showed.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub fn open_stream(&mut self, binding_generation: u64) -> Result<Ticket, Error> {
        self.submit_bound(ShellFileKind::FrameStreamOpen, false, |bindings, header| {
            let (streams, client) = (&mut bindings.streams, &bindings.client);
            streams.open(header, client, binding_generation)
        })
    }

    /// Closes the stream of this binding. It may wait in the queue. A commit in
    /// flight still gets its answer.
    ///
    /// # Errors
    /// `InvalidArgument` if no stream is open there, or it is closing.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub fn close_stream(&mut self, binding_generation: u64) -> Result<Ticket, Error> {
        self.submit_bound(ShellFileKind::FrameStreamClose, true, |bindings, header| {
            bindings.streams.close(header, binding_generation)
        })
    }

    /// Shows the newest accepted picture of a bar or its popout, lets the popout
    /// go, or changes the input targets only. The picture that is replaced is
    /// retired with it.
    ///
    /// # Errors
    /// `QueueSaturated` while a submission is under way. `InvalidArgument` if the
    /// stream has no credit, there is no new picture, or what would stay is not
    /// of an allocation that is held. Another error for values that Limits or
    /// the grant do not allow.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub fn commit_scene(&mut self, scene: &super::streams::Scene) -> Result<Ticket, Error> {
        self.submit_bound(ShellFileKind::FrameCommit, false, |bindings, header| {
            let (streams, loans) = (&mut bindings.streams, &bindings.lending.loans);
            streams.commit(header, &bindings.client, loans, scene)
        })
    }

    /// Gives back an accepted picture that is not shown. It may wait in the
    /// queue. Its name is free after the `ResourceReleased`.
    ///
    /// # Errors
    /// `InvalidArgument` if the picture is shown, in flight or not held.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub fn retire_picture(&mut self, resource_id: u64) -> Result<Ticket, Error> {
        self.submit_bound(ShellFileKind::ResourceRetire, true, |bindings, header| {
            bindings
                .streams
                .retire(header, &bindings.lending.loans, resource_id)
        })
    }

    /// Answers an `Action` that `take_pointer` gave: 1 consumed, 2 stale. None if
    /// it is not held, because it was answered or cancelled. Then nothing is
    /// sent. The answer may wait in the queue, and goes in its order.
    ///
    /// # Errors
    /// A closed connection, a full queue or another disposition. The action is
    /// then still held. A submit that Session refuses ends the connection.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub fn answer_input(
        &mut self,
        event_id: u64,
        disposition: u16,
    ) -> Result<Option<Ticket>, Error> {
        if !(1..=2).contains(&disposition) {
            return Err(Error::InvalidArgument("disposition"));
        }
        // On a copy: it is held until the answer is queued.
        let action = self.pointer_state().cloned();
        let action = action.and_then(|mut state| state.answer(event_id));
        let ticket = self.submit_input(|wire, transaction| {
            wire.encode_pointer_answer(transaction, event_id, disposition)
        })?;
        if let (Some(_), Some(action), Some(bindings)) = (ticket, action, &mut self.wire.bindings)
            && (action.kind, disposition) == (1, 1)
        {
            if bindings.clicked.len() == CLICKS_KEPT {
                bindings.clicked.remove(0);
            }
            bindings.clicked.push(action);
        }
        Ok(ticket)
    }

    /// Asks the window manager for the action of the indicator that was clicked.
    /// First say with [`Self::answer_input`] that the `Action` is consumed.
    /// `snapshot_generation` names the set that [`Self::take_indicators`] gave.
    /// None, and nothing is sent, if `event_id` is not one of the last 16 clicks
    /// answered so, or was activated already. Session judges the deadline and
    /// the set. [`Self::take_indicator_activation_outcome`] tells, by the event.
    ///
    /// # Errors
    /// A closed connection, a full queue or generation 0. It may then be asked
    /// again.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub fn activate_indicator(
        &mut self,
        event_id: u64,
        snapshot_generation: u64,
    ) -> Result<Option<Ticket>, Error> {
        if snapshot_generation == 0 {
            return Err(Error::InvalidArgument("snapshot generation"));
        }
        let bindings = self
            .wire
            .bindings
            .as_ref()
            .ok_or(Error::UnsupportedOnWire)?;
        let mut clicked = bindings.clicked.iter();
        let Some(action) = clicked.find(|action| action.event_id == event_id).cloned() else {
            return Ok(None);
        };
        let ticket = self.submit_input(|wire, transaction| {
            wire.encode_indicator_click(transaction, &action, snapshot_generation)
        })?;
        if let Some(bindings) = &mut self.wire.bindings {
            bindings
                .clicked
                .retain(|action| action.event_id != event_id);
        }
        Ok(ticket)
    }

    /// Acknowledges every pointer record of one kind that was received. Call it
    /// until it gives none. It may wait in the queue.
    ///
    /// # Errors
    /// A closed connection or a full queue. The ack is then still owed.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub fn acknowledge_pointer(&mut self) -> Result<Option<Ticket>, Error> {
        self.submit_input(super::FileWire::encode_pointer_ack)
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn submit_input(
        &mut self,
        encode: impl FnOnce(&mut super::FileWire, TransactionId) -> Result<Vec<Vec<u8>>, Error>,
    ) -> Result<Option<Ticket>, Error> {
        let wire = &mut self.wire;
        wire.io_interest()?;
        let bindings = wire.bindings.as_ref().ok_or(Error::UnsupportedOnWire)?;
        let transaction = bindings
            .streams
            .next_transaction()
            .ok_or(Error::QueueSaturated)?;
        let units = encode(wire, transaction)?;
        if units.is_empty() {
            return Ok(None);
        }
        let ticket = self.admit_units(units, true)?.first;
        if let Some(bindings) = &mut self.wire.bindings {
            bindings.streams.transaction_sent(transaction);
        }
        Ok(Some(ticket))
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn submit_bound(
        &mut self,
        kind: ShellFileKind,
        may_wait: bool,
        make: impl FnOnce(&mut Bindings, ShellFileHeader) -> Result<Vec<u8>, NotAsked>,
    ) -> Result<Ticket, Error> {
        let wire = &mut self.wire;
        wire.io_interest()?;
        if wire.bindings.is_some() && !may_wait && !wire.lane_is_free() {
            return Err(Error::QueueSaturated);
        }
        let header = wire.next_header(kind);
        let bindings = wire.bindings.as_mut().ok_or(Error::UnsupportedOnWire)?;
        let bytes = make(bindings, header).map_err(|error| match error {
            NotAsked::NotNow => Error::InvalidArgument("frame request not allowed now"),
            NotAsked::Malformed(error) => error.into(),
        })?;
        wire.cancel_encoded();
        wire.staged.push(QueuedKind::Record);
        let admission = self.admit_units(vec![bytes.clone()], true);
        if admission.is_err()
            && let Some(bindings) = &mut self.wire.bindings
        {
            bindings.not_taken(&bytes);
        }
        Ok(admission?.first)
    }

    /// The newest `OutputBindings` not taken yet, without socket I/O. It may
    /// name other facts than the last `Outputs` taken: compare
    /// `facts_generation` before using the two together.
    ///
    /// # Errors
    /// `PeerClosed` once the connection has ended and nothing is buffered.
    pub fn take_output_bindings(&mut self) -> Result<Option<OutputBindings>, Error> {
        let at = self
            .inbox
            .iter()
            .position(|item| matches!(item, Inbound::OutputBindings(_)));
        match at.and_then(|index| self.inbox.remove(index)) {
            Some(Inbound::OutputBindings(value)) => Ok(Some(value)),
            _ if self.wire.peer_closed() => Err(Error::PeerClosed),
            _ => Ok(None),
        }
    }
}
