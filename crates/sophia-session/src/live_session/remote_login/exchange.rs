//! Bounded handoff to the one relay. All waits, including a human reply,
//! take place outside the display owner. No worker owns a grant.
use crate::operator::{
    Channel, DesktopStreams, Peer, RelayProcess, Statement,
    remote::{
        self, Reply,
        pair::{Fresh, Intent},
    },
};
use sophia_factotum::operator::{MAX_PROOF_BYTES, Proof, Purpose};
use std::{
    io::{self, Read, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::Instant,
};

enum Request {
    Start(Instant),
    Sign(Vec<u8>, Instant),
    Agent(Fresh, [u8; 32], Instant),
    Verify([u8; 32]),
    Finish(Option<DesktopStreams>),
}

pub(super) enum Response {
    Connected(Peer),
    Answer(Reply),
    Enrolled,
}

pub(super) struct Exchange {
    channel: UnixStream,
    requests: Option<SyncSender<Request>>,
    replies: Receiver<Response>,
    worker: Option<JoinHandle<()>>,
    intent: Intent,
}

fn refused() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

impl Exchange {
    pub(super) fn new(
        channel: UnixStream,
        purpose: Purpose,
        wake: sophia_wake::Notifier,
        intent: Intent,
        client: Option<UnixStream>,
    ) -> io::Result<Self> {
        if intent.selection.agent.is_some() != client.is_some()
            || intent.resume != (purpose == Purpose::Admit)
        {
            return Err(refused());
        }
        let (send, requests) = mpsc::sync_channel(1);
        let (replies, receive) = mpsc::sync_channel(1);
        let transport = channel.try_clone()?;
        let worker = thread::Builder::new()
            .name("remote-proof".into())
            .spawn(move || {
                let _ = exchange(transport, purpose, intent, client, &requests, |response| {
                    replies.try_send(response).map_err(|_| refused())?;
                    wake.notify();
                    Ok(())
                });
                drop(replies);
                wake.notify();
            })?;
        Ok(Self {
            channel,
            requests: Some(send),
            replies: receive,
            worker: Some(worker),
            intent,
        })
    }

    pub(super) fn launcher_live(&self) -> bool {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        // Only the worker reads replies. Loss also cancels a review before SSH starts.
        let mut fds = [PollFd::new(&self.channel, PollFlags::RDHUP)];
        matches!(poll(&mut fds, Some(&Timespec::default())), Ok(0))
    }

    fn send(&self, req: Request) -> io::Result<()> {
        self.requests
            .as_ref()
            .ok_or_else(refused)?
            .try_send(req)
            .map_err(|_| refused())
    }

    pub(super) fn start(&self, end: Instant) -> io::Result<()> {
        self.send(Request::Start(end))
    }

    pub(super) fn challenge(
        &self,
        s: &Statement,
        agent: Option<&Statement>,
        nonce: &[u8; 32],
        end: Instant,
    ) -> io::Result<()> {
        // The device supplies its own identity, host pin and scope. Only
        // freshness fields can differ between logins of this registration.
        let mut packet = vec![0; 105];
        if let Some(agent) = agent {
            self.intent.facts(Some(s), agent)?;
            let Channel::Launch { launch, .. } = agent.channel else {
                return Err(refused());
            };
            packet[..8].copy_from_slice(b"SOPHRC03");
            packet.extend(launch.to_le_bytes());
        } else {
            if self.intent.resume && self.intent.selection.agent.is_some() {
                return Err(refused());
            }
            packet[..8].copy_from_slice(b"SOPHRC02");
        }
        packet[8] = match s.purpose {
            Purpose::Enroll => b'E',
            Purpose::Admit => b'A',
        };
        packet[9..41].copy_from_slice(&s.seat);
        for (dst, value) in packet[41..73].chunks_exact_mut(8).zip([
            s.session,
            s.policy.commands.generation,
            s.attempt,
            s.lock_epoch,
        ]) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        packet[73..105].copy_from_slice(nonce);
        self.send(Request::Sign(packet, end))
    }

    pub(super) fn agent(
        &self,
        human: Option<&Statement>,
        agent: &Statement,
        nonce: [u8; 32],
        end: Instant,
    ) -> io::Result<()> {
        self.send(Request::Agent(self.intent.facts(human, agent)?, nonce, end))
    }

    pub(super) fn verify(&self, binding: [u8; 32]) -> io::Result<()> {
        self.send(Request::Verify(binding))
    }

    pub(super) fn finish(&self, streams: Option<DesktopStreams>) -> io::Result<()> {
        self.send(Request::Finish(streams))
    }

    pub(super) fn next(&self) -> io::Result<Option<Response>> {
        match self.replies.try_recv() {
            Ok(r) => Ok(Some(r)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(refused()),
        }
    }

    pub(super) fn cancel(&mut self) {
        if self.requests.take().is_some() {
            // Wakes the launcher even if a duplicate survives. Dropping the
            // relay guard closes any blocking verification read.
            let _ = self.channel.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for Exchange {
    // The Session retains the worker until final teardown, never joins it
    // on the input path. An ended remote operation cannot restart it.
    fn drop(&mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[path = "../../../tests/support/operator_remote_exchange.rs"]
mod tests;

fn before(requests: &Receiver<Request>, end: Instant) -> io::Result<Request> {
    let left = end
        .checked_duration_since(Instant::now())
        .ok_or_else(refused)?;
    requests.recv_timeout(left).map_err(|_| refused())
}

// Each enrollment review has a new owner deadline. Cancellation drops
// the only sender. Admission instead has one deadline for the whole lease.
fn decision(requests: &Receiver<Request>, purpose: Purpose, lease: Instant) -> io::Result<Request> {
    match purpose {
        Purpose::Enroll => requests.recv().map_err(|_| refused()),
        Purpose::Admit => before(requests, lease),
    }
}

fn exchange(
    mut channel: UnixStream,
    purpose: Purpose,
    intent: Intent,
    client: Option<UnixStream>,
    requests: &Receiver<Request>,
    reply: impl Fn(Response) -> io::Result<()>,
) -> io::Result<()> {
    let Request::Start(end) = requests.recv().map_err(|_| refused())? else {
        return Err(refused());
    };
    let mode = match purpose {
        Purpose::Admit => b'A',
        Purpose::Enroll => b'E',
    };
    channel.write_all(&[mode])?;
    let (peer, mut wire, control, signer) =
        RelayProcess::from_parent(&channel, purpose, end, client.is_some())?;
    reply(Response::Connected(peer))?;
    let Request::Sign(packet, lease) = before(requests, end)? else {
        return Err(refused());
    };
    let timeout = lease
        .checked_duration_since(Instant::now())
        .ok_or_else(refused)?;
    wire.set_read_timeout(Some(timeout))?;
    wire.set_write_timeout(Some(timeout))?;
    wire.write_all(&packet)?;
    let mut len = [0; 4];
    wire.read_exact(&mut len)?;
    let mut armor = [0; MAX_PROOF_BYTES];
    let bytes = armor
        .get_mut(..u32::from_le_bytes(len) as usize)
        .ok_or_else(refused)?;
    wire.read_exact(bytes)?;
    let proof = Proof::new(bytes).ok_or_else(refused)?;
    reply(Response::Answer(Reply::Signature(Box::new(proof))))?;

    if purpose == Purpose::Admit {
        let Request::Verify(binding) = before(requests, lease)? else {
            return Err(refused());
        };
        wire.write_all(b"P")?;
        wire.write_all(&binding)?;
        let secret = remote::read_verification(&mut wire, &binding)?;
        reply(Response::Answer(Reply::Pam(binding, secret)))?;
    }
    let delegated = client.is_some();
    if let Some(client) = client {
        let Request::Agent(fresh, nonce, limit) = decision(requests, purpose, lease)? else {
            return Err(refused());
        };
        // Only the second enrollment has a new review deadline.
        let limit = if intent.resume {
            limit.min(lease)
        } else {
            limit
        };
        let proof = intent.proof(signer.ok_or_else(refused)?, &client, fresh, nonce, limit)?;
        reply(Response::Answer(Reply::Signature(Box::new(proof))))?;
    }
    let Request::Finish(streams) = decision(requests, purpose, lease)? else {
        return Err(refused());
    };
    match (purpose, delegated, streams) {
        (Purpose::Admit, false, Some(streams)) => {
            for (tag, s) in [(b'F', streams.frames), (b'I', streams.input)] {
                super::super::send_stream_with_flags(
                    &control,
                    tag,
                    s.ok_or_else(refused)?,
                    rustix::net::SendFlags::DONTWAIT,
                )?;
            }
        }
        (Purpose::Enroll, _, None) | (Purpose::Admit, true, None) => (),
        _ => return Err(refused()),
    }
    wire.write_all(&[1])?;
    if purpose == Purpose::Enroll {
        let mut receipt = [0];
        wire.read_exact(&mut receipt)?;
        if receipt != *b"E" {
            return Err(refused());
        }
        reply(Response::Enrolled)?;
    }
    Ok(())
}
