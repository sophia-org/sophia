//! The component's event journal: whole records, byte offsets, retention
//! until acknowledged. Credited responses own a terminal reserve that
//! unsolicited records can never consume.
use std::time::Instant;
mod owned;
// G3-5d d-2b3d, test-support only: read-only journal facts and the retained
// record table.
#[cfg(any(test, feature = "test-support"))]
mod observe;
#[cfg(any(test, feature = "test-support"))]
pub use observe::{JournalFacts, ReadReplyWitness, RecordIdentity, RetainedEntry, RetainedRecord};

use sophia_9p::journal::{Journal as Custody, JournalBounds as Limits};
use sophia_9p::{Errno, ReadOutcome};
use sophia_protocol::shell_files::{
    SHELL_FILE_MAX_JOURNAL_RECORDS, SHELL_FILE_TERMINAL_RESERVE_RECORDS, ShellFileAck,
    ShellFileHeader, ShellFileKind, encode_shell_file_record_at_revision,
};

/// Byte bounds derived per role from its largest Session-to-client record
/// (docs/sophia-shell-files.md, per-role disclosure bounds).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::shell_transport) struct JournalBounds {
    pub bytes: usize,
    pub reserve_bytes: usize,
}

/// An epoch-scoped reservation identity, never reused after release or spend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::shell_transport) struct JournalReservation {
    epoch: u64,
    id: u64,
}

// ChannelClosed plus two terminal events for each of four admitted offers.
const MAX_HELD_RECORDS: usize = 1 + 2 * super::export::image_offers::MAX_IMAGE_OFFERS;

pub(in crate::shell_transport) struct Journal {
    custody: Custody,
    bounds: JournalBounds,
    last_progress: Instant,
    /// ACKs are cumulative, so the newest outcome covers earlier ones on this wire.
    unacked_outcome: Option<u64>,
    revision: u16,
    /// Held future records and their total encoded byte sizes. Credited
    /// appends leave their record and byte capacity free; only
    /// [`Self::append_consuming_reservation`] may spend it. Uncredited
    /// appends need no subtraction: the terminal reserve they already
    /// cannot touch is where a credited held record lives, so subtracting
    /// again would fence the same room twice. This is accounting, not a
    /// named slot: holding reserves capacity, it does not promise any
    /// particular record a sequence.
    held: [Option<(JournalReservation, usize)>; MAX_HELD_RECORDS],
    next_reservation: u64,
    /// A trailing run of appended records that reads do not see yet, as its
    /// start and end offsets. The next record published past `end` reveals
    /// the run in journal order.
    deferred: Option<(u64, u64)>,
    /// The last Ready read reply this wrapper produced (observe.rs).
    #[cfg(any(test, feature = "test-support"))]
    witness: std::cell::Cell<Option<ReadReplyWitness>>,
    #[cfg(any(test, feature = "test-support"))]
    ready_serial: std::cell::Cell<u64>,
    #[cfg(any(test, feature = "test-support"))]
    pending_evaluations: std::cell::Cell<u64>,
}

impl Journal {
    pub(in crate::shell_transport) fn new(epoch: u64, bounds: JournalBounds, now: Instant) -> Self {
        Self {
            custody: Custody::new(epoch),
            bounds,
            last_progress: now,
            unacked_outcome: None,
            revision: 8,
            held: [None; MAX_HELD_RECORDS],
            next_reservation: 1,
            deferred: None,
            #[cfg(any(test, feature = "test-support"))]
            witness: std::cell::Cell::new(None),
            #[cfg(any(test, feature = "test-support"))]
            ready_serial: std::cell::Cell::new(0),
            #[cfg(any(test, feature = "test-support"))]
            pending_evaluations: std::cell::Cell::new(0),
        }
    }

    pub(super) fn enable_image_revision(&mut self) {
        self.revision = crate::owned_ring_protocol::REVISION;
    }

    pub(super) fn enable_frame_revision(&mut self) {
        self.revision = sophia_protocol::shell_files::SHELL_FRAME_REVISION;
    }

    /// Unsolicited records leave the terminal reserve (records and bytes)
    /// free for credited responses.
    fn limits(&self, credited: bool) -> Limits {
        if credited {
            Limits {
                records: usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS),
                bytes: self.bounds.bytes,
            }
        } else {
            Limits {
                records: usize::from(
                    SHELL_FILE_MAX_JOURNAL_RECORDS - SHELL_FILE_TERMINAL_RESERVE_RECORDS,
                ),
                bytes: self.bounds.bytes.saturating_sub(self.bounds.reserve_bytes),
            }
        }
    }

    /// Whether a record of `size` bytes fits now.
    pub(in crate::shell_transport) fn fits(&self, size: usize, credited: bool) -> bool {
        self.custody.fits(size, self.append_limits(credited))
    }

    fn append_limits(&self, credited: bool) -> Limits {
        let mut limits = self.limits(credited);
        if credited {
            for (_, size) in self.held.iter().flatten() {
                limits.records = limits.records.saturating_sub(1);
                limits.bytes = limits.bytes.saturating_sub(*size);
            }
        }
        limits
    }

    /// Both announcements must fit before either object gets a qid.
    #[cfg(feature = "experimental-output-bindings")]
    pub(super) fn publications_fit(&self, count: usize) -> bool {
        let limit = self.append_limits(false);
        let used = self.custody.position();
        count <= limit.records.saturating_sub(used.records)
            && count * super::OBJECT_PUBLISHED_RECORD_BYTES
                <= limit.bytes.saturating_sub(used.bytes)
    }

    #[cfg(feature = "experimental-output-bindings")]
    pub(super) fn publish_outputs(
        &mut self,
        publications: &[sophia_protocol::shell_files::ShellFileObjectPublished],
    ) -> Result<(), Errno> {
        use sophia_protocol::shell_files::encode_shell_file_object_published_body_at_revision;
        use sophia_protocol::shell_r22::selection::REVISION;
        let mut records = Vec::with_capacity(publications.len());
        for &publication in publications {
            let body = encode_shell_file_object_published_body_at_revision(publication, REVISION)
                .map_err(|_| Errno::EINVAL)?;
            let header = ShellFileHeader {
                kind: ShellFileKind::ObjectPublished,
                connection_epoch: self.custody.epoch(),
                submission_id: 0,
                sequence: self
                    .custody
                    .next_sequence()
                    .checked_add(records.len() as u64)
                    .ok_or(Errno::ENOSPC)?,
            };
            records.push(
                encode_shell_file_record_at_revision(header, &body, self.revision)
                    .map_err(|_| Errno::EINVAL)?,
            );
        }
        let bounds = self.append_limits(false);
        self.custody.prepare_batch(records, bounds)?.commit();
        Ok(())
    }

    /// Holds one future event's capacity. All holds together must fit the
    /// terminal reserve, which also protects them from uncredited appends.
    pub(in crate::shell_transport) fn hold_reservation(
        &mut self,
        size: usize,
    ) -> Option<JournalReservation> {
        let held_bytes: usize = self.held.iter().flatten().map(|(_, size)| *size).sum();
        if size < sophia_protocol::shell_files::SHELL_FILE_HEADER_BYTES
            || size > self.bounds.reserve_bytes.saturating_sub(held_bytes)
            || self.held.iter().flatten().count()
                >= usize::from(SHELL_FILE_TERMINAL_RESERVE_RECORDS)
            || !self.custody.fits(size, self.append_limits(true))
        {
            return None;
        }
        let next = self.next_reservation.checked_add(1)?;
        let slot = self.held.iter_mut().find(|slot| slot.is_none())?;
        let reservation = JournalReservation {
            epoch: self.custody.epoch(),
            id: self.next_reservation,
        };
        *slot = Some((reservation, size));
        self.next_reservation = next;
        Some(reservation)
    }

    /// Drops a held reservation without spending it.
    pub(in crate::shell_transport) fn release_reservation(
        &mut self,
        reservation: JournalReservation,
    ) {
        if let Some(slot) = self
            .held
            .iter_mut()
            .find(|slot| slot.is_some_and(|(held, _)| held == reservation))
        {
            *slot = None;
        }
    }

    /// Appends one complete event. Every fallible check precedes any change:
    /// a refusal spends no sequence, offset or byte.
    pub(in crate::shell_transport) fn append(
        &mut self,
        kind: ShellFileKind,
        body: &[u8],
        credited: bool,
    ) -> Result<u64, Errno> {
        let sequence = self.prepare_append(kind, body, credited)?.commit();
        if matches!(
            kind,
            ShellFileKind::CandidateOutcome | ShellFileKind::FrameOutcome
        ) {
            self.unacked_outcome = Some(sequence);
        }
        Ok(sequence)
    }

    /// Finish every fallible journal check before the owner reserves a resource
    /// and worker credit. The exclusive guard publishes nothing when dropped;
    /// once owner admission succeeds, commit cannot fail or lose its receipt.
    pub(in crate::shell_transport) fn prepare_append(
        &mut self,
        kind: ShellFileKind,
        body: &[u8],
        credited: bool,
    ) -> Result<sophia_9p::journal::PreparedRecord<'_>, Errno> {
        let bytes = encode_shell_file_record_at_revision(
            ShellFileHeader {
                kind,
                connection_epoch: self.custody.epoch(),
                submission_id: 0,
                sequence: self.custody.next_sequence(),
            },
            body,
            self.revision,
        )
        .map_err(|_| Errno::EINVAL)?;
        // A held reservation is fenced from ordinary credited appends.
        // Uncredited appends already cannot touch the terminal reserve
        // the held record will spend, so they are not subtracted twice.
        let limits = self.append_limits(credited);
        self.custody.prepare(bytes, limits)
    }

    /// As a credited [`Self::append`]: it never spends a held reservation.
    #[cfg(feature = "experimental-target-pointer")]
    pub(in crate::shell_transport) fn append_pointer(
        &mut self,
        mut event: sophia_protocol::shell_r20::pointer::PointerEvent,
    ) -> Result<u64, Errno> {
        if event.grant.connection_epoch != self.custody.epoch() {
            return Err(Errno::EINVAL);
        }
        event.journal_sequence = self.custody.next_sequence();
        let bytes = event.encode().map_err(|_| Errno::EINVAL)?;
        let limits = self.append_limits(true);
        Ok(self.custody.prepare(bytes, limits)?.commit())
    }

    /// Appends the record a reservation was held for, spending it. The
    /// encoded record must be exactly the held byte size; a mismatch keeps
    /// the reservation held and changes nothing. A record appended with
    /// `publish` false is journaled but stays invisible to reads until the
    /// next published record follows it.
    pub(in crate::shell_transport) fn append_consuming_reservation(
        &mut self,
        reservation: JournalReservation,
        kind: ShellFileKind,
        body: &[u8],
        publish: bool,
    ) -> Result<u64, Errno> {
        // Reservations exist for terminal events; spending one on any
        // other class is a programming error, refused before any change.
        if sophia_protocol::shell_files::shell_file_class(kind)
            != sophia_protocol::shell_files::ShellFileClass::Event
        {
            return Err(Errno::EINVAL);
        }
        let slot = self
            .held
            .iter()
            .position(|slot| slot.is_some_and(|(held, _)| held == reservation))
            .ok_or(Errno::EINVAL)?;
        let held = self.held[slot].expect("reservation found").1;
        let bytes = encode_shell_file_record_at_revision(
            ShellFileHeader {
                kind,
                connection_epoch: self.custody.epoch(),
                submission_id: 0,
                sequence: self.custody.next_sequence(),
            },
            body,
            self.revision,
        )
        .map_err(|_| Errno::EINVAL)?;
        if bytes.len() != held {
            return Err(Errno::EINVAL);
        }
        // Spend only this hold; every other offer keeps its own capacity.
        let mut limits = self.append_limits(true);
        limits.records += 1;
        limits.bytes += held;
        let start = self.custody.size();
        let prepared = self.custody.prepare(bytes, limits)?;
        self.held[slot] = None;
        let sequence = prepared.commit();
        self.note_commit(start, publish);
        Ok(sequence)
    }

    /// Extends or ends the deferred tail after a record committed at `start`.
    fn note_commit(&mut self, start: u64, publish: bool) {
        self.deferred = if publish {
            None
        } else {
            let first = match self.deferred {
                Some((first, end)) if end == start => first,
                _ => start,
            };
            Some((first, self.custody.size()))
        };
    }

    /// The end of what reads may see: the whole journal unless a deferred
    /// run is still its tail.
    fn visible(&self) -> u64 {
        match self.deferred {
            Some((start, end)) if end == self.custody.size() => start,
            _ => self.custody.size(),
        }
    }

    pub(in crate::shell_transport) fn read(
        &self,
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        self.read_buffered(offset, count, &mut Vec::new())
    }

    pub(in crate::shell_transport) fn read_buffered(
        &self,
        offset: u64,
        count: u32,
        scratch: &mut Vec<u8>,
    ) -> Result<ReadOutcome, Errno> {
        let visible = self.visible();
        if offset >= visible && offset < self.custody.size() {
            scratch.clear();
            #[cfg(any(test, feature = "test-support"))]
            self.note_pending();
            return Ok(ReadOutcome::Pending);
        }
        #[cfg(any(test, feature = "test-support"))]
        let requested = count;
        let count = u32::try_from(visible.saturating_sub(offset)).map_or(count, |readable| {
            count.min(readable).max(u32::from(offset >= visible))
        });
        #[cfg(not(any(test, feature = "test-support")))]
        {
            self.custody.read_buffered(offset, count, scratch)
        }
        #[cfg(any(test, feature = "test-support"))]
        {
            let outcome = self.custody.read_buffered(offset, count, scratch);
            self.note_outcome(offset, requested, count, visible, &outcome);
            outcome
        }
    }

    /// Releases retention through `ack.sequence`. Acknowledgement releases
    /// transport retention only; it never confirms a semantic outcome.
    pub(in crate::shell_transport) fn ack(
        &mut self,
        ack: ShellFileAck,
        now: Instant,
    ) -> Result<(), Errno> {
        if self.custody.ack(ack.connection_epoch, ack.sequence)? {
            self.last_progress = now;
            if self.unacked_outcome.is_some_and(|seq| ack.sequence >= seq) {
                self.unacked_outcome = None;
            }
        }
        Ok(())
    }

    pub(in crate::shell_transport) fn outcome_ack_pending(&self) -> bool {
        self.unacked_outcome.is_some()
    }

    /// The last acknowledgement advance, or the journal's creation.
    pub(in crate::shell_transport) fn last_progress(&self) -> Instant {
        self.last_progress
    }

    pub(in crate::shell_transport) fn records(&self) -> usize {
        self.custody.position().records
    }

    /// Unacknowledged records a read can reach now, and their bytes. A
    /// deferred run is journaled but not counted until it is published.
    pub(in crate::shell_transport) fn readable(&self) -> (usize, usize) {
        self.custody.retained_before(self.visible())
    }

    /// The journal file's size: the end of what reads may see.
    pub(in crate::shell_transport) fn size(&self) -> u64 {
        self.visible()
    }
}

#[cfg(test)]
#[path = "../../../tests/support/shell_file_journal.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/support/shell_file_owned_journal.rs"]
mod owned_tests;

#[cfg(test)]
impl Journal {
    pub(in crate::shell_transport) fn prepare_owned_event(
        &mut self,
        event: crate::owned_ring_protocol::Event,
        credited: bool,
    ) -> Result<sophia_9p::journal::PreparedRecord<'_>, Errno> {
        let bytes = self.owned_event_bytes(event)?;
        let limits = self.append_limits(credited);
        self.custody.prepare(bytes, limits)
    }
}
