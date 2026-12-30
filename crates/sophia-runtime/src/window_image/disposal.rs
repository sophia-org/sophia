//! A published mapping can outlive the connection and the renderer can
//! own the last reference. Reserve its return path before mapping it.
//! Ordinary reuse through reclaim() keeps the same ticket and bytes.
use super::{ImageBytes, Place, Reservation, WindowImageStorage};
use sophia_linux_peer::{ResidentPixels, ResidentReserveError};
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};

// A private service limit, independent of dimensions and output count.
// Never allocate more return places in response to a frame.
const PLACES: usize = 64;

enum Command {
    Return(Locked),
    #[cfg(any(test, feature = "test-support"))]
    Fence(SyncSender<()>),
}

struct Sink {
    sender: SyncSender<Command>,
    available: AtomicUsize,
    fault: AtomicU8,
}

const START: u8 = 1;
const FULL: u8 = 2;
const GONE: u8 = 3;
const UNMAP: u8 = 4;
const REPORTED: u8 = 5;

impl Sink {
    fn fail(&self, code: u8) {
        // Only record the first failure. Never call a logger on the
        // dropping thread and never clear the refusal when it is read.
        let _ = self
            .fault
            .compare_exchange(0, code, Ordering::Release, Ordering::Relaxed);
    }
}

pub(crate) struct Worker(Arc<Sink>);
pub(crate) struct Ticket(Arc<Sink>);

impl Worker {
    fn channel(capacity: usize) -> (Self, Receiver<Command>) {
        // The extra cell is for the isolated test's single fence.
        let (sender, receiver) = sync_channel(capacity);
        (
            Self(Arc::new(Sink {
                sender,
                available: AtomicUsize::new(PLACES),
                fault: AtomicU8::new(0),
            })),
            receiver,
        )
    }

    pub(crate) fn start() -> Self {
        let (worker, receiver) =
            Self::channel(PLACES + usize::from(cfg!(any(test, feature = "test-support"))));
        // Only owners and outstanding tickets retain senders. Once the
        // last disappears, recv returns and the worker exits on its own.
        if std::thread::Builder::new()
            .name("pixel-release".into())
            .spawn(move || drain(receiver))
            .is_err()
        {
            worker.0.fail(START);
        }
        worker
    }

    pub(crate) fn take_fault(&self) -> Option<&'static str> {
        let reason = self
            .0
            .fault
            .try_update(Ordering::AcqRel, Ordering::Acquire, |state| {
                (state != 0 && state != REPORTED).then_some(REPORTED)
            })
            .ok()?;
        Some(match reason {
            START => "worker_start",
            FULL => "queue_full",
            GONE => "worker_gone",
            UNMAP => "unmap",
            _ => unreachable!(),
        })
    }

    pub(crate) fn reserve(&self) -> Option<Ticket> {
        if self.0.fault.load(Ordering::Acquire) != 0 {
            return None;
        }
        self.0
            .available
            .try_update(Ordering::AcqRel, Ordering::Relaxed, |n| n.checked_sub(1))
            .ok()
            .map(|_| Ticket(self.0.clone()))
    }

    // Isolated tests only, after the producers and readers in question
    // have returned. Never used by the application, owner or renderer.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn check_disposals(&self) {
        let (tx, rx) = sync_channel(1);
        assert!(self.0.sender.try_send(Command::Fence(tx)).is_ok());
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .expect("release worker stalled");
        assert_eq!(self.0.fault.load(Ordering::Acquire), 0);
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.0.available.fetch_add(1, Ordering::Release);
    }
}

// The destination never outlives its debit. Even a partly prepared pair
// needs a checked release, including when the second reservation fails.
// The helper can outlive a failed connection. Park either retired
// mapping, its charge and its pin until the exact child is reaped.
// The renderer still only enqueues a return. Neither release order waits
// for the other process, nor does teardown block the disposal worker.
#[cfg(all(
    feature = "experimental-resident-transfer",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[derive(Clone)]
pub(crate) struct Quarantine(Arc<std::sync::Mutex<Option<Vec<Locked>>>>);

#[cfg(all(
    feature = "experimental-resident-transfer",
    target_os = "linux",
    target_arch = "x86_64"
))]
impl Quarantine {
    pub(crate) fn new(images: usize) -> Self {
        Self(Arc::new(std::sync::Mutex::new(Some(Vec::with_capacity(
            images,
        )))))
    }
    pub(crate) fn reaped(self) {
        let held = self.0.lock().expect("intake retirement").take();
        drop(held);
    }
}

struct Mapping {
    #[cfg(all(
        feature = "experimental-resident-transfer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    quarantine: Option<Quarantine>,
    pixels: ResidentPixels,
    reservation: Reservation,
    ticket: Ticket,
}

impl Ticket {
    fn unconfirmed(&self, reservation: Reservation) {
        self.0.fail(UNMAP);
        // The mapping is no longer accessible. Never retry unmap at a
        // possibly reused address. Neither the byte nor image limit gets
        // credit. The sender itself can still go away on owner shutdown.
        std::mem::forget(reservation);
    }
}

/// An unpublished or reclaimed image belongs to the transfer owner.
/// Only the last reader of a published image must defer the release.
pub(super) struct Locked(Option<Mapping>);

impl Locked {
    pub(super) fn reserve(
        reservation: Reservation,
        ticket: Ticket,
        prepare: impl FnOnce() -> Result<ResidentPixels, ResidentReserveError>,
    ) -> Result<Self, crate::private_transfer::Failure> {
        use crate::private_transfer::Failure;
        match prepare() {
            Ok(pixels) => Ok(Self(Some(Mapping {
                #[cfg(all(
                    feature = "experimental-resident-transfer",
                    target_os = "linux",
                    target_arch = "x86_64"
                ))]
                quarantine: None,
                pixels,
                reservation,
                ticket,
            }))),
            Err(ResidentReserveError::Refused(_)) => Err(Failure::Unbacked),
            Err(ResidentReserveError::Unreleased(_)) => {
                ticket.unconfirmed(reservation);
                Err(Failure::Unbacked)
            }
        }
    }

    fn release_with(&mut self, unmap: impl FnOnce(ResidentPixels) -> std::io::Result<()>) {
        if let Some(mapping) = self.0.take()
            && unmap(mapping.pixels).is_err()
        {
            mapping.ticket.unconfirmed(mapping.reservation);
        }
    }

    #[cfg(all(
        feature = "experimental-resident-transfer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(super) fn protect(&mut self, quarantine: Quarantine) {
        self.0.as_mut().expect("live mapping").quarantine = Some(quarantine);
    }

    pub(super) fn pixels(&self) -> &ResidentPixels {
        &self.0.as_ref().expect("live mapping").pixels
    }
    pub(super) fn pixels_mut(&mut self) -> &mut ResidentPixels {
        &mut self.0.as_mut().expect("live mapping").pixels
    }
    pub(super) fn place(&self) -> &Place {
        &self.0.as_ref().expect("live mapping").reservation.place
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        #[cfg(all(
            feature = "experimental-resident-transfer",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if let Some(held) = self.0.as_mut().and_then(|m| m.quarantine.take())
            && let Some(waiting) = held.0.lock().expect("intake retirement").as_mut()
        {
            waiting.push(Self(self.0.take()));
            return;
        }
        self.release_with(ResidentPixels::release);
    }
}

pub(super) struct Published(Option<WindowImageStorage>);

impl Published {
    pub(super) fn new(storage: WindowImageStorage) -> Self {
        Self(Some(storage))
    }

    pub(super) fn reuse(mut self) -> WindowImageStorage {
        self.0.take().expect("unique published image")
    }
}

impl Deref for Published {
    type Target = WindowImageStorage;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref().expect("published image")
    }
}

impl Drop for Published {
    fn drop(&mut self) {
        let Some(storage) = self.0.take() else {
            return;
        };
        let ImageBytes::Locked(locked) = storage.bytes else {
            return;
        };
        let sink = locked
            .0
            .as_ref()
            .expect("reserved before mapping")
            .ticket
            .0
            .clone();
        // Each enqueued return owns one unique ticket until its bytes
        // are gone. No wait for queue room, worker, or kernel unmap.
        if let Err(error) = sink.sender.try_send(Command::Return(locked)) {
            // A broken internal invariant or dead worker must never
            // unblock more allocations or unmap on this caller.
            let (cause, job) = match error {
                TrySendError::Full(job) => (FULL, job),
                TrySendError::Disconnected(job) => (GONE, job),
            };
            sink.fail(cause);
            // A failed return leaves the pages, debit and window place
            // together until process exit. Release the channel handle so
            // that the worker can still exit. No new admission can follow.
            match job {
                Command::Return(mut locked) => {
                    let mapping = locked.0.take().expect("unqueued mapping");
                    std::mem::forget(mapping.pixels);
                    std::mem::forget(mapping.reservation);
                }
                #[cfg(any(test, feature = "test-support"))]
                Command::Fence(_) => unreachable!(),
            }
        }
    }
}

fn drain(receiver: Receiver<Command>) {
    while let Ok(command) = receiver.recv() {
        match command {
            Command::Return(locked) => drop(locked),
            #[cfg(any(test, feature = "test-support"))]
            Command::Fence(tx) => {
                let _ = tx.try_send(());
            }
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../../tests/support/resident_disposal.rs"]
mod tests;
