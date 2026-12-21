//! Private t112 fixture peer for t364 step 3. One connected 9P stream on
//! standard input, one mode argument. Prints no wire contents.
use std::io::Write;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::{Duration, Instant};

#[path = "semantic_peer/producer.rs"]
mod offers;
use offers::{ACTIVATE, ESTALE, LEASE, Peer, SNAPSHOT, producer, publish};

const TRIAL: Duration = Duration::from_secs(10);
const EACCES: u32 = 13;

impl Peer {
    /// Recipient side: poll until the snapshot reaches `target`. Revisions
    /// never go back or pass the target. Revision 1 is the disabled opt-in.
    fn snapshot(
        &mut self,
        from: u64,
        target: u64,
        checked: u8,
        actions: u8,
    ) -> Result<(), &'static str> {
        let mut seen = from;
        loop {
            let Some(r) = self.read()? else {
                if seen != 0 {
                    return Err("snapshot_withdrawn");
                }
                self.pause()?;
                continue;
            };
            if r.kind != SNAPSHOT || r.revision < seen.max(1) || r.revision > target {
                return Err("snapshot_revision");
            }
            seen = r.revision;
            let (want_checked, want_actions) = if seen == target {
                (checked, actions)
            } else {
                (0, if seen == 1 { 0 } else { actions })
            };
            if r.checked != want_checked || r.can_activate != want_actions {
                return Err("snapshot_state");
            }
            if seen == target {
                return Ok(());
            }
            self.pause()?;
        }
    }
}

fn recipient(p: &mut Peer) -> Result<(), &'static str> {
    p.snapshot(0, 64, 0, 1)?;
    p.refused(ACTIVATE, (0, 0), LEASE + 1, 64, ESTALE, "wrong_lease")?;
    p.refused(ACTIVATE, (0, 0), LEASE, 63, ESTALE, "stale_activate")?;
    p.accepted(ACTIVATE, (0, 0), 64, "activate")?;
    p.snapshot(64, 65, 0, 1)?;
    p.accepted(ACTIVATE, (0, 0), 65, "activate")?;
    p.snapshot(65, 66, 1, 1)
}

fn observe(p: &mut Peer) -> Result<(), &'static str> {
    p.snapshot(0, 64, 0, 0)?;
    p.refused(ACTIVATE, (0, 0), LEASE, 64, EACCES, "observe_activate")
}

fn run() -> Result<(), &'static str> {
    let mut args = std::env::args();
    let (Some(_), Some(mode), None) = (args.next(), args.next(), args.next()) else {
        return Err("arguments");
    };
    type Role = fn(&mut Peer) -> Result<(), &'static str>;
    let (name, role): (&[u8], Role) = match mode.as_str() {
        "publish" => (b"offers-v1", publish),
        "producer" => (b"offers-v1", producer),
        "recipient" => (b"semantics-v1", recipient),
        "observe" => (b"semantics-v1", observe),
        _ => return Err("mode"),
    };
    let end = Instant::now() + TRIAL;
    let owned = std::io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|_| "stdin")?;
    let mut peer = Peer::over(UnixStream::from(owned), name, end)?;
    role(&mut peer)?;
    let mut out = std::io::stdout();
    writeln!(out, "semantic_peer {mode} pass")
        .and_then(|()| out.flush())
        .map_err(|_| "stdout")?;
    peer.closed()
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("semantic_peer fail reason={reason}");
            ExitCode::FAILURE
        }
    }
}
