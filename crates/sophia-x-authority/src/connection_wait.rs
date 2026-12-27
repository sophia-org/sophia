//! Waiting without sleeping, for connections that must stay cancellable.
//!
//! A connection that sleeps observes nothing: not the peer leaving, not a
//! revocation that should cancel what it awaits, not the completion it awaits.
//! The primitives here let a paused connection wait on all three at once, in
//! one `poll`.

use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};

/// Flags that mean the peer is gone rather than merely quiet.
const DEPARTED: PollFlags = PollFlags::HUP.union(PollFlags::ERR).union(PollFlags::NVAL);

/// How long a wait sleeps before it looks whether its peer has gone, where
/// `poll` would not say so by itself.
///
/// It bounds how long a worker outlives such a peer, and costs two short polls
/// a second for each one that waits.
const PEER_LOOK_INTERVAL: Duration = Duration::from_secs(1);

/// A wake source that can share a `poll` set with a connection's socket.
///
/// An ordinary channel cannot be polled alongside a descriptor, so a connection
/// waiting on one would have to choose between noticing a completion and
/// noticing that its peer left. This notices both.
#[derive(Debug)]
pub struct ConnectionNotifier {
    descriptor: Arc<OwnedFd>,
    /// The end of the connection this notifier waits for, if it has one.
    end: Option<ConnectionEnd>,
}

impl ConnectionNotifier {
    pub fn new() -> io::Result<Self> {
        let descriptor = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        Ok(Self {
            descriptor: Arc::new(descriptor),
            end: None,
        })
    }

    /// A handle a registry can keep without keeping the waiter alive.
    ///
    /// Registries outlive individual connections, so holding a strong
    /// reference would pin every departed connection's descriptor until the
    /// namespace itself went away.
    pub fn subscription(&self) -> NotifierSubscription {
        NotifierSubscription {
            descriptor: Arc::downgrade(&self.descriptor),
        }
    }

    fn has_ended(&self) -> bool {
        self.end.as_ref().is_some_and(ConnectionEnd::has_ended)
    }

    fn drain(&self) {
        let mut counter = [0u8; 8];
        let _ = rustix::io::read(&*self.descriptor, &mut counter);
    }
}

/// A registry's reference to one waiter.
#[derive(Clone, Debug)]
pub struct NotifierSubscription {
    descriptor: Weak<OwnedFd>,
}

impl NotifierSubscription {
    fn is_same(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.descriptor, &other.descriptor)
    }

    /// Wake the subscriber, reporting whether it is still worth keeping.
    ///
    /// A subscriber whose descriptor has gone, or which can no longer carry a
    /// wake, is not one this registry can serve.
    pub fn notify(&self) -> bool {
        match self.descriptor.upgrade() {
            Some(descriptor) => notify_descriptor(&descriptor),
            None => false,
        }
    }

    fn is_live(&self) -> bool {
        self.descriptor.strong_count() > 0
    }
}

/// Everyone waiting on one shared condition.
#[derive(Clone, Debug, Default)]
pub struct NotifierRegistry {
    subscribers: Vec<NotifierSubscription>,
}

impl NotifierRegistry {
    /// Subscribe a waiter, at most once.
    ///
    /// A connection that wakes, finds the condition still unmet and parks
    /// again would otherwise add an entry per round, so a client blocked
    /// across many wakes would grow the list without bound.
    pub fn register(&mut self, notifier: &ConnectionNotifier) {
        self.subscribe(notifier.subscription());
    }

    pub(crate) fn subscribe(&mut self, subscription: NotifierSubscription) {
        // Pruning here as well as on wake matters when the wake never comes:
        // a grab held indefinitely across many connect-and-depart cycles would
        // otherwise accumulate one dead entry per cycle, since `notify_all`
        // is the only other thing that clears them.
        self.subscribers.retain(NotifierSubscription::is_live);
        if self
            .subscribers
            .iter()
            .any(|existing| existing.is_same(&subscription))
        {
            return;
        }
        self.subscribers.push(subscription);
    }

    /// Wake every live subscriber and forget the departed ones.
    ///
    /// Pruning here rather than on disconnect means a connection that dies
    /// without unregistering costs one dead entry until the next wake, not a
    /// permanent leak.
    pub fn notify_all(&mut self) {
        self.subscribers.retain(NotifierSubscription::notify);
    }

    pub fn subscriber_count(&self) -> usize {
        self.subscribers.len()
    }
}

/// The server's own word that it has ended a connection.
///
/// Shutting the socket down is not enough to reach a waiter: whether `poll`
/// then reports a hangup depends on the host. Whoever ends the connection says
/// so here, and every wait on a notifier made here ends with `Departed`.
#[derive(Clone, Debug, Default)]
pub struct ConnectionEnd(Arc<ConnectionEndState>);

#[derive(Debug, Default)]
struct ConnectionEndState {
    ended: AtomicBool,
    waiters: Mutex<NotifierRegistry>,
}

impl ConnectionEnd {
    /// A notifier whose waits also end when this connection does.
    ///
    /// It is registered before any wait can read the mark, and `end` sets the
    /// mark before it reads the waiters, so one of the two always sees the
    /// other.
    pub fn notifier(&self) -> io::Result<ConnectionNotifier> {
        let notifier = ConnectionNotifier {
            end: Some(self.clone()),
            ..ConnectionNotifier::new()?
        };
        self.waiters().register(&notifier);
        Ok(notifier)
    }

    pub fn end(&self) {
        self.0.ended.store(true, Ordering::Release);
        self.waiters().notify_all();
    }

    fn has_ended(&self) -> bool {
        self.0.ended.load(Ordering::Acquire)
    }

    fn waiters(&self) -> std::sync::MutexGuard<'_, NotifierRegistry> {
        self.0
            .waiters
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a failed wake write means for the waiter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeAttempt {
    /// The write delivered nothing and must be repeated. Treating this as
    /// success loses the wake outright, and nothing else will raise it.
    Retry,
    /// A wake is pending, whether this write added to the counter or found it
    /// already saturated.
    Pending,
    /// The descriptor cannot carry a wake at all.
    Unusable,
}

/// Classify a wake write failure.
///
/// Only saturation means the wake is already accounted for. Reading every
/// other error that way -- which an ignored result does -- silently converts a
/// lost wake into a connection parked forever, because this wait has no
/// backstop timer.
pub fn wake_attempt(error: rustix::io::Errno) -> WakeAttempt {
    match error {
        rustix::io::Errno::INTR => WakeAttempt::Retry,
        // An eventfd counter one short of overflowing refuses further adds.
        // A waiter reading it will still see a nonzero count, so the wake it
        // needed is already there.
        rustix::io::Errno::AGAIN => WakeAttempt::Pending,
        _ => WakeAttempt::Unusable,
    }
}

/// Drive one wake to a conclusion, reporting whether it is pending.
///
/// The write is a parameter because an interrupted one must be repeated, and a
/// signal cannot be provoked on demand from a test. Scripting the attempts is
/// the only way the retry itself is observable rather than merely asserted.
pub fn deliver_wake(mut write_once: impl FnMut() -> Result<usize, rustix::io::Errno>) -> bool {
    loop {
        match write_once() {
            Ok(_) => return true,
            Err(error) => match wake_attempt(error) {
                WakeAttempt::Retry => continue,
                WakeAttempt::Pending => return true,
                WakeAttempt::Unusable => return false,
            },
        }
    }
}

/// Raise a wake, reporting whether the descriptor can still carry one.
fn notify_descriptor(descriptor: &OwnedFd) -> bool {
    deliver_wake(|| rustix::io::write(descriptor, &1u64.to_ne_bytes()))
}

/// Why a wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionWake {
    /// The notifier fired: an acceptance, a completion, or a revocation.
    Notified,
    /// The peer is fully gone, or the server has ended the connection.
    /// Whatever was awaited is moot.
    Departed,
    /// The deadline arrived with nothing else to report.
    Deadline,
}

/// A cancellable wait on one connection's socket.
pub struct ConnectionWait<'fd> {
    stream: BorrowedFd<'fd>,
    notifier: &'fd ConnectionNotifier,
    half_closed: bool,
    /// How many times `poll` has returned during this wait.
    ///
    /// The latch below has no effect on any outcome -- a wait that spun on a
    /// permanently set `POLLRDHUP` would still end for the same reason, just
    /// after burning a core to get there. Counting rounds is what makes the
    /// difference observable, and therefore testable.
    poll_rounds: u32,
}

impl<'fd> ConnectionWait<'fd> {
    pub fn new(stream: BorrowedFd<'fd>, notifier: &'fd ConnectionNotifier) -> Self {
        Self {
            stream,
            notifier,
            half_closed: false,
            poll_rounds: 0,
        }
    }

    /// Whether the peer has closed its writing half.
    ///
    /// This is not a reason to stop. Bytes the peer already sent remain
    /// buffered, and it is still entitled to replies for them.
    pub fn half_closed(&self) -> bool {
        self.half_closed
    }

    pub fn poll_rounds(&self) -> u32 {
        self.poll_rounds
    }

    /// Wait until the notifier fires, the peer departs, or `deadline` passes.
    ///
    /// `POLLIN` on the stream is deliberately not a wake reason. With ingress
    /// paused, ordinary unread pipelined bytes keep it set, so a wait that
    /// included it would return at once and forever without the peer having
    /// done anything. Departure is concluded from the hangup flags instead,
    /// which is also the only way to tell a peer that left from one that is
    /// merely talkative.
    pub fn wait_until(&mut self, deadline: Option<Instant>) -> io::Result<ConnectionWake> {
        loop {
            if self.notifier.has_ended() {
                return Ok(ConnectionWake::Departed);
            }
            let remaining = match deadline {
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return Ok(ConnectionWake::Deadline);
                    }
                    Some(deadline - now)
                }
                None => None,
            };

            // `POLLRDHUP` stays set once the peer half-closes, so keeping
            // interest in it past the first sighting would spin this loop for
            // as long as the wait lasts. It is recorded once and dropped.
            let interest = if self.half_closed {
                PollFlags::empty()
            } else {
                PollFlags::RDHUP
            };
            // Not every host reports a hangup to an empty interest, so the wait
            // then sleeps in steps and looks for itself after each. The look
            // answers only `Departed`: a wake that never came still hangs here
            // instead of turning into a slow poll of the caller's condition.
            let looks = interest.is_empty()
                && remaining.is_none_or(|remaining| remaining > PEER_LOOK_INTERVAL);
            let timeout = if looks {
                Some(PEER_LOOK_INTERVAL)
            } else {
                remaining
            };
            let stream = self.stream;
            let notifier = self.notifier.descriptor.as_fd();
            let mut descriptors = [
                PollFd::new(&stream, interest),
                PollFd::new(&notifier, PollFlags::IN),
            ];

            self.poll_rounds = self.poll_rounds.saturating_add(1);
            let ready = match poll(&mut descriptors, timeout.map(timespec_of).as_ref()) {
                Ok(ready) => ready,
                Err(rustix::io::Errno::INTR) => continue,
                Err(error) => return Err(error.into()),
            };
            let stream_events = descriptors[0].revents();
            let notifier_events = descriptors[1].revents();

            if stream_events.intersects(DEPARTED) {
                return Ok(ConnectionWake::Departed);
            }
            if notifier_events.intersects(PollFlags::IN) {
                self.notifier.drain();
                if self.notifier.has_ended() {
                    return Ok(ConnectionWake::Departed);
                }
                return Ok(ConnectionWake::Notified);
            }
            if notifier_events.intersects(DEPARTED) {
                // This descriptor is the server's own, so its failure is a
                // local fault and not the peer departing. Reporting it as
                // departure would retire a connection whose client is fine.
                return Err(io::Error::other(
                    "the wake notifier failed, so revocation can no longer be observed",
                ));
            }
            if stream_events.contains(PollFlags::RDHUP) {
                self.half_closed = true;
                continue;
            }
            if ready == 0 {
                if !looks {
                    return Ok(ConnectionWake::Deadline);
                }
                if self.peer_has_gone()? {
                    return Ok(ConnectionWake::Departed);
                }
            }
        }
    }

    /// Asked for `POLLOUT`, every host reports the hangup of a socket that is
    /// closed in both directions, and none does while the peer has only closed
    /// its writing half.
    fn peer_has_gone(&mut self) -> io::Result<bool> {
        let mut descriptor = [PollFd::new(&self.stream, PollFlags::OUT)];
        self.poll_rounds = self.poll_rounds.saturating_add(1);
        match poll(&mut descriptor, Some(&timespec_of(Duration::ZERO))) {
            Ok(_) => Ok(descriptor[0].revents().intersects(DEPARTED)),
            Err(rustix::io::Errno::INTR) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

fn timespec_of(duration: Duration) -> Timespec {
    Timespec {
        tv_sec: i64::try_from(duration.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: duration.subsec_nanos().into(),
    }
}
