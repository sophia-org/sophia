use super::Peer;
use rustix::event::{PollFd, PollFlags, Timespec, poll};

impl Peer {
    /// Darwin needs read interest to report the end of the peer's input.
    /// Unread requests alone are fine. EOF can set both IN and HUP, even
    /// with data queued. Leave that data for the 9P server's next turn.
    pub(super) fn connected(&self) -> bool {
        let mut fds = [PollFd::new(&self.transport, PollFlags::IN)];
        match poll(&mut fds, Some(&Timespec::default())) {
            Ok(0) => true,
            Ok(1) => fds[0].revents() == PollFlags::IN,
            _ => false,
        }
    }
}
