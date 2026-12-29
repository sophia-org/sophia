use std::sync::mpsc::{SendError, SyncSender, TrySendError};

/// A queue into a worker that sleeps until rung.
///
/// Session holds the notifying sender for every such worker. Helpers take this
/// rather than a concrete type so a bare channel, which the worker keeps
/// polling, still drives them in isolation.
pub(super) trait SessionSender<T> {
    /// Capacity returned in a separate response queue; wake without a command.
    /// Bare-channel fixtures use polling and need no notification.
    fn notify_capacity(&self) {}
    fn send(&self, value: T) -> Result<(), SendError<T>>;
    fn try_send(&self, value: T) -> Result<(), TrySendError<T>>;
}

impl<T> SessionSender<T> for SyncSender<T> {
    fn send(&self, value: T) -> Result<(), SendError<T>> {
        SyncSender::send(self, value)
    }

    fn try_send(&self, value: T) -> Result<(), TrySendError<T>> {
        SyncSender::try_send(self, value)
    }
}

impl<T> SessionSender<T> for sophia_wake::SignalSender<T> {
    fn notify_capacity(&self) {
        self.notify();
    }
    fn send(&self, value: T) -> Result<(), SendError<T>> {
        sophia_wake::SignalSender::send(self, value)
    }

    fn try_send(&self, value: T) -> Result<(), TrySendError<T>> {
        sophia_wake::SignalSender::try_send(self, value)
    }
}
