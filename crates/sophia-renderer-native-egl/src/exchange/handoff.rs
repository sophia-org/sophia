//! Once-only loan from the clear worker. There is no public constructor
//! for an admitted endpoint and no way to extract the source handle.
use super::{AtomicBool, Layout, Ordering, Reservation};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::io::IoSlice;
use std::mem::MaybeUninit;
use std::os::fd::BorrowedFd;
use std::os::unix::net::UnixStream;
use std::time::Instant;

pub struct Endpoint {
    socket: UnixStream,
    layout: Layout,
}

pub(crate) struct Loan<'a> {
    pub(crate) source: BorrowedFd<'a>,
    pub(crate) layout: Layout,
    pub(crate) reservation: &'a mut dyn Reservation,
}

struct Charged<'a> {
    source: BorrowedFd<'a>,
    endpoint: Endpoint,
}

impl Loan<'_> {
    pub(crate) fn deliver(self, endpoint: Endpoint, stop: &AtomicBool, until: Instant) -> bool {
        let cancelled = || stop.load(Ordering::Acquire) || Instant::now() >= until;
        if endpoint.layout != self.layout
            || !self.layout.fits(self.reservation.bytes())
            || cancelled()
        {
            return false;
        }
        // From this point even an interrupted, refused or short send costs
        // the whole source. There is no retry or authority to undo the debit.
        if !self.reservation.retain_source(self.layout.bytes) || cancelled() {
            return false;
        }
        Charged {
            source: self.source,
            endpoint,
        }
        .send()
    }
}

impl Charged<'_> {
    fn send(self) -> bool {
        let rights = [self.source];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = SendAncillaryBuffer::new(&mut space);
        if !ancillary.push(SendAncillaryMessage::ScmRights(&rights)) {
            return false;
        }
        matches!(
            sendmsg(
                &self.endpoint.socket,
                &[IoSlice::new(b"S")],
                &mut ancillary,
                SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
            ),
            Ok(1)
        )
    }
}

#[cfg(test)]
#[path = "../../tests/support/exchange_handoff.rs"]
mod tests;
