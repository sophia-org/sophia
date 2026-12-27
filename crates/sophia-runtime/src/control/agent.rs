//! What Session tells about an agent's access, as two read-only files beside
//! the administrative ones, and the socket that lets one agent in.
//!
//! The worker takes the connections and checks who they are. Session's owner
//! alone decides whether one is wanted, and serves it.
use super::admission::HostDomain;
use super::*;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::os::fd::OwnedFd;
use std::time::SystemTime;

const LOG_LINES: usize = 256;
/// Bounded, so that a flood of refused programs costs nothing but themselves.
pub(super) const ARRIVALS: usize = 8;

#[derive(Default)]
struct Record {
    /// The owner waits for one agent.
    open: bool,
    /// The process for which the owner has a picture.
    picture_for: Option<u32>,
    status: String,
    log: VecDeque<String>,
    gone: u64,
}

/// Shared by the owner, which writes, and the worker, which only copies text.
#[derive(Clone, Default)]
pub struct AgentRecord(Arc<Mutex<Record>>);

impl AgentRecord {
    fn with<T>(&self, use_it: impl FnOnce(&mut Record) -> T) -> T {
        use_it(&mut self.0.lock().unwrap_or_else(|poison| poison.into_inner()))
    }

    pub fn set_status(&self, status: String) {
        self.with(|record| record.status = status);
    }

    pub fn log(&self, line: String) {
        self.with(|record| {
            if record.log.len() == LOG_LINES {
                record.log.pop_front();
                record.gone += 1;
            }
            record.log.push_back(line);
        });
    }

    /// Ask for one agent, or for none.
    pub fn set_open(&self, open: bool) {
        self.with(|record| record.open = open);
    }

    /// Hand one over if the owner waits for it. Under one lock, so that the
    /// owner's stopping cannot come in between and be undone.
    fn hand_over(&self, send: impl FnOnce() -> bool) -> bool {
        self.with(|record| {
            let wanted = record.open;
            if wanted && send() {
                record.open = false;
            }
            wanted
        })
    }

    /// Let this process come for one picture, or nobody.
    pub fn set_picture_for(&self, pid: Option<u32>) {
        self.with(|record| record.picture_for = pid);
    }

    /// As `hand_over`. Any other process leaves the picture where it is.
    fn hand_picture(&self, pid: u32, send: impl FnOnce() -> bool) -> bool {
        self.with(|record| {
            let wanted = record.picture_for == Some(pid);
            if wanted && send() {
                record.picture_for = None;
            }
            wanted
        })
    }

    pub fn status_text(&self) -> String {
        self.with(|record| record.status.clone())
    }

    pub fn log_text(&self) -> String {
        self.with(|record| {
            let mut text = format!("older {}\n", record.gone);
            for line in &record.log {
                let _ = writeln!(text, "{line}");
            }
            text
        })
    }
}

/// A program at the agent's socket, checked as `HostDomain` does.
pub enum AgentArrival {
    Admitted {
        stream: UnixStream,
        pid: u32,
        process: AgentProcess,
        /// From the kernel. Another program of the user can run under any name.
        program: String,
    },
    Refused {
        pid: Option<u32>,
        reason: &'static str,
    },
}

/// The process that connected, whatever later has its number.
pub struct AgentProcess(OwnedFd);

impl AgentProcess {
    /// While it lives, no other process has its number.
    pub fn lives(&self) -> bool {
        super::admission::alive(&self.0).is_ok()
    }
}

pub(super) struct AgentDoor {
    pub listener: UnixListener,
    /// Where the agent comes for a picture.
    pub pictures: UnixListener,
    pub takers: sophia_wake::SignalSender<UnixStream>,
    pub record: AgentRecord,
    pub arrivals: sophia_wake::SignalSender<AgentArrival>,
}

fn peer_pid(stream: &UnixStream) -> Option<u32> {
    let peer = rustix::net::sockopt::socket_peercred(stream).ok()?;
    Some(peer.pid.as_raw_nonzero().get() as u32)
}

impl AgentDoor {
    pub fn turn(&self, domain: &HostDomain, excluded: &[u32]) {
        self.agents(domain, excluded);
        self.takers(domain, excluded);
    }

    fn takers(&self, domain: &HostDomain, excluded: &[u32]) {
        for _ in 0..4 {
            let Ok((stream, _)) = self.pictures.accept() else {
                return;
            };
            let pid = peer_pid(&stream);
            let taken = domain.admit(&stream, excluded).is_ok_and(|peer| {
                let send = || self.takers.try_send(stream).is_ok();
                self.record.hand_picture(peer.pid, send)
            });
            if !taken {
                let _ = self.arrivals.try_send(AgentArrival::Refused {
                    pid,
                    reason: "no-picture",
                });
            }
        }
    }

    fn agents(&self, domain: &HostDomain, excluded: &[u32]) {
        for _ in 0..4 {
            let Ok((stream, _)) = self.listener.accept() else {
                return;
            };
            let pid = peer_pid(&stream);
            // A full queue drops the connection and leaves the door as it was.
            let refuse = |reason| {
                let _ = self
                    .arrivals
                    .try_send(AgentArrival::Refused { pid, reason });
            };
            let Ok(peer) = domain.admit(&stream, excluded) else {
                refuse("not-allowed");
                continue;
            };
            let arrival = AgentArrival::Admitted {
                program: peer.program(),
                pid: peer.pid,
                process: AgentProcess(peer.pidfd),
                stream,
            };
            let send = || self.arrivals.try_send(arrival).is_ok();
            if !self.record.hand_over(send) {
                refuse("off-or-taken");
            }
        }
    }
}

/// UTC to the second, as `2026-12-27T14:03:11Z`.
pub fn utc(at: SystemTime) -> String {
    let seconds = at
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (days, second) = (seconds / 86_400, seconds % 86_400);
    // Counted from 0000-03-01, so that a leap day is the last of its year.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day = shifted % 146_097;
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let (month, carry) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = year + era * 400 + carry;
    let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
    format!("{year:04}-{month:02}-{date:02}T{hour:02}:{minute:02}:{second:02}Z")
}
