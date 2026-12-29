//! One pre-funded sheet on a dedicated renderer thread. No frame context,
//! source handle, socket or application grant is accepted by this owner.
//! A successful clear only permits the worker to continue setup.
use sophia_wake::Notifier;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    io,
    mem::ManuallyDrop,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const PROBE: Duration = Duration::from_millis(4);
const LIMIT: Duration = Duration::from_secs(2);
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Only for a dedicated, explicit linear, single XRGB8888 plane at offset zero.
/// The renderer supplies the full allocator extent independently of row geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bytes: u64,
}
impl Layout {
    pub fn fits(self, reservation: u64) -> bool {
        self.width != 0
            && self.height != 0
            && self.pitch.is_multiple_of(4)
            && self.width <= self.pitch / 4
            && u64::from(self.pitch) * u64::from(self.height) <= self.bytes
            && self.bytes <= reservation.min(MAX_BYTES)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observation {
    Pending,
    Complete,
    Failed,
}
#[derive(Debug)]
pub struct Uncertain;

/// One non-recoverable claim for the lifetime of this Session process.
/// Claim before any reservation, device open or other setup. No reset API.
pub struct Attempt(());

static SPENT: AtomicBool = AtomicBool::new(false);

impl Attempt {
    pub fn take() -> Option<Self> {
        (!SPENT.swap(true, Ordering::AcqRel)).then_some(Self(()))
    }

    pub fn spent() -> bool {
        SPENT.load(Ordering::Acquire)
    }
}

/// Metadata of the retained source, read on the worker before handoff.
/// It identifies a comparison, never a capability to read or import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub dev: u64,
    pub ino: u64,
    pub bytes: u64,
}

/// The guard is the caller's actual debit and lives on the worker.
pub trait Reservation: Send + 'static {
    fn bytes(&self) -> u64;
    /// Commit the actual extent permanently before any possible send.
    /// A second commitment must fail, even if the first send failed.
    fn retain_source(&mut self, bytes: u64) -> bool;
    /// The login owner must acknowledge this exact retained object before
    /// its first possible export. Only the worker may wait, under setup's limit.
    fn register_source(&mut self, _source: Source, _until: Instant) -> bool {
        false
    }
}

/// Worker-local allocation and debit. Initialization is synchronous here.
/// A failed call may already have submitted work. All three stay together.
pub trait Clear {
    fn layout(&self) -> Layout;
    fn initialize(&mut self) -> Result<u64, Uncertain>;
    /// Return the reservation only after confirmed cleanup. On error the
    /// implementation retains both the debit and all unresolved objects.
    fn retire(self) -> Result<(), Uncertain>;
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum State {
    Pending,
    Ready,
    Requested,
    Continued,
    Unknown,
    Retired,
}

enum Event {
    Started,
    Ready,
    Unknown,
    Retired,
}
enum Command {
    Continue,
    Stop,
}

/// The two private queues belong to exactly one operation for their lifetime.
/// No join handle, driver value or callback that can destroy it reaches the owner.
pub struct ClearOwner {
    stopped: Arc<AtomicBool>,
    events: Receiver<Event>,
    commands: Option<SyncSender<Command>>,
    state: State,
    until: Instant,
    held: u64,
}

impl Drop for ClearOwner {
    fn drop(&mut self) {
        self.stop();
    }
}

impl ClearOwner {
    pub fn deadline(&self) -> Option<Instant> {
        matches!(self.state, State::Pending | State::Ready | State::Requested).then_some(self.until)
    }

    /// One reservation through the worker's entire lifetime. Never add this
    /// observation to the backing's own debit. Lending needs a separate hold.
    pub fn held(&self) -> u64 {
        self.held
    }

    pub fn stop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(commands) = self.commands.take() {
            let _ = commands.try_send(Command::Stop);
        }
        if self.state != State::Retired {
            self.state = State::Unknown;
        }
    }

    pub fn visit(&mut self, now: Instant) -> State {
        if self.deadline().is_some_and(|until| now >= until) {
            self.stop();
        }
        // Ready, Started and Retired are the maximum for the entire job.
        // Started is not a terminal event. Always drain coalesced retirements.
        for _ in 0..3 {
            if self.state == State::Retired {
                break;
            }
            match self.events.try_recv() {
                Ok(Event::Ready) if self.state == State::Pending => self.state = State::Ready,
                Ok(Event::Started) if self.state == State::Requested => {
                    self.state = State::Continued
                }
                Ok(Event::Retired) => {
                    self.commands = None;
                    self.held = 0;
                    self.state = State::Retired;
                }
                Ok(Event::Unknown) | Err(TryRecvError::Disconnected) => self.stop(),
                Ok(Event::Ready | Event::Started) => {}
                Err(TryRecvError::Empty) => break,
            }
        }
        self.state
    }

    /// True means queued. Only a worker acknowledgement moves to Continued.
    pub fn accept(&mut self, now: Instant) -> bool {
        if self.visit(now.max(Instant::now())) != State::Ready {
            return false;
        }
        let Some(commands) = self.commands.take() else {
            return false;
        };
        if commands.try_send(Command::Continue).is_err() {
            self.state = State::Unknown;
            return false;
        }
        self.state = State::Requested;
        true
    }
}

/// The factory builds the device and its charge on the worker. An Ok(None) result
/// certifies that no use was submitted and setup has released its reservation.
pub fn launch<D: Clear + 'static>(
    wake: Notifier,
    source_limit: u64,
    reserved: u64,
    allocate: impl FnOnce() -> Result<Option<D>, Uncertain> + Send + 'static,
    next: impl FnOnce(&mut D, &AtomicBool) -> Result<(), Uncertain> + Send + 'static,
) -> io::Result<ClearOwner> {
    if source_limit == 0
        || source_limit > MAX_BYTES
        || reserved < source_limit
        || reserved > 3 * MAX_BYTES
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let until = Instant::now() + LIMIT;
    let (send, events) = mpsc::sync_channel(3);
    let stopped = Arc::new(AtomicBool::new(false));
    let cancel = stopped.clone();
    let (commands, receive) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("sheet-clear".into())
        .spawn(move || {
            // Even an unwind must wake the owner after disconnect.
            struct Exit(Notifier);
            impl Drop for Exit {
                fn drop(&mut self) {
                    self.0.notify();
                }
            }
            let exit = Exit(wake);
            let replies = send;
            let publish = |event| {
                let delivered = replies.try_send(event).is_ok();
                exit.0.notify();
                delivered
            };
            let retired = |result: Result<(), Uncertain>| {
                publish(if result.is_ok() {
                    Event::Retired
                } else {
                    Event::Unknown
                });
            };
            let sheet = match allocate() {
                Ok(Some(sheet)) => sheet,
                Ok(None) => {
                    retired(Ok(()));
                    return;
                }
                Err(error) => {
                    retired(Err(error));
                    return;
                }
            };
            let layout = sheet.layout();
            if !layout.fits(source_limit)
                || Instant::now() >= until
                || !matches!(receive.try_recv(), Err(TryRecvError::Empty))
            {
                retired(sheet.retire());
                return;
            }
            // Once submission begins, even unwinding cannot free uncertain storage.
            // This single attempt has no queue of abandoned operations.
            let mut sheet = ManuallyDrop::new(sheet);
            if !matches!(sheet.initialize(), Ok(bytes) if bytes == layout.bytes) {
                publish(Event::Unknown);
                return;
            }
            let proceed = Instant::now() < until
                && matches!(receive.try_recv(), Err(TryRecvError::Empty))
                && publish(Event::Ready)
                && matches!(
                    receive.recv_timeout(until.saturating_duration_since(Instant::now())),
                    Ok(Command::Continue)
                );
            if proceed
                && Instant::now() < until
                && !cancel.load(Ordering::Acquire)
                && publish(Event::Started)
                && next(&mut sheet, &cancel).is_err()
            {
                publish(Event::Unknown);
                return;
            }
            // A panic or uncertainty in the continuation keeps its owner.
            retired(ManuallyDrop::into_inner(sheet).retire());
        })?;
    Ok(ClearOwner {
        stopped,
        events,
        commands: Some(commands),
        state: State::Pending,
        until,
        held: reserved,
    })
}

#[cfg(test)]
#[path = "../tests/support/exchange_start.rs"]
mod tests;

#[cfg(any(test, feature = "experimental-native-exchange"))]
pub(crate) mod initialize;

pub mod capture;

#[cfg(any(test, feature = "experimental-native-exchange"))]
pub(crate) mod copy_check;

#[cfg(any(test, feature = "experimental-native-exchange"))]
pub mod handoff;
