//! Move the one preselected channel to the allocation worker, then back to
//! Session. No controller offer may run between the decision and its receipt.
use super::{InitialClaim, verification};
use sophia_renderer_live::panel_exchange::Source;
use std::os::{fd::AsFd, unix::net::UnixStream};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const TIME: Duration = Duration::from_secs(5);
const LOOK: Duration = Duration::from_millis(4);

enum State {
    Registering(Receiver<UnixStream>),
    Checking(UnixStream),
    Receipt(UnixStream),
    Accepted(UnixStream),
    Closed,
}

pub(super) struct Admission {
    state: State,
    until: Instant,
    proof: verification::Handshake,
}

impl Admission {
    pub(super) fn begin(
        link: UnixStream,
        started: Instant,
    ) -> (Self, impl FnOnce(Source, Instant) -> bool + Send + 'static) {
        let until = started + TIME;
        let (sent, waiting) = mpsc::sync_channel(1);
        let register = move |source: Source, end: Instant| {
            verification::register(
                link.as_fd(),
                source.dev,
                source.ino,
                source.bytes,
                end.min(until),
            ) && sent.try_send(link).is_ok()
        };
        (
            Self {
                state: State::Registering(waiting),
                proof: verification::Handshake::new(until),
                until,
            },
            register,
        )
    }

    pub(super) fn deadline(&self, now: Instant) -> Option<Instant> {
        match self.state {
            State::Closed | State::Accepted(_) => None,
            // Worker reports setup over the usual wake. Only the short
            // exchange with the login owner needs periodic service.
            State::Registering(_) => Some(self.until),
            _ => Some(self.until.min(now + LOOK)),
        }
    }

    pub(super) fn wait_fd(&self) -> Option<rustix::event::PollFd<'_>> {
        use rustix::event::{PollFd, PollFlags};
        match &self.state {
            State::Checking(link) | State::Receipt(link) | State::Accepted(link) => {
                Some(PollFd::new(link, PollFlags::IN | PollFlags::RDHUP))
            }
            State::Closed | State::Registering(_) => None,
        }
    }

    pub(super) fn check_before_service(&self) -> bool {
        matches!(self.state, State::Receipt(_) | State::Accepted(_))
    }

    pub(super) fn stop(&mut self) {
        self.state = State::Closed;
    }

    pub(super) fn turn(
        &mut self,
        now: Instant,
        check: impl FnOnce(InitialClaim) -> Result<bool, &'static str>,
    ) -> Result<bool, &'static str> {
        if let State::Accepted(link) = &self.state {
            use rustix::event::{PollFd, PollFlags, Timespec, poll};
            let mut p = [PollFd::new(link, PollFlags::IN | PollFlags::RDHUP)];
            return if poll(&mut p, Some(&Timespec::default())) == Ok(0) {
                Ok(true)
            } else {
                self.stop();
                Err("verifier_lost")
            };
        }
        let state = std::mem::replace(&mut self.state, State::Closed);
        if now >= self.until {
            return Err("verifier_timeout");
        }
        let mut decided = matches!(state, State::Receipt(_));
        let link = match state {
            State::Registering(rx) => match rx.try_recv() {
                Ok(link) => link,
                Err(TryRecvError::Empty) => {
                    self.state = State::Registering(rx);
                    return Ok(false);
                }
                Err(TryRecvError::Disconnected) => return Err("verifier_lost"),
            },
            State::Checking(link) | State::Receipt(link) => link,
            State::Closed | State::Accepted(_) => return Err("verifier_lost"),
        };
        let issued = self.proof.turn(link.as_fd(), now, |claim| {
            let result = check(claim);
            decided = result != Ok(false);
            result
        })?;
        self.state = if issued {
            State::Accepted(link)
        } else if decided {
            State::Receipt(link)
        } else {
            State::Checking(link)
        };
        Ok(issued)
    }
}
