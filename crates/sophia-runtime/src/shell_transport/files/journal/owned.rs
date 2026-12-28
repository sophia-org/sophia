//! Owned-ring records share the normal journal, sequence and ACK custody.
//! Their caller must first establish authenticated r10 owned-ring admission.
use super::*;
use crate::owned_ring_protocol::Event;

impl Journal {
    pub(super) fn owned_event_bytes(&self, mut event: Event) -> Result<Vec<u8>, Errno> {
        if event.identity.grant.connection_epoch != self.custody.epoch() {
            return Err(Errno::EINVAL);
        }
        event.sequence = self.custody.next_sequence();
        let bytes = event.encode();
        // A typed constructor is not authority to bypass canonical validation.
        if Event::decode(&bytes) != Some(event) {
            return Err(Errno::EINVAL);
        }
        Ok(bytes)
    }

    /// Only this exact epoch-scoped reservation is spent. Failures retain it.
    pub(in crate::shell_transport) fn append_owned_event(
        &mut self,
        reservation: JournalReservation,
        event: Event,
    ) -> Result<u64, Errno> {
        self.append_owned_event_with(reservation, event, true)
    }

    /// As [`Self::append_owned_event`]; with `publish` false the record
    /// stays unread until the next published record follows it.
    pub(in crate::shell_transport) fn append_owned_event_with(
        &mut self,
        reservation: JournalReservation,
        event: Event,
        publish: bool,
    ) -> Result<u64, Errno> {
        self.append_local(reservation, publish, |journal| {
            journal.owned_event_bytes(event)
        })
    }

    #[cfg(any(test, feature = "experimental-panel-transfer"))]
    pub(in crate::shell_transport) fn append_transfer_event(
        &mut self,
        reservation: JournalReservation,
        encode: impl FnOnce(u64) -> Vec<u8>,
    ) -> Result<u64, Errno> {
        self.append_local(reservation, true, |journal| {
            Ok(encode(journal.custody.next_sequence()))
        })
    }

    fn append_local(
        &mut self,
        reservation: JournalReservation,
        publish: bool,
        encode: impl FnOnce(&Self) -> Result<Vec<u8>, Errno>,
    ) -> Result<u64, Errno> {
        let slot = self
            .held
            .iter()
            .position(|slot| slot.is_some_and(|(held, _)| held == reservation))
            .ok_or(Errno::EINVAL)?;
        let held = self.held[slot].expect("reservation found").1;
        let bytes = encode(self)?;
        if bytes.len() != held {
            return Err(Errno::EINVAL);
        }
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
}
