//! Private login owner channel. Only the allocation worker waits for a debit.
//! The Session owner advances one bounded step at a time on the same stream.
use super::InitialClaim;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::net::{RecvFlags, SendFlags, recv, send};
use std::os::fd::BorrowedFd;
use std::time::Instant;

const LOST: &str = "verifier_lost";
const TIMEOUT: &str = "verifier_timeout";

fn quiet(fd: BorrowedFd<'_>) -> bool {
    let mut p = [PollFd::new(&fd, PollFlags::IN | PollFlags::RDHUP)];
    matches!(poll(&mut p, Some(&Timespec::default())), Ok(0))
}

fn write(fd: BorrowedFd<'_>, message: &[u8]) -> Result<(), &'static str> {
    if quiet(fd)
        && send(fd, message, SendFlags::DONTWAIT | SendFlags::NOSIGNAL) == Ok(message.len())
    {
        Ok(())
    } else {
        Err(LOST)
    }
}

fn read(fd: BorrowedFd<'_>, bytes: &mut [u8]) -> Result<usize, &'static str> {
    match recv(fd, bytes, RecvFlags::DONTWAIT) {
        Ok((0, _)) => Err(LOST),
        Ok((n, _)) => Ok(n),
        Err(Errno::AGAIN) => Ok(0),
        Err(_) => Err(LOST),
    }
}

// This is the only blocking operation. Never call it on a frame or Session turn.
pub(super) fn register(fd: BorrowedFd<'_>, dev: u64, ino: u64, bytes: u64, until: Instant) -> bool {
    if ino == 0 || !(1..=4 * 1024 * 1024).contains(&bytes) || Instant::now() >= until {
        return false;
    }
    let mut debit = [0; 25];
    debit[0] = b'E';
    for (dst, word) in debit[1..]
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .zip([dev, ino, bytes])
    {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    if write(fd, &debit).is_err() {
        return false;
    }
    let Some(wait) = until
        .checked_duration_since(Instant::now())
        .and_then(|d| Timespec::try_from(d).ok())
    else {
        return false;
    };
    let mut p = [PollFd::new(&fd, PollFlags::IN | PollFlags::RDHUP)];
    let mut ack = [0];
    poll(&mut p, Some(&wait)) == Ok(1)
        && p[0].revents() == PollFlags::IN
        && read(fd, &mut ack) == Ok(1)
        && ack == *b"A"
        && quiet(fd)
        && Instant::now() < until
}

enum Phase {
    Claim(usize),
    Wake,
    Check,
    Receipt(bool),
    Closed,
}

pub(super) struct Handshake {
    until: Instant,
    claim: [u8; 144],
    phase: Phase,
}

impl Handshake {
    pub(super) fn new(until: Instant) -> Self {
        Self {
            until,
            claim: [0; 144],
            phase: Phase::Claim(0),
        }
    }

    // No retry after a decision or a channel error. A pending delivery may
    // recheck only the original bytes, never another message from the peer.
    pub(super) fn turn(
        &mut self,
        fd: BorrowedFd<'_>,
        now: Instant,
        check: impl FnOnce(InitialClaim) -> Result<bool, &'static str>,
    ) -> Result<bool, &'static str> {
        let phase = std::mem::replace(&mut self.phase, Phase::Closed);
        if now >= self.until || Instant::now() >= self.until {
            return Err(TIMEOUT);
        }
        self.phase = match phase {
            Phase::Claim(n) => {
                let received = n + read(fd, &mut self.claim[n..])?;
                if received == self.claim.len() {
                    write(fd, b"P")?;
                    Phase::Wake
                } else {
                    Phase::Claim(received)
                }
            }
            Phase::Wake => {
                let mut wake = [0];
                match read(fd, &mut wake)? {
                    0 => Phase::Wake,
                    1 if wake == *b"W" && quiet(fd) => Phase::Check,
                    _ => return Err(LOST),
                }
            }
            Phase::Check => {
                if !quiet(fd) {
                    return Err(LOST);
                }
                let request = InitialClaim {
                    dev: u64::from_le_bytes(self.claim[..8].try_into().unwrap()),
                    ino: u64::from_le_bytes(self.claim[8..16].try_into().unwrap()),
                    discovery: self.claim[16..].try_into().unwrap(),
                };
                let result = check(request);
                if Instant::now() >= self.until {
                    return Err(TIMEOUT);
                }
                match result {
                    Ok(false) => Phase::Check,
                    decision => {
                        let approved = decision.is_ok();
                        write(fd, if approved { b"Y" } else { b"N" })?;
                        Phase::Receipt(approved)
                    }
                }
            }
            Phase::Receipt(approved) => {
                let mut response = [0];
                match read(fd, &mut response)? {
                    0 => Phase::Receipt(approved),
                    1 if quiet(fd) => {
                        return match (approved, response[0]) {
                            (true, b'I') => Ok(true),
                            (false, b'R') => Err("sheet_refused"),
                            _ => Err(LOST),
                        };
                    }
                    _ => return Err(LOST),
                }
            }
            Phase::Closed => return Err(LOST),
        };
        Ok(false)
    }
}
