//! The owner never waits. Only the copy worker sleeps on the reply.
use super::{Endpoint, Layout};
use sophia_wake::Notifier;
use std::sync::{
    Arc, Weak,
    mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
};
use std::time::Instant;

type Reply = SyncSender<Option<Endpoint>>;

/// Keep this alive through the worker taking the reply. Drop cancels the opening.
pub struct Opening {
    requests: Receiver<(Layout, Instant)>,
    reply: Option<Arc<Reply>>,
}

pub struct Request {
    layout: Layout,
    until: Instant,
    reply: Weak<Reply>,
}

pub(super) struct Worker {
    send: SyncSender<(Layout, Instant)>,
    receive: Receiver<Option<Endpoint>>,
    owner: Weak<Reply>,
    wake: Notifier,
}

pub(super) fn channel(wake: Notifier) -> (Opening, Worker) {
    let (send, requests) = sync_channel(1);
    let (reply, receive) = sync_channel(1);
    let reply = Arc::new(reply);
    let owner = Arc::downgrade(&reply);
    (
        Opening {
            requests,
            reply: Some(reply),
        },
        Worker {
            send,
            receive,
            owner,
            wake,
        },
    )
}

impl Worker {
    pub(super) fn wait(self, layout: Layout, until: Instant) -> Option<Endpoint> {
        if Instant::now() >= until || self.owner.strong_count() == 0 {
            return None;
        }
        self.send.try_send((layout, until)).ok()?;
        drop(self.send);
        self.wake.notify();
        let remaining = until.checked_duration_since(Instant::now())?;
        let endpoint = self.receive.recv_timeout(remaining).ok()??;
        self.owner.upgrade()?;
        (Instant::now() < until).then_some(endpoint)
    }
}

impl Opening {
    /// Empty is pending. Disconnected ends this opening's request stream.
    pub fn try_take(&mut self) -> Result<Request, TryRecvError> {
        let reply = self.reply.as_ref().ok_or(TryRecvError::Disconnected)?;
        let (layout, until) = self.requests.try_recv()?;
        if Instant::now() >= until {
            self.stop();
            return Err(TryRecvError::Disconnected);
        }
        Ok(Request {
            layout,
            until,
            reply: Arc::downgrade(reply),
        })
    }

    /// Stop or drop alongside Lane::stop, even with an outstanding request.
    pub fn stop(&mut self) {
        self.reply = None;
    }
}

impl Request {
    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn until(&self) -> Instant {
        self.until
    }

    /// Queue once after checking live authority. EGL checks the endpoint's
    /// exact layout and the lane stop flag before charging the source.
    pub fn reply(mut self, endpoint: Endpoint) -> bool {
        Instant::now() < self.until && self.answer(Some(endpoint))
    }

    fn answer(&mut self, endpoint: Option<Endpoint>) -> bool {
        std::mem::take(&mut self.reply)
            .upgrade()
            .is_some_and(|reply| reply.try_send(endpoint).is_ok())
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        self.answer(None);
    }
}
