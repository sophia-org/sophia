//! Nonblocking discovery and cutover. Ordinary completions keep their tags.
use super::*;
use sophia_ring_transport::{Endpoint, Local, Notification, RingStream, packet::Direction};
use std::{fs::File, os::fd::OwnedFd};

enum Step {
    Walk(Tag),
    Open(Tag),
    Prepare(Tag),
    Send(Local, File),
    Receive(Local),
    Barrier(Tag, Endpoint),
    Confirm(Tag),
    Decline(Tag),
}
pub(super) struct Upgrade {
    side: OwnedFd,
    identity: [u64; 5],
    fid: Fid,
    deadline: Instant,
    step: Step,
}
impl Pipeline {
    pub fn discover_control_ring(
        &mut self,
        root: Fid,
        side: BorrowedFd<'_>,
        identity: [u64; 5],
        now: Instant,
    ) -> Result<(), PipelineError> {
        if self.discovery_done {
            return Ok(());
        }
        let deadline = now
            .checked_add(Duration::from_secs(2))
            .ok_or(PipelineError::Limit("deadline overflow"))?;
        if self.outstanding() >= self.limits.max_outstanding as usize
            || self.fids.len() >= self.limits.max_fids as usize
        {
            return Ok(());
        }
        let Ok(side) = side.try_clone_to_owned() else {
            self.discovery_done = true;
            return Ok(());
        };
        let (tag, fid) = self.walk(root, &[b"control-ring-v1"])?;
        self.upgrade = Some(Upgrade {
            side,
            identity,
            fid,
            deadline,
            step: Step::Walk(tag),
        });
        self.discovery_done = true;
        Ok(())
    }
    pub fn control_deadline(&self) -> Option<Instant> {
        self.upgrade.as_ref().map(|u| u.deadline)
    }
    pub fn control_interest(&self) -> PollFlags {
        match self.upgrade.as_ref().map(|u| &u.step) {
            Some(Step::Send(..)) => PollFlags::OUT,
            Some(Step::Receive(_)) => PollFlags::IN,
            _ => PollFlags::empty(),
        }
    }
    pub fn uses_control_ring(&self) -> bool {
        !self.poisoned && self.ring.is_some() && self.upgrade.is_none()
    }
    fn own_reply(&mut self, tag: Tag) -> Option<Reply> {
        let i = self.completed.iter().position(|(t, _)| *t == tag)?;
        let (_, r) = self.completed.remove(i)?;
        self.drained(tag.0, &r);
        Some(r)
    }
    pub(super) fn advance_control(
        &mut self,
        b: &mut IoBudget,
        now: Instant,
    ) -> Result<(), PipelineError> {
        let Some(mut u) = self.upgrade.take() else {
            return Ok(());
        };
        if now >= u.deadline {
            return Err(PipelineError::Timeout);
        }
        macro_rules! reply {
            ($t:expr) => {
                match self.own_reply($t) {
                    Some(r) => r,
                    None => {
                        self.upgrade = Some(u);
                        return Ok(());
                    }
                }
            };
        }
        let bad = PipelineError::Limit("invalid control-ring negotiation");
        u.step = match u.step {
            Step::Walk(t) => match reply!(t) {
                Reply::Error(Errno::ENOENT) => return Ok(()),
                Reply::Walk(ids) if ids.len() == 1 => Step::Open(self.lopen(u.fid, 0)?),
                _ => return Err(bad),
            },
            Step::Open(t) => {
                if !matches!(reply!(t), Reply::Lopen { .. }) {
                    return Err(bad);
                }
                Step::Prepare(self.read(u.fid, 0, 1)?)
            }
            Step::Prepare(t) => match reply!(t) {
                Reply::Error(Errno::EAGAIN) => Step::Decline(self.clunk(u.fid)?),
                Reply::Read(v) if v == b"P" => match Local::create() {
                    Ok((l, f)) => Step::Send(l, f),
                    Err(_) => Step::Decline(self.clunk(u.fid)?),
                },
                _ => return Err(bad),
            },
            Step::Decline(t) => {
                if !matches!(reply!(t), Reply::Clunk) {
                    return Err(bad);
                }
                return Ok(());
            }
            Step::Send(_, ref f) if b.write_calls > 0 && b.write_bytes >= 48 => {
                b.write_calls -= 1;
                match Direction::Offer.send(u.side.as_fd(), u.identity, f) {
                    Ok(()) => {
                        b.write_bytes -= 48;
                        let Step::Send(l, _) = u.step else {
                            unreachable!()
                        };
                        Step::Receive(l)
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) =>
                    {
                        u.step
                    }
                    Err(e) => return Err(io_err(e)),
                }
            }
            Step::Receive(_) if b.read_calls > 0 && b.read_bytes >= 48 => {
                b.read_calls -= 1;
                match Direction::Ready.receive(u.side.as_fd(), u.identity) {
                    Ok(f) => {
                        b.read_bytes -= 48;
                        let Step::Receive(l) = u.step else {
                            unreachable!()
                        };
                        let ep = l.connect(&f).map_err(io_err)?;
                        let t = self.read(u.fid, 1, 1)?;
                        self.control_prefix = Some(self.output_pending());
                        Step::Barrier(t, ep)
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) =>
                    {
                        u.step
                    }
                    Err(e) => return Err(io_err(e)),
                }
            }
            Step::Barrier(t, _) => {
                if !matches!(reply!(t),Reply::Read(v) if v==b"R")
                    || self.control_prefix != Some(0)
                    || !self.in_buf.is_empty()
                {
                    return Err(bad);
                }
                let Step::Barrier(_, ep) = u.step else {
                    unreachable!()
                };
                self.ring = Some(
                    RingStream::new(
                        ep,
                        self.stream.try_clone().map_err(io_err)?,
                        Notification::WaitingPeer,
                    )
                    .map_err(io_err)?,
                );
                // Put the confirming Tclunk ahead of ordinary requests queued behind the barrier.
                let before = self.output_pending();
                let t = self.clunk(u.fid)?;
                let n = self.output_pending() - before;
                self.out_buf[self.out_start..].rotate_right(n);
                self.control_prefix = Some(n);
                Step::Confirm(t)
            }
            Step::Confirm(t) => {
                if !matches!(reply!(t), Reply::Clunk) {
                    return Err(bad);
                }
                self.control_prefix = None;
                return Ok(());
            }
            step => step,
        };
        self.upgrade = Some(u);
        Ok(())
    }
}
