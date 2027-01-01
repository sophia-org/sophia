//! Inbound event dispatch: turning one whole `events` record into the same
//! typed `Inbound` the socket wire produces, and fetching the snapshot object
//! an `ObjectPublished` announces.
//!
//! Acknowledgement never passes an announcement whose object has not been
//! fetched and verified. Each feed keeps a hold at the earliest such
//! announcement's bound until its newest announcement is fetched: an older
//! announcement already superseded in the buffered events is not fetched at
//! all (opening pins the current object, which would not match it), and a
//! fetched object whose qid differs from its announcement is newer still, so
//! the hold stays until that newer announcement is handled. Events are
//! handled strictly in order; a fetch in flight holds later events back.
use std::collections::VecDeque;

use sophia_9p_client::pipeline::Reply;
use sophia_9p_records::{Errno, Tag};
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::{
    SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG, SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE,
    SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION, SOPHIA_SHELL_CAPABILITY_PERSISTENT_CATALOG,
    SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS, ShellCatalogActionRecord, ShellContentRecord,
    TransactionId,
};

use super::{FEEDS, FetchPhase, FileWire, MAX_FETCH_RESTARTS, O_RDONLY, ObjectFetch, feed_index};
use crate::ShellClientError;
use crate::wire::Inbound;

/// The largest event record the journal can hold, and so the most event
/// bytes the client ever buffers.
pub(super) const MAX_EVENT_BYTES: usize = SHELL_FILE_MAX_JOURNAL_BYTES as usize;

/// One decoded event, before it is applied.
pub(super) enum Event {
    Submitted(u64, u16),
    Published(ShellFileObjectPublished, usize),
    ResourceStatus(sophia_shell_protocol::ContentResourceId, u16, u16, Inbound),
    Image(sophia_image_producer::ImageEvent),
    #[cfg(feature = "experimental-panel-sheet")]
    Sheet(super::sheet::Notice),
    #[cfg(feature = "experimental-panel-transfer")]
    Transfer(super::transfer::Event),
    Inbound(Inbound),
}

/// The whole record at the front of `bytes`, if one is complete.
fn complete_record(bytes: &[u8]) -> Option<usize> {
    #[cfg(feature = "experimental-panel-sheet")]
    if super::sheet::prefix(bytes) {
        return (bytes.len() >= super::sheet::RECORD).then_some(super::sheet::RECORD);
    }
    #[cfg(feature = "experimental-panel-transfer")]
    if super::transfer::prefix(bytes) {
        return (bytes.len() >= 96 && bytes[4..8] == 96u32.to_le_bytes()).then_some(96);
    }
    let size = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    (size >= SHELL_FILE_HEADER_BYTES && bytes.len() >= size).then_some(size)
}

/// Refuses a record length no event can have, so a malformed length can
/// never leave bytes accumulating behind it.
impl FileWire {
    fn check_record_length(&self, bytes: &[u8]) -> Result<(), ShellClientError> {
        #[cfg(feature = "experimental-panel-sheet")]
        if super::sheet::prefix(bytes) {
            if self.sheet.is_none()
                || bytes
                    .get(4..8)
                    .is_some_and(|n| n != (super::sheet::RECORD as u32).to_le_bytes())
            {
                return Err(ShellClientError::Protocol("unexpected sheet record"));
            }
            return Ok(());
        }
        #[cfg(feature = "experimental-panel-transfer")]
        if self.trial.is_some() && super::transfer::prefix(bytes) {
            if bytes.get(4..8).is_some_and(|x| x != 96u32.to_le_bytes()) {
                return Err(ShellClientError::Protocol("private event length"));
            }
            return Ok(());
        }
        let Some(prefix) = bytes.get(..4) else {
            return Ok(());
        };
        let size = u32::from_le_bytes(prefix.try_into().unwrap()) as usize;
        if !(SHELL_FILE_HEADER_BYTES..=MAX_EVENT_BYTES).contains(&size) {
            return Err(ShellClientError::Protocol("event record length"));
        }
        Ok(())
    }

    pub(crate) fn set_automatic_event_delivery(
        &mut self,
        enabled: bool,
    ) -> Result<(), ShellClientError> {
        self.io_interest()?;
        if enabled && self.retained_event.is_some() && !self.retained_event_consumed {
            return Err(ShellClientError::InvalidArgument(
                "journal head is retained",
            ));
        }
        self.automatic_events = enabled;
        self.service_pending = true;
        Ok(())
    }

    pub(crate) fn journal_event(&self) -> Option<crate::JournalEvent<'_>> {
        use crate::JournalRecord;
        if self.retained_event_consumed {
            return None;
        }
        let (sequence, event) = self.retained_event.as_ref()?;
        let record = match event {
            Event::Published(value, _) => JournalRecord::ObjectPublished(value),
            Event::Inbound(value) | Event::ResourceStatus(_, _, _, value) => match value {
                Inbound::Content(tx, value) => JournalRecord::Content(*tx, value),
                Inbound::Frame(value) => JournalRecord::Frame(value),
                Inbound::Native(value) => JournalRecord::Native(value),
                Inbound::Descriptor(value) => JournalRecord::Descriptor(value),
                Inbound::IndicatorOutcome(tx, value) => JournalRecord::IndicatorOutcome(*tx, value),
                Inbound::CatalogOutcome(tx, value) => JournalRecord::CatalogOutcome(*tx, value),
                Inbound::WheelSteps(tx, value) => JournalRecord::WheelSteps(*tx, value),
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "experimental-target-pointer"
                ))]
                Inbound::Pointer(value) => JournalRecord::Pointer(value),
                _ => unreachable!("snapshot values are not journal events"),
            },
            #[cfg(feature = "experimental-panel-transfer")]
            Event::Transfer(_) => unreachable!("private transfer is SDK-owned"),
            #[cfg(feature = "experimental-panel-sheet")]
            Event::Sheet(_) => unreachable!("sheet custody is SDK-owned"),
            Event::Submitted(..) | Event::Image(_) => unreachable!("custody events are SDK-owned"),
        };
        Some(crate::JournalEvent {
            sequence: *sequence,
            record,
        })
    }

    pub(crate) fn consume_journal_event(&mut self) -> Result<bool, ShellClientError> {
        self.io_interest()?;
        if self.retained_event.is_none() || self.retained_event_consumed {
            return Ok(false);
        }
        self.retained_event_consumed = true;
        self.service_pending = true;
        Ok(true)
    }

    pub(crate) fn snapshot_failure(&self) -> Option<&crate::SnapshotFetchFailure> {
        self.snapshot_failure.as_ref()
    }

    pub(crate) fn take_snapshot_failure(&mut self) -> Option<crate::SnapshotFetchFailure> {
        let failure = self.snapshot_failure.take();
        if failure.is_some() {
            self.service_pending = true;
        }
        failure
    }

    pub(crate) fn set_automatic_snapshot_fetch(
        &mut self,
        enabled: bool,
    ) -> Result<(), ShellClientError> {
        self.io_interest()?;
        self.automatic_objects = enabled;
        self.service_pending = true;
        Ok(())
    }
    pub(crate) fn pending_snapshot(&self) -> Option<ShellFileObjectPublished> {
        if self.fatal.is_some() || self.peer_closed {
            return None;
        }
        self.pending_objects.iter().flatten().copied().next()
    }
    pub(crate) fn pending_snapshots(&self) -> impl Iterator<Item = ShellFileObjectPublished> + '_ {
        self.pending_objects
            .iter()
            .flatten()
            .copied()
            .filter(|_| self.fatal.is_none() && !self.peer_closed)
    }
    pub(crate) fn request_snapshot(
        &mut self,
        request: ShellFileObjectPublished,
    ) -> Result<bool, ShellClientError> {
        self.io_interest()?;
        if !self.pending_objects.contains(&Some(request)) {
            return Err(ShellClientError::InvalidArgument("snapshot is not pending"));
        }
        self.prefetch_snapshot(request)
    }
    pub(crate) fn prefetch_snapshot(
        &mut self,
        request: ShellFileObjectPublished,
    ) -> Result<bool, ShellClientError> {
        self.io_interest()?;
        if self.snapshot_failure.is_some() {
            return Err(ShellClientError::QueueSaturated);
        }
        if !self.feed_disclosed(request.object) || request.generation == 0 || request.qid == 0 {
            return Err(ShellClientError::InvalidArgument(
                "invalid snapshot identity or capability",
            ));
        }
        if let Some(fetch) = &self.object_fetch {
            if (fetch.feed, fetch.generation, fetch.qid)
                == (request.object, request.generation, request.qid)
            {
                return Ok(false);
            }
            return Err(ShellClientError::QueueSaturated);
        }
        self.object_fetch = Some(ObjectFetch {
            feed: request.object,
            generation: request.generation,
            qid: request.qid,
            phase: FetchPhase::NotStarted,
            buf: Vec::new(),
            restarts: 0,
            caller_requested: true,
        });
        let index = feed_index(request.object).expect("disclosed feed");
        if self.pending_objects[index] == Some(request) {
            self.attempted_objects[index] = true;
        }
        self.service_pending = true;
        Ok(true)
    }
    /// The ack bound: every handled event, but never past a held
    /// announcement.
    pub(super) fn ack_limit(&self) -> u64 {
        self.holds
            .iter()
            .flatten()
            .fold(self.ack_ready, |limit, hold| limit.min(*hold))
    }

    /// Parses and dispatches one whole event out of the buffered `events`
    /// bytes, if a complete record is present and (for one that becomes an
    /// `Inbound`) the inbox has room. Events are processed strictly in
    /// arrival order: while an object fetch is in flight, later buffered
    /// events wait, preserving the socket wire's own ordering.
    pub(super) fn process_buffered_event(
        &mut self,
        inbox: &mut VecDeque<Inbound>,
    ) -> Result<bool, ShellClientError> {
        if self.retained_event_consumed {
            let (sequence, event) = self.retained_event.take().expect("consumed head");
            self.retained_event_consumed = false;
            self.apply_event(sequence, event, inbox, false)?;
            self.progress += 1;
            return Ok(true);
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if self.pull.is_some() && self.event_buf.starts_with(b"SP1") {
            return self.panel_notice();
        }
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-output-bindings"
        ))]
        if self.bindings.is_some() && self.event_buf.starts_with(b"SP1") {
            return self.loan_event().inspect_err(|_| self.event_fault = true);
        }
        if let Err(error) = self.check_record_length(&self.event_buf) {
            self.event_fault = true;
            return Err(error);
        }
        if self.object_fetch.is_some() || self.retained_event.is_some() {
            return Ok(false);
        }
        let Some(size) = complete_record(&self.event_buf) else {
            return Ok(false);
        };
        // D4E1 ring records have no shell envelope to pre-decode; they
        // are consumed by the image adapter like other image events.
        let ring_record = self.image_enabled && self.event_buf.get(4..8) == Some(b"D4E1");
        #[cfg(feature = "experimental-panel-transfer")]
        let ring_record = ring_record || super::transfer::prefix(&self.event_buf);
        #[cfg(feature = "experimental-panel-sheet")]
        let ring_record = ring_record || super::sheet::prefix(&self.event_buf);
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-target-pointer"
        ))]
        let pointer = self.pointer.is_some() && super::pointer::owns(&self.event_buf[..size]);
        #[cfg(not(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-target-pointer"
        )))]
        let pointer = false;
        let header = if ring_record || pointer {
            None
        } else if self.extended_kinds() {
            Some(
                decode_shell_file_record_at_revision(
                    &self.event_buf[..size],
                    ShellFileClass::Event,
                    self.revision,
                )?
                .header,
            )
        } else {
            Some(decode_shell_file_record(&self.event_buf[..size], ShellFileClass::Event)?.header)
        };
        let needs_inbox_room = pointer
            || header.is_some_and(|header| {
                !matches!(
                    header.kind,
                    ShellFileKind::Submitted
                        | ShellFileKind::ObjectPublished
                        | ShellFileKind::ChannelReady
                        | ShellFileKind::ChannelClosed
                        | ShellFileKind::ImageAdmitted
                        | ShellFileKind::SourceReleased
                )
            });
        if needs_inbox_room && inbox.len() >= crate::MAX_QUEUED_FRAMES {
            return Ok(false);
        }
        let record: Vec<u8> = self.event_buf.drain(..size).collect();
        if let Err(error) = self.handle_event(record, inbox) {
            self.event_fault = true;
            return Err(error);
        }
        self.progress += 1;
        Ok(true)
    }

    /// The connection is over while an object fetch holds later events back:
    /// look past it only to observe custody. Each buffered record gets the
    /// same length, epoch and rising-sequence checks as ever, and the walk
    /// stops at the first that fails; nothing else is delivered.
    pub(super) fn observe_custody_after_close(&mut self) {
        if self.event_fault {
            return;
        }
        for (submission, kind) in self.buffered_submissions() {
            if self.on_submitted(submission, kind).is_err() {
                return;
            }
        }
    }

    /// Whether the negotiated capabilities disclose `feed` at all.
    fn feed_disclosed(&self, feed: ShellFileKind) -> bool {
        if matches!(
            feed,
            ShellFileKind::Descriptors | ShellFileKind::Tabs | ShellFileKind::Shortcuts
        ) {
            return self.require_descriptor_kind(feed).is_ok();
        }
        #[cfg(feature = "experimental-output-bindings")]
        if feed == ShellFileKind::OutputBindings {
            return self.bindings.is_some();
        }
        let needed = match feed {
            ShellFileKind::Outputs => SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE,
            // Descriptor and launcher catalogs omit the r8 identity extension.
            ShellFileKind::Catalog if self.descriptor || self.native_launcher => {
                SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG
            }
            ShellFileKind::Catalog => SOPHIA_SHELL_CAPABILITY_PERSISTENT_CATALOG,
            ShellFileKind::Indicators => SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS,
            ShellFileKind::FocusedLabels if self.revision == 10 => {
                sophia_shell_protocol::SOPHIA_SHELL_CAPABILITY_FOCUSED_LABEL
            }
            _ => return false,
        };
        self.capabilities & needed != 0
    }

    /// A bar granted the workspace wheel; no other session has it.
    pub(super) fn workspace_wheel(&self) -> bool {
        self.revision == 10
            && self.capabilities & sophia_shell_protocol::SOPHIA_SHELL_CAPABILITY_WORKSPACE_WHEEL
                != 0
    }

    /// Whether this session's records use kinds newer than revision 8.
    pub(super) fn extended_kinds(&self) -> bool {
        self.image_enabled || self.revision == SHELL_FRAME_REVISION || self.workspace_wheel()
    }

    // The two private profiles carry indicator-era shell metadata. Only
    // their exact hellos select it. Their own journal records bypass the codec.
    fn metadata_revision(&self) -> u16 {
        match (self.revision, self.capabilities) {
            #[cfg(feature = "experimental-panel-sheet")]
            (crate::panel_sheet::REVISION, crate::panel_sheet::SELECTED) => {
                sophia_shell_protocol::SOPHIA_SHELL_INDICATOR_REVISION
            }
            #[cfg(feature = "experimental-panel-transfer")]
            (crate::panel_trial::REVISION, crate::panel_trial::SELECTED) => {
                sophia_shell_protocol::SOPHIA_SHELL_INDICATOR_REVISION
            }
            (revision, _) => revision,
        }
    }

    /// The revision whose snapshot kinds this connection may be told of.
    fn object_revision(&self) -> u16 {
        #[cfg(feature = "experimental-output-bindings")]
        if self.bindings.is_some() {
            return super::bindings::REVISION;
        }
        self.metadata_revision()
    }

    /// Whether a later same-feed announcement is already buffered.
    fn superseded(&self, feed: ShellFileKind) -> bool {
        let mut rest = &self.event_buf[..];
        while let Some(size) = complete_record(rest) {
            let record = &rest[..size];
            if let Ok(parsed) = decode_shell_file_record(record, ShellFileClass::Event)
                && parsed.header.kind == ShellFileKind::ObjectPublished
                && let Ok(published) =
                    decode_shell_file_object_published_at_revision(record, self.object_revision())
                && published.object == feed
            {
                return true;
            }
            rest = &rest[size..];
        }
        false
    }

    /// Decodes one whole event completely: envelope, attach epoch, kind,
    /// typed body, and for an announcement that its feed is disclosed. Both
    /// normal intake and the close scan use it, so neither accepts what the
    /// other would refuse. It changes nothing.
    fn decode_event(&self, record: &[u8]) -> Result<(u64, Event), ShellClientError> {
        #[cfg(feature = "experimental-panel-sheet")]
        if super::sheet::prefix(record) {
            let sheet = self
                .sheet
                .as_ref()
                .ok_or(ShellClientError::MissingCapability)?;
            let (seq, notice) = sheet.event(record)?;
            return Ok((seq, Event::Sheet(notice)));
        }
        #[cfg(feature = "experimental-panel-transfer")]
        if super::transfer::prefix(record) {
            let channel = self
                .trial
                .as_ref()
                .ok_or(ShellClientError::Protocol("unexpected trial event"))?;
            let (seq, e) = channel.event(record)?;
            return Ok((seq, Event::Transfer(e)));
        }
        // D4E1 owned-ring records share the journal sequence but are not
        // shell envelopes: dispatch their magic before envelope decoding
        // (shell revision 10 with the owned-ring capability only).
        if self.image_enabled && record.get(4..8) == Some(b"D4E1") {
            use sophia_image_producer::ImageEvent;
            use sophia_shell_protocol::shell_files::RingEvent;
            let event = RingEvent::decode(record)
                .map_err(|_| ShellClientError::Protocol("owned ring event"))?;
            if event.identity.connection_epoch != self.epoch {
                return Err(ShellClientError::Protocol(
                    "owned ring event from another connection epoch",
                ));
            }
            return Ok((event.sequence, Event::Image(ImageEvent::Ring(event))));
        }
        if self.image_enabled
            && let Ok(parsed) =
                decode_shell_file_record_at_revision(record, ShellFileClass::Event, self.revision)
            && matches!(
                parsed.header.kind,
                ShellFileKind::ChannelReady
                    | ShellFileKind::ChannelClosed
                    | ShellFileKind::ImageAdmitted
                    | ShellFileKind::SourceReleased
            )
        {
            use sophia_image_producer::{ImageClosedReason, ImageEvent, ProducerMetadata};
            use sophia_shell_protocol::shell_files::{
                ShellChannelClosedReason, ShellChannelReady, ShellImageMetadata,
                ShellSourceReleased,
            };
            let convert = |m: ShellImageMetadata| ProducerMetadata {
                offer_id: m.offer_id,
                resource: m.resource,
                resource_generation: m.resource_generation,
                admission_epoch: m.admission_epoch,
                output_id: m.output_id,
                allocation_id: m.allocation_id,
                topology_generation: m.topology_generation,
                source_kind: m.source_kind,
                source_format: m.source_format,
                width: m.width,
                height: m.height,
                stride: m.stride,
                plane_count: m.plane_count,
                descriptor_count: m.descriptor_count,
                declared_bytes: m.declared_bytes,
                modifier: m.modifier,
            };
            let image = match parsed.header.kind {
                ShellFileKind::ChannelReady => {
                    let value = ShellChannelReady::decode(parsed.body)
                        .map_err(|_| ShellClientError::Protocol("image event body"))?;
                    ImageEvent::ChannelReady {
                        channel_generation: value.channel_generation,
                        granted_source_kinds: value.granted_source_kinds,
                    }
                }
                ShellFileKind::ChannelClosed => {
                    let value =
                        sophia_shell_protocol::shell_files::ShellChannelClosed::decode(parsed.body)
                            .map_err(|_| ShellClientError::Protocol("image event body"))?;
                    ImageEvent::ChannelClosed {
                        channel_generation: value.channel_generation,
                        reason: match value.reason {
                            ShellChannelClosedReason::PeerDisconnect => {
                                ImageClosedReason::PeerDisconnect
                            }
                            ShellChannelClosedReason::ProtocolFault => {
                                ImageClosedReason::ProtocolFault
                            }
                            ShellChannelClosedReason::HelloTimeout => {
                                ImageClosedReason::HelloTimeout
                            }
                            ShellChannelClosedReason::GrantRevoked => {
                                ImageClosedReason::GrantRevoked
                            }
                        },
                    }
                }
                ShellFileKind::ImageAdmitted => {
                    let value = ShellImageMetadata::decode(parsed.body)
                        .map_err(|_| ShellClientError::Protocol("image event body"))?;
                    ImageEvent::ImageAdmitted {
                        metadata: convert(value),
                    }
                }
                ShellFileKind::SourceReleased => {
                    let value = ShellSourceReleased::decode(parsed.body)
                        .map_err(|_| ShellClientError::Protocol("image event body"))?;
                    ImageEvent::SourceReleased {
                        offer_id: value.offer_id,
                        resource: value.resource,
                        resource_generation: value.resource_generation,
                        disposition: value.disposition as u32,
                    }
                }
                _ => return Err(ShellClientError::Protocol("unexpected event kind")),
            };
            if parsed.header.connection_epoch != self.epoch {
                return Err(ShellClientError::Protocol(
                    "event from another connection epoch",
                ));
            }
            return Ok((parsed.header.sequence, Event::Image(image)));
        }
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-target-pointer"
        ))]
        if let Some(found) = self.decode_pointer_event(record)? {
            return Ok(found);
        }
        let revision = self.metadata_revision();
        let header =
            decode_shell_file_record_at_revision(record, ShellFileClass::Event, revision)?.header;
        #[cfg(feature = "experimental-output-bindings")]
        self.check_bindings_event(header.kind)?;
        if matches!(
            header.kind,
            ShellFileKind::FrameStreamOpened
                | ShellFileKind::FrameStreamClosed
                | ShellFileKind::FrameRefused
                | ShellFileKind::FrameOutcome
        ) {
            return self.decode_frame_event(header, record);
        }
        if header.connection_epoch != self.epoch {
            return Err(ShellClientError::Protocol(
                "event from another connection epoch",
            ));
        }
        if self.descriptor {
            if matches!(
                header.kind,
                ShellFileKind::AllocationResult
                    | ShellFileKind::ResourceStatus
                    | ShellFileKind::ResourceReleased
                    | ShellFileKind::CandidateOutcome
                    | ShellFileKind::FramePermit
                    | ShellFileKind::Action
            ) && self.capabilities & SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE == 0
            {
                return Err(ShellClientError::MissingCapability);
            }
            if header.kind == ShellFileKind::CatalogActivationOutcome
                || (header.kind == ShellFileKind::IndicatorActivationOutcome
                    && self.capabilities & SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION == 0)
            {
                return Err(ShellClientError::MissingCapability);
            }
        }
        let event = match header.kind {
            ShellFileKind::CatalogActivationOutcome | ShellFileKind::IndicatorActivationOutcome
                if self.capabilities == crate::ShellClientOptions::EDGE_CAPABILITIES =>
            {
                return Err(ShellClientError::MissingCapability);
            }
            ShellFileKind::Submitted => {
                let value = if self.extended_kinds() {
                    sophia_shell_protocol::shell_files::decode_shell_file_submitted_at_revision(
                        record,
                        self.revision,
                    )?
                } else {
                    decode_shell_file_submitted(record)?
                };
                Event::Submitted(value.submission_id, value.candidate_kind as u16)
            }
            ShellFileKind::ObjectPublished => {
                let published =
                    decode_shell_file_object_published_at_revision(record, self.object_revision())?;
                let index = feed_index(published.object)
                    .filter(|_| self.feed_disclosed(published.object))
                    .ok_or(ShellClientError::Protocol("announced object kind"))?;
                Event::Published(published, index)
            }
            ShellFileKind::Refused => Event::Inbound(Inbound::Content(
                TransactionId::INVALID,
                ShellContentRecord::AdmissionRefused(decode_shell_file_refused(record)?),
            )),
            ShellFileKind::AllocationResult => {
                #[cfg(feature = "experimental-output-bindings")]
                let value = if self.bindings.is_some() {
                    sophia_shell_protocol::shell_r22::allocation::decode_result(record)?.value
                } else {
                    decode_shell_file_allocation_result(record)?
                };
                #[cfg(not(feature = "experimental-output-bindings"))]
                let value = decode_shell_file_allocation_result(record)?;
                Event::Inbound(Inbound::Content(value.transaction, value.record))
            }
            ShellFileKind::ResourceStatus => {
                let value = decode_shell_file_resource_status(record)?;
                let ShellContentRecord::ResourceStatus(status) = &value.record else {
                    return Err(ShellClientError::Protocol("resource status shape"));
                };
                Event::ResourceStatus(
                    status.resource,
                    status.status,
                    status.reason,
                    Inbound::Content(value.transaction, value.record),
                )
            }
            ShellFileKind::ResourceReleased => {
                let value = decode_shell_file_resource_released(record)?;
                Event::Inbound(Inbound::Content(value.transaction, value.record))
            }
            ShellFileKind::CandidateOutcome
            | ShellFileKind::FramePermit
            | ShellFileKind::Action => {
                let value = decode_shell_file_transaction(record, header.kind)?;
                Event::Inbound(Inbound::Content(value.transaction, value.record))
            }
            ShellFileKind::CatalogActivationOutcome => {
                let value = decode_shell_file_catalog_action(record, header.kind)?;
                let ShellCatalogActionRecord::ActivationOutcome(outcome) = value.record else {
                    return Err(ShellClientError::Protocol("catalog outcome shape"));
                };
                Event::Inbound(Inbound::CatalogOutcome(value.transaction, outcome))
            }
            ShellFileKind::IndicatorActivationOutcome => {
                let value = decode_shell_file_indicator_activation_outcome(record)?;
                Event::Inbound(Inbound::IndicatorOutcome(value.transaction, value.outcome))
            }
            ShellFileKind::WheelSteps => {
                if !self.workspace_wheel() {
                    return Err(ShellClientError::MissingCapability);
                }
                let value = decode_shell_file_wheel_steps(record)?;
                Event::Inbound(Inbound::WheelSteps(value.transaction, value.steps))
            }
            ShellFileKind::NativeOpening
            | ShellFileKind::NativeFocus
            | ShellFileKind::NativeFocusRevoked
            | ShellFileKind::NativeInput
            | ShellFileKind::NativeActivationOutcome
            | ShellFileKind::NativeClosed => {
                self.require_native_launcher()?;
                let value = if header.kind == ShellFileKind::NativeInput {
                    decode_shell_file_native_input(record)?
                } else {
                    decode_shell_file_native_launcher_transaction(record, header.kind)?
                };
                Event::Inbound(Inbound::Native(value))
            }
            kind if shell_file_descriptor_max_bytes(kind).is_some() => {
                self.require_descriptor_kind(kind)?;
                Event::Inbound(Inbound::Descriptor(decode_shell_file_descriptor(
                    record, kind,
                )?))
            }
            _ => return Err(ShellClientError::Protocol("unexpected event kind")),
        };
        Ok((header.sequence, event))
    }

    fn handle_event(
        &mut self,
        record: Vec<u8>,
        inbox: &mut VecDeque<Inbound>,
    ) -> Result<(), ShellClientError> {
        let (sequence, event) = self.decode_event(&record)?;
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if super::pull::selected(self.capabilities)
            && self.ack_ready.checked_add(1) != Some(sequence)
        {
            return Err(ShellClientError::Protocol("panel journal gap"));
        }
        #[cfg(feature = "experimental-output-bindings")]
        if self.bindings.is_some() && self.ack_ready.checked_add(1) != Some(sequence) {
            return Err(ShellClientError::Protocol("panel journal gap"));
        }
        if sequence <= self.ack_ready {
            return Err(ShellClientError::Protocol("event sequence did not rise"));
        }
        #[cfg(feature = "experimental-output-bindings")]
        if let Some(bindings) = &mut self.bindings {
            match &event {
                Event::Published(..) => bindings.announced(&record)?,
                Event::Inbound(Inbound::Content(_, ShellContentRecord::AllocationResult(_))) => {
                    bindings.answered(&record)?;
                }
                #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
                Event::ResourceStatus(..)
                | Event::Inbound(Inbound::Content(_, ShellContentRecord::ResourceReleased(_))) => {
                    bindings.resource(&record, sequence)?;
                }
                #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
                Event::Inbound(Inbound::Frame(frame)) => bindings.frame(frame)?,
                _ => {}
            }
        }
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-output-bindings"
        ))]
        if let Event::Inbound(Inbound::Pointer(input)) = &event {
            self.judge_input(input)?;
        }
        #[cfg(feature = "experimental-panel-sheet")]
        if let Some(sheet) = &mut self.sheet {
            match &event {
                Event::Published(p, index)
                    if p.object == ShellFileKind::Outputs
                        && self.verified_objects[*index] != Some(*p) =>
                {
                    sheet.changing_output()?
                }
                Event::Inbound(Inbound::Content(_, ShellContentRecord::AllocationResult(a))) => {
                    sheet.allocated(a)?
                }
                _ => {}
            }
        }
        #[cfg(feature = "experimental-panel-sheet")]
        if matches!(event, Event::Sheet(_)) {
            return self.apply_event(sequence, event, inbox, true);
        }
        #[cfg(feature = "experimental-panel-transfer")]
        if matches!(event, Event::Transfer(_)) {
            return self.apply_event(sequence, event, inbox, true);
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if self.launcher_selected()
            && self.pull.is_none()
            && matches!(event, Event::ResourceStatus(..))
        {
            return Err(ShellClientError::Protocol("status without a source"));
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if let Some(p) = &mut self.pull {
            match &event {
                Event::ResourceStatus(..) => p.status(sequence, &record)?,
                Event::Inbound(item) => p.observe(item)?,
                _ => {}
            }
        }
        if matches!(event, Event::Image(_)) {
            return self.apply_event(sequence, event, inbox, true);
        }
        if !self.automatic_events && !matches!(event, Event::Submitted(..)) {
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-target-pointer"
            ))]
            if let Event::Inbound(Inbound::Pointer(input)) = &event
                && !self.judges_input()
            {
                self.follow_pointer(input)?;
            }
            self.retained_event = Some((sequence, event));
            return Ok(());
        }
        self.apply_event(sequence, event, inbox, true)
    }

    fn apply_event(
        &mut self,
        sequence: u64,
        event: Event,
        inbox: &mut VecDeque<Inbound>,
        deliver: bool,
    ) -> Result<(), ShellClientError> {
        match event {
            Event::Submitted(submission, kind) => {
                self.on_submitted(submission, kind)?;
                self.submitted_sequence = sequence;
            }
            Event::Published(published, index) => {
                if deliver && self.native_launcher {
                    inbox.push_back(Inbound::NativePublication(published));
                }
                if self.verified_objects[index] == Some(published) {
                    self.holds[index] = None;
                    self.pending_objects[index] = None;
                } else {
                    let bound = sequence - 1;
                    let hold = self.holds[index].get_or_insert(bound);
                    *hold = (*hold).min(bound);
                    self.pending_objects[index] = Some(published);
                    self.attempted_objects[index] = false;
                }
            }
            #[cfg(feature = "experimental-panel-transfer")]
            Event::Transfer(e) => self
                .trial
                .as_mut()
                .ok_or(ShellClientError::Protocol("no trial"))?
                .apply(e)?,
            #[cfg(feature = "experimental-panel-sheet")]
            Event::Sheet(notice) => self
                .sheet
                .as_mut()
                .ok_or(ShellClientError::MissingCapability)?
                .apply(notice)?,
            Event::ResourceStatus(resource, status, reason, item) => {
                #[cfg(feature = "experimental-panel-transfer")]
                if let Some(trial) = &mut self.trial
                    && let Inbound::Content(tx, ShellContentRecord::ResourceStatus(s)) = &item
                {
                    trial.status(tx.raw(), s)?;
                }
                if self.image_enabled {
                    use sophia_image_producer::ResourceStatusKind;
                    let mapped = match status {
                        2 => Some(ResourceStatusKind::Accepted),
                        3 => Some(ResourceStatusKind::Rejected),
                        4 => Some(ResourceStatusKind::Cancelled),
                        _ => None,
                    };
                    if let Some(status) = mapped {
                        self.image_routed
                            .push_back(super::image_adapter::Routed::Status(
                                super::image_adapter::StatusRoute {
                                    transaction: match &item {
                                        Inbound::Content(tx, _) => tx.raw(),
                                        _ => 0,
                                    },
                                    resource: resource.id,
                                    generation: resource.generation,
                                    status,
                                    unavailable: status == ResourceStatusKind::Rejected
                                        && reason == 13,
                                },
                            ));
                    }
                }
                if deliver {
                    inbox.push_back(item);
                }
            }
            Event::Image(event) => {
                self.image_routed
                    .push_back(super::image_adapter::Routed::Event(event));
            }
            Event::Inbound(item) => {
                if self.image_enabled {
                    super::image_adapter::route_frame_source(&item, &mut self.image_routed);
                }
                if deliver {
                    inbox.push_back(item);
                }
            }
        }
        self.ack_ready = sequence;
        Ok(())
    }

    /// The buffered events, in order, up to the first that fails the same
    /// checks normal intake applies (full decode, attach epoch, rising
    /// sequence): every `Submitted` among them. Nothing past a failing
    /// record is looked at, and nothing is changed.
    pub(super) fn buffered_submissions(&self) -> Vec<(u64, u16)> {
        let mut submitted = Vec::new();
        let mut rest = &self.event_buf[..];
        let mut last = self.ack_ready;
        while self.check_record_length(rest).is_ok()
            && let Some(size) = complete_record(rest)
        {
            let Ok((sequence, event)) = self.decode_event(&rest[..size]) else {
                break;
            };
            if sequence <= last {
                break;
            }
            last = sequence;
            if let Event::Submitted(submission, kind) = event {
                submitted.push((submission, kind));
            }
            rest = &rest[size..];
        }
        submitted
    }

    pub(super) fn drive_object_fetch(&mut self) -> Result<bool, ShellClientError> {
        if self.object_fetch.is_none()
            && self.snapshot_failure.is_none()
            && self.automatic_objects
            && let Some(request) = self
                .pending_objects
                .iter()
                .flatten()
                .copied()
                .find(|request| {
                    !self.attempted_objects[feed_index(request.object).unwrap()]
                        && !self.superseded(request.object)
                })
        {
            self.prefetch_snapshot(request)?;
            self.object_fetch.as_mut().unwrap().caller_requested = false;
        }
        let Some(fetch) = &mut self.object_fetch else {
            return Ok(false);
        };
        if fetch.phase != FetchPhase::NotStarted {
            return Ok(false);
        }
        let name: &[u8] = match fetch.feed {
            ShellFileKind::Outputs => b"outputs",
            ShellFileKind::Catalog => b"catalog",
            ShellFileKind::Indicators => b"indicators",
            ShellFileKind::FocusedLabels => b"focused-labels",
            ShellFileKind::Descriptors => b"descriptors",
            ShellFileKind::Tabs => b"tabs",
            ShellFileKind::Shortcuts => b"shortcuts",
            #[cfg(feature = "experimental-output-bindings")]
            ShellFileKind::OutputBindings => b"output-bindings",
            _ => return Err(ShellClientError::Protocol("announced object kind")),
        };
        fetch.buf.clear();
        let (tag, fid) = self.pipeline.walk(self.root, &[name])?;
        if let Some(fetch) = &mut self.object_fetch {
            fetch.phase = FetchPhase::Walk { tag, fid };
        }
        Ok(true)
    }

    /// Restarts a fetch whose node answered `ESTALE` or `EAGAIN` (the object
    /// moved on, or is not yet current), a bounded number of times.
    fn restart_fetch(
        &mut self,
        fid: Option<sophia_9p_records::Fid>,
    ) -> Result<(), ShellClientError> {
        if let Some(fid) = fid {
            self.forget(fid)?;
        }
        let fetch = self.object_fetch.as_mut().expect("a fetch is in flight");
        if fetch.restarts == MAX_FETCH_RESTARTS {
            let fetch = self.object_fetch.take().unwrap();
            return self.record_fetch_failure(
                fetch,
                ShellClientError::Protocol("snapshot object unavailable"),
            );
        }
        fetch.restarts += 1;
        fetch.phase = FetchPhase::NotStarted;
        Ok(())
    }

    pub(super) fn on_object_fetch_reply(
        &mut self,
        tag: Tag,
        reply: &Reply,
        inbox: &mut VecDeque<Inbound>,
    ) -> Result<bool, ShellClientError> {
        let Some(fetch) = &mut self.object_fetch else {
            return Ok(false);
        };
        let (phase_tag, fid) = match fetch.phase {
            FetchPhase::Walk { tag, fid }
            | FetchPhase::Open { tag, fid }
            | FetchPhase::Read { tag, fid, .. }
            | FetchPhase::Probe { tag, fid } => (tag, fid),
            FetchPhase::NotStarted => return Ok(false),
        };
        if phase_tag != tag {
            return Ok(false);
        }
        let cap = FEEDS[feed_index(fetch.feed).expect("fetched feeds are known")].1;
        if let Reply::Error(errno) = reply
            && (*errno == Errno::ESTALE || *errno == Errno::EAGAIN)
        {
            let walked = !matches!(fetch.phase, FetchPhase::Walk { .. });
            self.restart_fetch(walked.then_some(fid))?;
            return Ok(true);
        }
        if matches!(reply, Reply::Error(_)) {
            let walked = !matches!(fetch.phase, FetchPhase::Walk { .. });
            if walked {
                self.forget(fid)?;
            }
            let fetch = self.object_fetch.take().unwrap();
            self.record_fetch_failure(
                fetch,
                ShellClientError::Protocol("snapshot object fetch refused"),
            )?;
            return Ok(true);
        }
        match (fetch.phase, reply) {
            (FetchPhase::Walk { .. }, Reply::Walk(qids)) if qids.len() == 1 => {
                #[cfg(feature = "experimental-output-bindings")]
                if let Some(bindings) = &mut self.bindings {
                    bindings.opening(fetch.feed, fetch.qid);
                }
                let open = self.pipeline.lopen(fid, O_RDONLY)?;
                self.object_fetch.as_mut().unwrap().phase = FetchPhase::Open { tag: open, fid };
            }
            (FetchPhase::Open { .. }, Reply::Lopen { qid, iounit }) => {
                if qid.path != fetch.qid {
                    // Opening pinned a newer object than this announcement:
                    // deliver nothing and keep the hold until the newer
                    // announcement is handled.
                    self.forget(fid)?;
                    let fetch = self.object_fetch.take().unwrap();
                    if fetch.caller_requested {
                        self.record_fetch_failure(
                            fetch,
                            ShellClientError::Protocol("snapshot object Qid differs from request"),
                        )?;
                    }
                    return Ok(true);
                }
                let count = if *iounit == 0 { u32::MAX } else { *iounit };
                let read = self.pipeline.read(fid, 0, count)?;
                self.object_fetch.as_mut().unwrap().phase = FetchPhase::Read {
                    tag: read,
                    fid,
                    count,
                };
            }
            (FetchPhase::Read { count, .. }, Reply::Read(data)) => {
                if data.is_empty() {
                    return self.finish_fetch(fid, inbox).map(|()| true);
                }
                if fetch.buf.len() + data.len() > cap {
                    self.forget(fid)?;
                    let fetch = self.object_fetch.take().unwrap();
                    self.record_fetch_failure(
                        fetch,
                        ShellClientError::Protocol("snapshot object over its cap"),
                    )?;
                    return Ok(true);
                }
                // Exact growth: capacity never passes the cap.
                fetch
                    .buf
                    .try_reserve_exact(data.len())
                    .map_err(|_| ShellClientError::Protocol("snapshot object allocation"))?;
                if fetch.buf.capacity() > cap {
                    return Err(ShellClientError::Protocol("snapshot object allocation"));
                }
                fetch.buf.extend_from_slice(data);
                let offset = fetch.buf.len() as u64;
                let phase = if fetch.buf.len() == cap {
                    // Exactly the cap: the next read must find the end.
                    FetchPhase::Probe {
                        tag: self.pipeline.read(fid, offset, 1)?,
                        fid,
                    }
                } else {
                    FetchPhase::Read {
                        tag: self.pipeline.read(fid, offset, count)?,
                        fid,
                        count,
                    }
                };
                self.object_fetch.as_mut().unwrap().phase = phase;
            }
            (FetchPhase::Probe { .. }, Reply::Read(data)) if data.is_empty() => {
                self.finish_fetch(fid, inbox)?;
            }
            (FetchPhase::Probe { .. }, Reply::Read(_)) => {
                self.forget(fid)?;
                let fetch = self.object_fetch.take().unwrap();
                self.record_fetch_failure(
                    fetch,
                    ShellClientError::Protocol("snapshot object over its cap"),
                )?;
            }
            _ => return Err(ShellClientError::Protocol("snapshot object fetch refused")),
        }
        Ok(true)
    }

    /// The whole object is held and the node reported its end: decode it,
    /// require the announced generation, deliver it in place of any older
    /// undelivered one of its feed, and release the feed's hold.
    fn finish_fetch(
        &mut self,
        fid: sophia_9p_records::Fid,
        inbox: &mut VecDeque<Inbound>,
    ) -> Result<(), ShellClientError> {
        self.forget(fid)?;
        let fetch = self.object_fetch.take().expect("a fetch is in flight");
        let result = self.decode_fetch(&fetch, inbox);
        if let Err(error) = result {
            // What the state refused has ended it, whoever asked for the file.
            #[cfg(feature = "experimental-output-bindings")]
            if self.bindings.as_ref().is_some_and(|b| b.ended()) {
                return Err(error);
            }
            return self.record_fetch_failure(fetch, error);
        }
        Ok(())
    }

    fn record_fetch_failure(
        &mut self,
        fetch: ObjectFetch,
        error: ShellClientError,
    ) -> Result<(), ShellClientError> {
        if !fetch.caller_requested {
            return Err(error);
        }
        self.snapshot_failure = Some(crate::SnapshotFetchFailure {
            request: ShellFileObjectPublished {
                object: fetch.feed,
                generation: fetch.generation,
                qid: fetch.qid,
            },
            error,
        });
        Ok(())
    }

    fn decode_fetch(
        &mut self,
        fetch: &ObjectFetch,
        inbox: &mut VecDeque<Inbound>,
    ) -> Result<(), ShellClientError> {
        // Drop the older undelivered object of this feed before decoding, so
        // the peak is one decoded object, not two.
        match fetch.feed {
            ShellFileKind::Catalog => {
                inbox.retain(|queued| !matches!(queued, Inbound::Catalog(..) | Inbound::ApplicationCatalog(..)))
            }
            ShellFileKind::Indicators => {
                inbox.retain(|queued| !matches!(queued, Inbound::Indicators(..)))
            }
            ShellFileKind::FocusedLabels => {
                inbox.retain(|queued| !matches!(queued, Inbound::FocusedLabels(..)))
            }
            ShellFileKind::Outputs => inbox.retain(|queued| {
                !matches!(
                    queued,
                    Inbound::Content(_, ShellContentRecord::OutputFacts(_))
                )
            }),
            #[cfg(feature = "experimental-output-bindings")]
            ShellFileKind::OutputBindings => {
                inbox.retain(|queued| !matches!(queued, Inbound::OutputBindings(_)))
            }
            kind => inbox.retain(|queued| !matches!(queued, Inbound::Descriptor(value) if shell_file_descriptor_kind(&value.record) == kind)),
        }
        // The draft object checks its own envelope against the grant.
        #[cfg(feature = "experimental-output-bindings")]
        let own_envelope = fetch.feed == ShellFileKind::OutputBindings;
        #[cfg(not(feature = "experimental-output-bindings"))]
        let own_envelope = false;
        if !own_envelope {
            let header = decode_shell_file_record_at_revision(
                &fetch.buf,
                ShellFileClass::Object,
                self.metadata_revision(),
            )?
            .header;
            if header.kind != fetch.feed || header.connection_epoch != self.epoch {
                return Err(ShellClientError::Protocol(
                    "snapshot object from another feed or connection epoch",
                ));
            }
        }
        #[cfg(feature = "experimental-output-bindings")]
        if let Some(bindings) = &mut self.bindings {
            bindings.read(fetch.feed, &fetch.buf)?;
        }
        let (generation, item) = match fetch.feed {
            ShellFileKind::Outputs => {
                let value = decode_shell_file_outputs(&fetch.buf)?;
                let ShellContentRecord::OutputFacts(facts) = &value.record else {
                    return Err(ShellClientError::Protocol("outputs object shape"));
                };
                (
                    facts.facts_generation,
                    Inbound::Content(value.transaction, value.record),
                )
            }
            ShellFileKind::Catalog => {
                let value = decode_shell_file_catalog(&fetch.buf)?;
                if value.catalog.catalog.connection_epoch != self.epoch
                    || ((self.descriptor || self.native_launcher)
                        && !value.catalog.identities.is_empty())
                {
                    return Err(ShellClientError::Protocol("catalog identity or profile"));
                }
                if super::budget::catalog_bytes(&value.catalog) > super::budget::CATALOG_BUDGET {
                    return Err(ShellClientError::Protocol(
                        "decoded catalog over its budget",
                    ));
                }
                let generation = value.catalog.catalog.generation;
                let item = if self.descriptor || self.native_launcher {
                    Inbound::ApplicationCatalog(value.transaction, value.catalog.catalog)
                } else {
                    Inbound::Catalog(value.transaction, value.catalog)
                };
                (generation, item)
            }
            ShellFileKind::Indicators => {
                let value = decode_shell_file_indicators(&fetch.buf)?;
                if super::budget::indicators_bytes(&value.snapshot)
                    > super::budget::INDICATORS_BUDGET
                {
                    return Err(ShellClientError::Protocol(
                        "decoded indicators over its budget",
                    ));
                }
                (
                    value.snapshot.generation,
                    Inbound::Indicators(value.transaction, value.snapshot),
                )
            }
            #[cfg(feature = "experimental-output-bindings")]
            ShellFileKind::OutputBindings => {
                let bindings = self
                    .bindings
                    .as_ref()
                    .ok_or(ShellClientError::MissingCapability)?;
                let value = sophia_shell_protocol::shell_r22::OutputBindings::decode(
                    &fetch.buf,
                    bindings.max_bar_sources,
                )?;
                (value.facts_generation, Inbound::OutputBindings(value))
            }
            // The encoded cap and row limit already bound the decoded size.
            ShellFileKind::FocusedLabels => {
                let value = decode_shell_file_focused_labels(&fetch.buf)?;
                (
                    value.labels.generation,
                    Inbound::FocusedLabels(value.transaction, value.labels),
                )
            }
            ShellFileKind::Descriptors | ShellFileKind::Tabs | ShellFileKind::Shortcuts => {
                let value = decode_shell_file_descriptor(&fetch.buf, fetch.feed)?;
                super::budget::check_descriptor(&value.record)?;
                let generation = match &value.record {
                    ShellDescriptorRecord::Descriptors(v) => v.snapshot_generation,
                    ShellDescriptorRecord::Tabs(v) => v.generation,
                    ShellDescriptorRecord::Shortcuts(v) => v.generation,
                    _ => return Err(ShellClientError::Protocol("descriptor object shape")),
                };
                (generation, Inbound::Descriptor(value))
            }
            _ => return Err(ShellClientError::Protocol("announced object kind")),
        };
        if generation != fetch.generation {
            return Err(ShellClientError::Protocol(
                "snapshot object generation differs from its announcement",
            ));
        }
        #[cfg(feature = "experimental-panel-sheet")]
        if let Some(sheet) = &mut self.sheet
            && let Inbound::Content(_, ShellContentRecord::OutputFacts(facts)) = &item
        {
            sheet.outputs(facts)?;
        }
        inbox.push_back(item);
        let index = feed_index(fetch.feed).expect("fetched feeds are known");
        let verified = ShellFileObjectPublished {
            object: fetch.feed,
            generation,
            qid: fetch.qid,
        };
        self.verified_objects[index] = Some(verified);
        if self.pending_objects[index] == Some(verified) {
            self.holds[index] = None;
            self.pending_objects[index] = None;
        }
        Ok(())
    }
}
