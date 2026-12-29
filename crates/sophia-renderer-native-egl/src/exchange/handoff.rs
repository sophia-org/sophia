//! One outgoing handle per charged source. Only a kernel-paired side
//! channel for the supervised panel can reach this worker. Recheck the
//! live launch before charging and immediately before the only send.
use super::{AtomicBool, Layout, Ordering, Reservation};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
#[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
use sophia_linux_peer::panel_sheet::Recipient;
#[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
pub use sophia_linux_peer::panel_sheet::Supervision;
use std::io::IoSlice;
use std::mem::MaybeUninit;
use std::os::fd::BorrowedFd;
#[cfg(test)]
use std::os::unix::net::UnixStream;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

/// A live comparison with the descriptor submitted by this worker.
/// Nothing is recorded for a cancelled, short or failed send. This has
/// no authority outside this loan and carries no descriptor of its own.
pub struct Delivery {
    sent: Arc<OnceLock<(u64, u64)>>,
    live: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl Delivery {
    pub fn matches(&self, device: u64, inode: u64) -> bool {
        self.sent.get() == Some(&(device, inode)) && (self.live)()
    }
}

pub struct Endpoint {
    sent: Arc<OnceLock<(u64, u64)>>,
    socket: Socket,
    layout: Layout,
}

enum Socket {
    #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
    Paired(Recipient),
    #[cfg(test)]
    Fixture(UnixStream),
}

impl Endpoint {
    pub fn delivery(&self) -> Delivery {
        let live = match &self.socket {
            #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
            Socket::Paired(peer) => peer.launch_check(),
            #[cfg(test)]
            Socket::Fixture(_) => Arc::new(|| true) as Arc<dyn Fn() -> bool + Send + Sync>,
            #[cfg(not(any(test, all(target_pointer_width = "64", target_has_atomic = "64"))))]
            _ => unreachable!(),
        };
        Delivery {
            sent: self.sent.clone(),
            live,
        }
    }

    #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
    pub fn supervised(peer: Recipient, layout: Layout) -> Self {
        Self {
            socket: Socket::Paired(peer),
            sent: Arc::default(),
            layout,
        }
    }

    fn checked(&self) -> Option<BorrowedFd<'_>> {
        match &self.socket {
            #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
            Socket::Paired(peer) => peer.checked_socket().ok(),
            #[cfg(test)]
            Socket::Fixture(socket) => Some(std::os::fd::AsFd::as_fd(socket)),
            #[cfg(not(any(test, all(target_pointer_width = "64", target_has_atomic = "64"))))]
            _ => None,
        }
    }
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
            || endpoint.checked().is_none()
            || cancelled()
        {
            return false;
        }
        // From this point even an interrupted, refused or short send costs
        // the whole source. There is no retry or authority to undo the debit.
        if !self.reservation.retain_source(self.layout.bytes) || cancelled() {
            return false;
        }
        let Ok(stat) = rustix::fs::fstat(self.source) else {
            return false;
        };
        let identity = super::Source {
            dev: stat.st_dev,
            ino: stat.st_ino,
            bytes: self.layout.bytes,
        };
        if !self.reservation.register_source(identity, until) || cancelled() {
            return false;
        }
        Charged {
            source: self.source,
            endpoint,
        }
        .send(identity, stop, until)
    }
}

impl Charged<'_> {
    fn send(self, registered: super::Source, stop: &AtomicBool, until: Instant) -> bool {
        // Borrow the exact retained object across fstat and sendmsg.
        // A successful debit alone never publishes a delivery.
        let Ok(source) = rustix::fs::fstat(self.source) else {
            return false;
        };
        if (source.st_dev, source.st_ino) != (registered.dev, registered.ino) {
            return false;
        }
        let rights = [self.source];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = SendAncillaryBuffer::new(&mut space);
        if !ancillary.push(SendAncillaryMessage::ScmRights(&rights)) {
            return false;
        }
        let Some(socket) = self.endpoint.checked() else {
            return false;
        };
        if stop.load(Ordering::Acquire) || Instant::now() >= until {
            return false;
        }
        matches!(
            sendmsg(
                socket,
                &[IoSlice::new(b"S")],
                &mut ancillary,
                SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
            ),
            Ok(1)
        ) && self
            .endpoint
            .sent
            .set((source.st_dev, source.st_ino))
            .is_ok()
    }
}

#[cfg(test)]
#[path = "../../tests/support/exchange_handoff.rs"]
mod tests;
