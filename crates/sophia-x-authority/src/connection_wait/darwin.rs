use super::{ConnectionNotifier, ConnectionWait, ConnectionWake};
use sophia_wake::Wake;
use std::io;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::time::Instant;

impl ConnectionNotifier {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            descriptor: Arc::new(Wake::new()?),
        })
    }
}

pub(super) fn notify_descriptor(wake: &Wake) -> bool {
    wake.notifier().notify();
    true
}

impl ConnectionWait<'_> {
    pub fn wait_until(&mut self, deadline: Option<Instant>) -> io::Result<ConnectionWake> {
        let wake = &self.notifier.descriptor;
        let events = sophia_linux_peer::wait_socket(self.stream, wake.as_fd(), deadline)?;
        self.poll_rounds = self.poll_rounds.saturating_add(events.rounds);
        self.half_closed |= events.read_closed;
        if events.write_closed {
            return Ok(ConnectionWake::Departed);
        }
        if events.notified {
            wake.clear()?;
            return Ok(ConnectionWake::Notified);
        }
        Ok(ConnectionWake::Deadline)
    }
}
