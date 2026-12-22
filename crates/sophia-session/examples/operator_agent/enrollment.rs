//! Ask this role's signer for one proof. The signer holds the key and the
//! fixed profile, so the agent supplies only this Session's facts.
use sophia_factotum::operator::{MAX_PROOF_BYTES, Purpose};
use sophia_session::operator::enrollment::REQUEST_BYTES;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;

pub(super) struct Facts {
    pub(super) purpose: Purpose,
    pub(super) seat: [u8; 32],
    pub(super) session: u64,
    pub(super) launch: u64,
    pub(super) attempt: u64,
    pub(super) catalog: u64,
    pub(super) inspection: u64,
    pub(super) nonce: [u8; 32],
}

/// The armor for the host, without its length. A refusal is an error and
/// ends the channel.
pub(super) fn sign(signer: &mut UnixStream, facts: &Facts) -> io::Result<Vec<u8>> {
    let mut request = Vec::with_capacity(REQUEST_BYTES);
    request.push(match facts.purpose {
        Purpose::Enroll => 1,
        Purpose::Admit => 2,
    });
    request.extend(facts.seat);
    for n in [
        facts.session,
        facts.launch,
        facts.attempt,
        facts.catalog,
        facts.inspection,
    ] {
        request.extend(n.to_le_bytes());
    }
    request.extend(facts.nonce);
    signer.write_all(&request)?;
    let mut size = [0; 4];
    signer.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if !(1..=MAX_PROOF_BYTES).contains(&size) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut armor = vec![0; size];
    signer.read_exact(&mut armor)?;
    Ok(armor)
}
