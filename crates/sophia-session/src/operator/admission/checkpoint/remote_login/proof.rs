//! The launcher selects one signer operation. The confined client can veto
//! it but cannot supply a message to sign or see the human verification.
use super::*;
use serde::{Deserialize, Serialize};
use sophia_factotum::operator::MAX_PROOF_BYTES;

#[path = "../../../../../tests/support/operator_remote_proof.rs"]
mod tests;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    fresh: Fresh,
    nonce: [u8; 32],
    expected: [u8; 32],
}

pub(super) fn register(fd: &OwnedFd, intent: Intent, end: Instant) -> io::Result<()> {
    control::check_pair(fd)?;
    control::send(fd, &serde_json::to_vec(&intent)?)?;
    control::wait(fd, Some(end), None)?;
    let mut key = [0; 32];
    if sophia_linux_peer::recv_plain(fd.as_fd(), &mut key, false)? != 32
        || key != intent.selection.agent.ok_or_else(denied)?.key
        || !owner::quiet(fd)
    {
        return Err(denied());
    }
    Ok(())
}

#[cfg(any(feature = "assistant-signer", test))]
impl AssistantKey {
    /// Only in the protected signer with its own dedicated store. The
    /// launcher supplies immutable pins before Session receives the channel.
    pub fn serve_remote(self, fd: OwnedFd, end: Instant) -> io::Result<()> {
        control::check_pair(&fd)?;
        control::wait(&fd, Some(end), None)?;
        let mut buf = [0; owner::MAX_FRAME];
        let n = sophia_linux_peer::recv_plain(fd.as_fd(), &mut buf, false)?;
        let intent: Intent = serde_json::from_slice(&buf[..n])?;
        intent.selection.validate()?;
        if intent.selection.agent.ok_or_else(denied)?.key != self.public_key() {
            return Err(denied());
        }
        control::send(&fd, &self.public_key())?;
        // Waiting for the launcher to start the relay grants no signing time.
        control::wait(&fd, None, None)?;
        let mut mode = [0];
        if sophia_linux_peer::recv_plain(fd.as_fd(), &mut mode, false)? != 1
            || mode[0] != if intent.resume { b'A' } else { b'E' }
        {
            return Err(denied());
        }
        let ttl = if intent.resume {
            CHALLENGE_MSEC + intent.selection.lease_ms.get()
        } else {
            // Bound the handshake, human review and agent proof separately.
            3 * CHALLENGE_MSEC
        };
        let end = Instant::now() + Duration::from_millis(ttl);
        control::wait(&fd, Some(end), None)?;
        let n = sophia_linux_peer::recv_plain(fd.as_fd(), &mut buf, false)?;
        let request: Request = serde_json::from_slice(&buf[..n])?;
        let pair = intent.rebuild(&request.fresh)?;
        let digest = pair.digest()?;
        if digest != request.expected || request.nonce == [0; 32] || Instant::now() >= end {
            return Err(denied());
        }
        let proof = self.sign(pair.agent.purpose, digest, request.nonce)?;
        control::send(&fd, proof.as_bytes())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    intent: Intent,
    fresh: Fresh,
}

impl Intent {
    /// Run off the display thread. Only the public offer goes to the agent.
    pub(crate) fn proof(
        self,
        signer: OwnedFd,
        mut client: &UnixStream,
        fresh: Fresh,
        nonce: [u8; 32],
        end: Instant,
    ) -> io::Result<Proof> {
        let expected = self.rebuild(&fresh)?.digest()?;
        let offer = Offer {
            intent: self,
            fresh,
        };
        let packet = serde_json::to_vec(&offer)?;
        if packet.len() > owner::MAX_FRAME || !owner::quiet(client) {
            return Err(denied());
        }
        client.write_all(&(packet.len() as u32).to_le_bytes())?;
        client.write_all(&packet)?;
        let mut answer = [0; 32];
        client.read_exact(&mut answer)?;
        if answer != expected || Instant::now() >= end || !owner::quiet(client) {
            return Err(denied());
        }
        let request = Request {
            fresh: offer.fresh,
            nonce,
            expected,
        };
        control::check_pair(&signer)?;
        control::send(&signer, &serde_json::to_vec(&request)?)?;
        // A local signature needs no human wait. Bound teardown even if the
        // signer stalls and the worker is being joined during logout.
        control::wait(
            &signer,
            Some(end.min(Instant::now() + Duration::from_secs(2))),
            None,
        )?;
        let mut bytes = [0; MAX_PROOF_BYTES];
        let n = sophia_linux_peer::recv_plain(signer.as_fd(), &mut bytes, false)?;
        Proof::new(&bytes[..n]).ok_or_else(denied)
    }
}

/// One private, supervised agent. The offer comes from Session. The callback
/// can veto it and must check the statements against independent local pins,
/// including keys, credentials, host, scope and expiry. Enrollment delivers
/// no stream. Admission delivers only the reviewed agent's 9P frames stream.
pub fn run_remote_agent(
    accept: impl FnOnce(Option<&Statement>, &Statement) -> bool,
    frames: impl FnOnce(UnixStream) -> io::Result<()>,
) -> io::Result<()> {
    serve_agent(
        UnixStream::connect("/run/sophia-remote/owner")?,
        accept,
        frames,
    )
}

fn serve_agent(
    mut wire: UnixStream,
    accept: impl FnOnce(Option<&Statement>, &Statement) -> bool,
    frames: impl FnOnce(UnixStream) -> io::Result<()>,
) -> io::Result<()> {
    control::wait(&wire, None, None)?;
    let timeout = Some(Duration::from_millis(CHALLENGE_MSEC));
    wire.set_read_timeout(timeout)?;
    wire.set_write_timeout(timeout)?;
    let mut len = [0; 4];
    wire.read_exact(&mut len)?;
    let mut buf = [0; owner::MAX_FRAME];
    let packet = buf
        .get_mut(..u32::from_le_bytes(len) as usize)
        .ok_or_else(denied)?;
    wire.read_exact(packet)?;
    let offer: Offer = serde_json::from_slice(packet)?;
    let pair = offer.intent.rebuild(&offer.fresh)?;
    if !accept(pair.human.as_ref(), &pair.agent) {
        return Err(denied());
    }
    wire.write_all(&pair.digest()?)?;
    // receive_rights always uses MSG_DONTWAIT, even on a blocking socket.
    control::wait(
        &wire,
        Some(Instant::now() + Duration::from_millis(CHALLENGE_MSEC) + control::RESULT_WAIT),
        None,
    )?;
    let mut tag = [0];
    let mut reply = sophia_linux_peer::receive_rights(wire.as_fd(), &mut tag)?;
    if !offer.intent.resume && reply.bytes == 0 && reply.count == 0 {
        return Ok(());
    }
    if !offer.intent.resume || (reply.bytes, tag[0], reply.count) != (1, b'F', 1) {
        return Err(denied());
    }
    frames(reply.descriptors[0].take().ok_or_else(denied)?.into())
}
