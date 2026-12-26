//! Private proof that an operator key approved one Session attempt.
//!
//! Session hashes its own facts (session, attempt, key, scope, channel,
//! epoch) into a 32-byte binding and asks for a challenge over the launch
//! control connection. The key holder signs the binding and the challenge as
//! an OpenSSH `ssh-keygen -Y sign` signature under a Sophia-only namespace.
//! Factotum checks that signature against the key Session named at the
//! start. A challenge is spent by its first verification, whatever the
//! result. Nothing here is reachable by a client.

use crate::launch::{Nonce, Refusal};
use ssh_key::{
    Algorithm, HashAlg, PublicKey, SshSig,
    public::{Ed25519PublicKey, KeyData},
};

/// An Ed25519 signature armored by OpenSSH is about 330 bytes. This bound
/// keeps the largest verify record at the launch wire's existing maximum.
pub const MAX_PROOF_BYTES: usize = 512;
pub const MAX_CHALLENGES: usize = 8;
pub const CHALLENGE_MSEC: u64 = 30_000;

/// One canonical OpenSSH public key, without options or a comment. The
/// protected owner supplies it separately from the signer's challenge.
pub fn enrollment_key(line: &str) -> Option<[u8; 32]> {
    let public = PublicKey::from_openssh(line).ok()?;
    let KeyData::Ed25519(key) = public.key_data() else {
        return None;
    };
    (key.0 != [0; 32] && PublicKey::from(*key).to_openssh().ok()? == line).then_some(key.0)
}

/// OpenSSH's public fingerprint, for comparison on a trusted display.
pub fn fingerprint(key: [u8; 32]) -> String {
    PublicKey::from(Ed25519PublicKey(key))
        .fingerprint(HashAlg::Sha256)
        .to_string()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    Enroll,
    Admit,
}

/// The armored signature as received. No Debug: proofs stay out of logs.
#[derive(Clone, Copy)]
pub struct Proof {
    len: u16,
    bytes: [u8; MAX_PROOF_BYTES],
}

impl Proof {
    /// Bounds only. The signature is parsed where it is verified.
    pub fn new(armor: &[u8]) -> Option<Self> {
        if armor.is_empty() || armor.len() > MAX_PROOF_BYTES || !armor.is_ascii() {
            return None;
        }
        let mut bytes = [0; MAX_PROOF_BYTES];
        bytes[..armor.len()].copy_from_slice(armor);
        Some(Self {
            len: armor.len() as u16,
            bytes,
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len)]
    }
}

/// The signature namespace separates enrollment from admission, and both
/// from every other use of the same key.
pub fn namespace(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::Enroll => "sophia-operator-enroll-v1",
        Purpose::Admit => "sophia-operator-admit-v1",
    }
}

/// The signed message: the binding, then the challenge. The purpose is
/// carried by the namespace and adds no bytes here.
pub fn message(_purpose: Purpose, binding: [u8; 32], nonce: [u8; 32]) -> Vec<u8> {
    [binding, nonce].concat()
}

/// Every field of the signature is either compared with an expected value
/// or covered by the signature check. Nothing is taken from the proof.
fn verified(pending: &Pending, proof: &Proof) -> bool {
    let Ok(signature) = SshSig::from_pem(proof.as_bytes()) else {
        return false;
    };
    let expected = KeyData::Ed25519(Ed25519PublicKey(pending.key));
    let name = namespace(pending.purpose);
    signature.version() == SshSig::VERSION
        && signature.algorithm() == Algorithm::Ed25519
        && signature.signature().algorithm() == Algorithm::Ed25519
        && *signature.public_key() == expected
        && signature.namespace() == name
        && signature.reserved().is_empty()
        && signature.hash_alg() == HashAlg::Sha512
        && PublicKey::from(expected)
            .verify(
                name,
                &message(pending.purpose, pending.binding, pending.nonce.0),
                &signature,
            )
            .is_ok()
}

struct Pending {
    purpose: Purpose,
    binding: [u8; 32],
    key: [u8; 32],
    nonce: Nonce,
    deadline: u64,
}

/// One control connection's outstanding challenges, dropped with it.
/// The launch control handle is the only production caller. Times are its
/// monotonic milliseconds, passed in so expiry can be tested exactly.
#[derive(Default)]
pub struct Challenges(Vec<Pending>);

impl Challenges {
    fn expire(&mut self, now: u64) {
        self.0.retain(|pending| now < pending.deadline);
    }

    pub fn begin(
        &mut self,
        purpose: Purpose,
        binding: [u8; 32],
        key: [u8; 32],
        now: u64,
    ) -> Result<Nonce, Refusal> {
        self.expire(now);
        if self.0.iter().any(|pending| pending.binding == binding) {
            return Err(Refusal::Busy);
        }
        if self.0.len() == MAX_CHALLENGES {
            return Err(Refusal::Capacity);
        }
        let mut bytes = [0; 32];
        #[cfg(target_os = "macos")]
        getrandom::fill(&mut bytes).map_err(|_| Refusal::RandomUnavailable)?;
        // Never wait for entropy in the owner loop; short reads also refuse.
        #[cfg(not(target_os = "macos"))]
        let filled = rustix::rand::getrandom(&mut bytes, rustix::rand::GetRandomFlags::NONBLOCK)
            .map_err(|_| Refusal::RandomUnavailable)?;
        #[cfg(not(target_os = "macos"))]
        if filled != bytes.len() {
            return Err(Refusal::RandomUnavailable);
        }
        let nonce = Nonce(bytes);
        self.0.push(Pending {
            purpose,
            binding,
            key,
            nonce,
            deadline: now.checked_add(CHALLENGE_MSEC).ok_or(Refusal::Invalid)?,
        });
        Ok(nonce)
    }

    /// The challenge is removed before the proof is looked at.
    pub fn verify(&mut self, binding: [u8; 32], proof: &Proof, now: u64) -> Result<(), Refusal> {
        self.expire(now);
        let index = self
            .0
            .iter()
            .position(|pending| pending.binding == binding)
            .ok_or(Refusal::Stale)?;
        let pending = self.0.swap_remove(index);
        if verified(&pending, proof) {
            Ok(())
        } else {
            Err(Refusal::Proof)
        }
    }

    pub fn cancel(&mut self, binding: [u8; 32], now: u64) {
        self.expire(now);
        self.0.retain(|pending| pending.binding != binding);
    }
}
