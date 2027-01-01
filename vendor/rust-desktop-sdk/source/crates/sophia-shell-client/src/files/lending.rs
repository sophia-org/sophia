//! The pixel sources of a draft revision 22 connection and their loans. Each
//! source is painted, lent and settled apart from the others. Offers go out on
//! `pixel-pull-v1`, one write at a time.
use super::{FileWire, bindings::Bindings};
use crate::{ExclusivePanel, ShellClientError as Error, ShellConnection};
use sophia_9p_client::pipeline::Reply;
use sophia_9p_records::{Errno, Tag};
use sophia_image_producer::{OwnedRingSlotFill, PanelLoans};
use sophia_shell_protocol::{
    ContentAllocationId, ContentResourceId,
    shell_r22::{
        loans::{EVENT_BYTES, Loans, OFFER_BYTES, Offer, Progress, Written},
        record::Record,
        selection::Limits,
    },
};

const CHANGED: Error = Error::InvalidArgument("no such target to paint or offer now");

/// How a loan ended. The source can be painted again after each of them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoanEnd {
    /// Session has copied the picture, and holds the resource until its
    /// `ResourceReleased`.
    Accepted,
    /// Session gave the picture back unused.
    Cancelled,
    /// This allocation and generation take no more offers.
    Stale,
    /// Session took nothing. It may refuse the same picture again.
    Refused,
}

/// The loan of this offer is over.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EndedLoan {
    /// The number of the offer.
    pub number: u64,
    /// The source, numbered from 1.
    pub source: u32,
    pub allocation: ContentAllocationId,
    pub resource: ContentResourceId,
    pub end: LoanEnd,
}

struct Source {
    pixels: PanelLoans,
    /// What the caller paints for, with the size in bytes.
    painting: Option<(ContentAllocationId, usize)>,
    /// Shown to the caller once the write is answered as well.
    ended: Option<EndedLoan>,
}

pub(super) struct Lending {
    pub(super) loans: Loans,
    sources: Vec<Source>,
    write: Option<(Tag, u64)>,
}

/// The usable row of an allocation: where it is, its source from 0, the
/// allocation and the bytes of its picture.
fn row(
    record: &Record,
    allocation_id: u64,
) -> Option<(usize, usize, (ContentAllocationId, usize))> {
    let at = (record.discovery().targets.iter()).position(|t| t.allocation.id == allocation_id)?;
    let row = record.usable(at)?;
    let source = (row.source as usize).checked_sub(1)?;
    let bytes = row.width as usize * row.height as usize * 4;
    Some((at, source, (row.allocation, bytes)))
}

impl Lending {
    pub(super) fn new(limits: &Limits, channel: u64) -> Option<Self> {
        Some(Self {
            loans: Loans::new(limits, channel)?,
            sources: Vec::new(),
            write: None,
        })
    }

    pub(super) fn popout_in_use(&self) -> bool {
        self.loans.popout_in_use()
    }

    fn end(&mut self, source: u32, offer: &Offer, end: LoanEnd) {
        self.sources[source as usize - 1].ended = Some(EndedLoan {
            number: offer.number,
            source,
            allocation: offer.allocation,
            resource: offer.resource,
            end,
        });
    }

    /// The source whose open loan has this number, from 1, and its offer.
    fn lent(&self, number: u64) -> Option<(u32, Offer)> {
        let offer = |source| Some((source, self.loans.loan(source)?.offer));
        let mut open = (1..=self.sources.len() as u32).filter_map(offer);
        open.find(|(_, offer)| offer.number == number)
    }

    pub(super) fn reply(&mut self, tag: Tag, reply: &Reply) -> Result<bool, Error> {
        let Some((_, number)) = self.write.take_if(|(write, _)| *write == tag) else {
            return Ok(false);
        };
        let (answer, end) = match reply {
            Reply::Write(count) if *count as usize == OFFER_BYTES => (Written::Taken, None),
            Reply::Error(Errno::ESTALE) => (Written::Stale, Some(LoanEnd::Stale)),
            Reply::Error(Errno::EINVAL | Errno::EAGAIN) => {
                (Written::Refused, Some(LoanEnd::Refused))
            }
            _ => return Err(Error::Protocol("pixel offer reply")),
        };
        let lent = self.lent(number);
        self.loans.written(number, answer)?;
        if let (Some((source, offer)), Some(end)) = (lent, end) {
            self.end(source, &offer, end);
        }
        Ok(true)
    }

    /// One whole event about a resource, with the next sequence of the journal.
    /// Gives the picture that Session has returned.
    pub(super) fn event(
        &mut self,
        event: &[u8],
        sequence: u64,
    ) -> Result<Option<ContentResourceId>, Error> {
        let numbers = (1..=self.sources.len() as u32).map(|source| self.loans.loan(source));
        let open: Vec<_> = numbers
            .map(|loan| loan.map(|loan| loan.offer.number))
            .collect();
        Ok(match self.loans.event(event, sequence)? {
            Progress::Noted => None,
            Progress::Released(live) => Some(live.resource),
            Progress::Settled { offer, cancelled } => {
                let end = if cancelled {
                    LoanEnd::Cancelled
                } else {
                    LoanEnd::Accepted
                };
                if let Some(at) = open.iter().position(|number| *number == Some(offer.number)) {
                    self.end(at as u32 + 1, &offer, end);
                }
                None
            }
        })
    }

    pub(super) fn has_sources(&self) -> bool {
        !self.sources.is_empty()
    }

    fn take_end(&mut self) -> Option<EndedLoan> {
        let loans = &self.loans;
        let over = |ended: &mut EndedLoan| loans.loan(ended.source).is_none();
        self.sources
            .iter_mut()
            .find_map(|source| source.ended.take_if(over))
    }
}

impl FileWire {
    /// `SP1Q` or `SP1R`, in its place in the journal. Neither is delivered.
    pub(super) fn loan_event(&mut self) -> Result<bool, Error> {
        if self.object_fetch.is_some() || self.retained_event.is_some() || self.event_buf.len() < 8
        {
            return Ok(false);
        }
        if self.event_buf[4..8] != (EVENT_BYTES as u32).to_le_bytes() {
            return Err(Error::Protocol("pixel event length"));
        }
        let (Some(event), Some(bindings)) = (self.event_buf.get(..EVENT_BYTES), &mut self.bindings)
        else {
            return Ok(false);
        };
        let sequence = self.ack_ready.saturating_add(1);
        bindings.lending.event(event, sequence)?;
        self.ack_ready = sequence;
        self.event_buf.drain(..EVENT_BYTES);
        self.progress += 1;
        Ok(true)
    }

    fn lending(&mut self) -> Result<&mut Bindings, Error> {
        self.io_interest()?;
        self.bindings.as_mut().ok_or(Error::UnsupportedOnWire)
    }
}

impl ShellConnection {
    /// Gives the connection its sources, in the order of the launch. Do it once,
    /// before the first picture.
    ///
    /// # Errors
    /// Not as many sources as Limits names, or a second call. Disconnect: the
    /// launch and the connection do not fit.
    pub fn give_pixel_sources(&mut self, sources: Vec<ExclusivePanel>) -> Result<(), Error> {
        let bindings = self.wire.lending()?;
        if sources.len() != bindings.max_bar_sources as usize
            || !bindings.lending.sources.is_empty()
        {
            return Err(Error::Protocol("pixel sources do not fit Limits"));
        }
        let source = |source| Source {
            pixels: PanelLoans::new(source),
            painting: None,
            ended: None,
        };
        bindings.lending.sources = sources.into_iter().map(source).collect();
        Ok(())
    }

    /// Lends the caller the source of this bar or popout, as large as its
    /// picture. The source is not free for another target until
    /// [`offer_pixels`](Self::offer_pixels) or
    /// [`abort_pixels`](Self::abort_pixels) takes it back. Dropping the
    /// fill loses the source for good.
    ///
    /// # Errors
    /// `QueueSaturated` while the source is in use, its last loan was not taken
    /// from [`take_ended_loan`](Self::take_ended_loan), or Session holds both
    /// pictures of this target. `InvalidArgument` if no current `SP2D` row
    /// allows a picture for this allocation.
    pub fn paint_pixels(&mut self, allocation_id: u64) -> Result<OwnedRingSlotFill, Error> {
        let bindings = self.wire.lending()?;
        let lending = &mut bindings.lending;
        let record = bindings.client.record().ok_or(CHANGED)?;
        let (at, source, target) = row(record, allocation_id).ok_or(CHANGED)?;
        if lending.loans.is_stale(record, at) {
            return Err(CHANGED);
        }
        let named = lending.loans.name(record, at).is_some();
        let open = lending.loans.loan(source as u32 + 1).is_some();
        let source = lending.sources.get_mut(source).ok_or(CHANGED)?;
        if !named || open || source.painting.is_some() || source.ended.is_some() {
            return Err(Error::QueueSaturated);
        }
        let fill = source.pixels.lend(target.1).ok_or(CHANGED)?;
        source.painting = Some(target);
        Ok(fill)
    }

    /// Takes a painted source back without an offer.
    ///
    /// # Errors
    /// A fill that no source of this connection has lent.
    pub fn abort_pixels(&mut self, fill: &mut OwnedRingSlotFill) -> Result<(), Error> {
        let sources = &mut self.wire.lending()?.lending.sources;
        let mut lent = sources
            .iter_mut()
            .filter(|source| source.pixels.has_lent(fill));
        let source = lent.next().ok_or(CHANGED)?;
        source.pixels.reclaim(fill);
        source.painting = None;
        Ok(())
    }

    /// Offers the whole painted picture to Session, and gives the number of the
    /// offer and the resource that the picture is from now on. The end of this
    /// loan comes from [`take_ended_loan`](Self::take_ended_loan).
    ///
    /// # Errors
    /// `QueueSaturated` if another offer has no answer yet or Session holds too
    /// many pictures: try again with the same fill. `InvalidArgument` if the
    /// target has changed since it was painted: abort, and paint again.
    pub fn offer_pixels(
        &mut self,
        fill: &mut OwnedRingSlotFill,
    ) -> Result<(u64, ContentResourceId), Error> {
        let wire = &mut self.wire;
        let bindings = wire.lending()?;
        let fid = bindings.pull_fid().ok_or(Error::QueueSaturated)?;
        let lending = &mut bindings.lending;
        let record = bindings.client.record().ok_or(CHANGED)?;
        let sources = &mut lending.sources;
        let source = sources
            .iter_mut()
            .find(|source| source.pixels.has_lent(fill));
        let source = source.ok_or(CHANGED)?;
        let painted = source.painting.ok_or(CHANGED)?;
        let found = row(record, painted.0.id).filter(|(_, _, target)| *target == painted);
        let (at, ..) = found.ok_or(CHANGED)?;
        let resource = lending
            .loans
            .name(record, at)
            .ok_or(Error::QueueSaturated)?;
        let offer = lending.loans.start(record, at, resource);
        let offer = offer.ok_or(Error::QueueSaturated)?;
        source.pixels.reclaim(fill);
        source.painting = None;
        let packet = offer.encode()?;
        let tag = wire.pipeline.write(fid, 0, &packet)?;
        self.wire.lending()?.lending.write = Some((tag, offer.number));
        Ok((offer.number, resource))
    }

    /// The next loan that is over, without socket I/O.
    ///
    /// # Errors
    /// The connection has ended. Its open loans do not end any more.
    pub fn take_ended_loan(&mut self) -> Result<Option<EndedLoan>, Error> {
        Ok(self.wire.lending()?.lending.take_end())
    }
}
