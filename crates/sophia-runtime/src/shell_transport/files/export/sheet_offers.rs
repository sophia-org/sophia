//! One pending full-image offer and one reserved terminal journal record.
//! The shell file never carries pixel bytes or a fence. The copy owner alone
//! can return the exact token after known completion or proven non-use.
use super::super::{journal::JournalReservation, sheet::PanelSheetBinding};
use super::*;
use crate::{ContentEpochRegistry, PanelStop, ShellComponentTransport};

const LEN: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetOutcome {
    Copied = 1,
    Withdrawn = 2,
    Late = 3,
}

/// Non-cloneable custody of one offer on one attachment. Losing it does not
/// release the producer. On uncertain completion stop the whole connection.
pub struct SheetOffer {
    id: Arc<()>,
    number: u64,
    freshness: u64,
    received: Instant,
}

impl SheetOffer {
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn freshness(&self) -> u64 {
        self.freshness
    }
    pub fn received(&self) -> Instant {
        self.received
    }
}

struct Pending {
    release: JournalReservation,
    id: Arc<()>,
    queued: Option<SheetOffer>,
}

pub(super) struct Channel {
    pub(super) record: [u8; 128],
    opened: bool,
    last: u64,
    copied: u64,
    freshness: u64,
    pending: Option<Pending>,
}

impl Channel {
    pub(super) fn new(record: [u8; 128]) -> Self {
        Self {
            record,
            opened: false,
            last: 0,
            copied: 0,
            freshness: 0,
            pending: None,
        }
    }
    // Identity is copied from the owner's immutable SS1D, never the write.
    fn message(
        &self,
        magic: &[u8; 4],
        seq: u64,
        number: u64,
        freshness: u64,
        status: u64,
    ) -> [u8; LEN] {
        let mut b = [0; LEN];
        b[..4].copy_from_slice(magic);
        b[4..8].copy_from_slice(&(LEN as u32).to_le_bytes());
        b[8..32].copy_from_slice(&self.record[8..32]);
        b[32..40].copy_from_slice(&seq.to_le_bytes());
        b[40..48].copy_from_slice(&number.to_le_bytes());
        b[48..64].copy_from_slice(&self.record[48..64]);
        b[64..80].copy_from_slice(&self.record[32..48]);
        b[80..88].copy_from_slice(&freshness.to_le_bytes());
        b[88..96].copy_from_slice(&status.to_le_bytes());
        b
    }
}

impl ShellFiles {
    pub(in crate::shell_transport) fn initial_sheet_matches(&self, record: &[u8; 128]) -> bool {
        !self.revoked
            && self.attached
            && self.sheet.as_ref().is_some_and(|ch| {
                ch.opened && ch.last == 0 && ch.pending.is_none() && ch.record == *record
            })
    }

    pub(super) fn open_sheet_writer(&mut self) -> Result<Handle, Errno> {
        let ch = self.sheet.as_mut().ok_or(Errno::ESTALE)?;
        if ch.opened {
            return Err(EBUSY);
        }
        ch.opened = true;
        Ok(Handle::Plain)
    }

    pub(super) fn write_sheet_offer(&mut self, data: &[u8]) -> Result<u32, Errno> {
        let ch = self
            .sheet
            .as_mut()
            .filter(|s| s.opened)
            .ok_or(Errno::ESTALE)?;
        if ch.pending.is_some() {
            return Err(EBUSY);
        }
        if data.len() != LEN {
            return Err(Errno::EINVAL);
        }
        let freshness = u64::from_le_bytes(data[80..88].try_into().unwrap());
        let number = ch.last.checked_add(1).ok_or(Errno::ESTALE)?;
        if freshness > ch.freshness || data != ch.message(b"SS1O", 0, number, freshness, 0) {
            return Err(Errno::EINVAL);
        }
        let release = self.journal.hold_reservation(LEN).ok_or(Errno::EAGAIN)?;
        let id = Arc::new(());
        ch.last = number;
        ch.pending = Some(Pending {
            release,
            id: id.clone(),
            queued: Some(SheetOffer {
                id,
                number,
                freshness,
                received: Instant::now(),
            }),
        });
        Ok(LEN as u32)
    }

    pub(in crate::shell_transport) fn end_sheet(&mut self) {
        if let Some(ch) = self.sheet.take()
            && let Some(p) = ch.pending
        {
            self.journal.release_reservation(p.release);
        }
    }

    fn check_offer(&self, token: &SheetOffer, outcome: SheetOutcome) -> Result<u64, Errno> {
        let ch = self.sheet.as_ref().ok_or(Errno::ESTALE)?;
        let p = ch.pending.as_ref().ok_or(Errno::ESTALE)?;
        if p.queued.is_some()
            || !Arc::ptr_eq(&p.id, &token.id)
            || (token.freshness != ch.freshness && outcome != SheetOutcome::Withdrawn)
        {
            return Err(Errno::ESTALE);
        }
        Ok(ch.copied)
    }

    fn finish_sheet(&mut self, token: SheetOffer, outcome: SheetOutcome) -> Result<(), Errno> {
        let generation = self.check_offer(&token, outcome)?;
        let ch = self.sheet.as_mut().ok_or(Errno::ESTALE)?;
        let p = ch.pending.as_ref().ok_or(Errno::ESTALE)?;
        self.journal.append_transfer_event(p.release, |seq| {
            ch.message(b"SS1R", seq, token.number, token.freshness, outcome as u64)
                .to_vec()
        })?;
        if outcome == SheetOutcome::Copied {
            // copied <= last and this is the first receipt for last.
            ch.copied = generation + 1;
        }
        ch.pending = None;
        Ok(())
    }

    fn request_redraw(&mut self) -> Result<bool, Errno> {
        let ch = self.sheet.as_mut().ok_or(Errno::ESTALE)?;
        // Before the first write the peer may still be opening its fid.
        // The owner must keep the redraw request and retry on that write.
        if ch.last == 0 {
            return Ok(false);
        }
        let next = ch.freshness.checked_add(1).ok_or(Errno::ESTALE)?;
        let place = self.journal.hold_reservation(LEN).ok_or(Errno::EAGAIN)?;
        if let Err(e) = self
            .journal
            .append_transfer_event(place, |seq| ch.message(b"SS1N", seq, 0, next, 0).to_vec())
        {
            self.journal.release_reservation(place);
            return Err(e);
        }
        ch.freshness = next;
        Ok(true)
    }
}

impl ShellComponentTransport {
    fn sheet_wire(
        &mut self,
        epochs: &ContentEpochRegistry,
        binding: &PanelSheetBinding,
    ) -> Result<&mut super::super::ShellFileWire, PanelStop> {
        self.check_panel_sheet(epochs, binding)?;
        self.wire
            .as_deref_mut()
            .filter(|w| w.export().has_sheet())
            .ok_or(PanelStop::AllocationLost)
    }

    /// A redraw may overtake an older drawing. Return that offer without
    /// submitting a copy, using its original freshness in the receipt.
    pub fn poll_panel_sheet(
        &mut self,
        epochs: &ContentEpochRegistry,
        binding: &PanelSheetBinding,
    ) -> Result<Option<SheetOffer>, PanelStop> {
        let wire = self.sheet_wire(epochs, binding)?;
        let ch = wire
            .export_mut()
            .sheet
            .as_mut()
            .ok_or(PanelStop::AllocationLost)?;
        let token = ch.pending.as_mut().and_then(|p| p.queued.take());
        if let Some(offer) = token {
            if offer.freshness == ch.freshness {
                return Ok(Some(offer));
            }
            wire.export_mut()
                .finish_sheet(offer, SheetOutcome::Withdrawn)
                .map_err(PanelStop::Transfer)?;
            wire.image_publication_pending();
        }
        Ok(None)
    }

    /// Only a successful copy creates a lease. The unforgeable key is
    /// returned to the renderer in the same owner turn, before further I/O.
    /// On error the caller must stop the attachment without a retry.
    pub fn release_panel_sheet(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        binding: &PanelSheetBinding,
        offer: SheetOffer,
        outcome: SheetOutcome,
    ) -> Result<Option<crate::SheetKey>, PanelStop> {
        let grant = self.content_grant.ok_or(PanelStop::AllocationLost)?;
        let wire = self.sheet_wire(epochs, binding)?;
        let key = if outcome == SheetOutcome::Copied {
            let generation = wire
                .export()
                .check_offer(&offer, outcome)
                .map_err(PanelStop::Transfer)?
                .checked_add(1)
                .ok_or(PanelStop::AllocationLost)?;
            let store = epochs
                .resources_mut(grant)
                .ok_or(PanelStop::AllocationLost)?;
            Some(
                store
                    .accept_sheet(
                        TransactionId::from_raw(offer.number),
                        generation,
                        binding.snapshot(),
                        binding.reader_wake(),
                    )
                    .map_err(|e| match e {
                        crate::ContentStoreError::Budget => PanelStop::Transfer(Errno::ENOSPC),
                        _ => PanelStop::AllocationLost,
                    })?,
            )
        } else {
            None
        };
        wire.export_mut()
            .finish_sheet(offer, outcome)
            .map_err(PanelStop::Transfer)?;
        wire.image_publication_pending();
        Ok(key)
    }

    /// False means retain the request until the first offer. The unlock
    /// deadline runs regardless. A redraw never releases an outstanding copy.
    pub fn request_panel_redraw(
        &mut self,
        epochs: &ContentEpochRegistry,
        binding: &PanelSheetBinding,
    ) -> Result<bool, PanelStop> {
        let wire = self.sheet_wire(epochs, binding)?;
        let sent = wire
            .export_mut()
            .request_redraw()
            .map_err(PanelStop::Transfer)?;
        if sent {
            wire.image_publication_pending();
        }
        Ok(sent)
    }
}
