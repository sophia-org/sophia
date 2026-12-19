//! Fixed policy-v1 records. Only the portal owner can issue a grant.
use crate::{
    RecordError,
    requester::{TransferKind, kind},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Question {
    pub operation: TransferKind,
    pub grant: u64,
    pub number: u64,
    pub source: u64,
    pub destination: u64,
    pub generation: u64,
    pub declared_bytes: u64,
    pub remaining_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Deny,
    AllowOnce,
}

impl Question {
    pub fn decode(bytes: &[u8]) -> Result<Self, RecordError> {
        if bytes.len() != 64 || &bytes[..4] != b"SPQ1" || bytes[6..8] != [0; 2] {
            return Err(RecordError);
        }
        let word = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        let q = Self {
            operation: kind(u16::from_le_bytes([bytes[4], bytes[5]]))?,
            grant: word(8),
            number: word(16),
            source: word(24),
            destination: word(32),
            generation: word(40),
            declared_bytes: word(48),
            remaining_ms: word(56),
        };
        if [q.grant, q.number, q.source, q.destination, q.generation].contains(&0)
            || q.source == q.destination
            || !(1..=30_000).contains(&q.remaining_ms)
        {
            return Err(RecordError);
        }
        Ok(q)
    }

    pub fn answer(self, decision: Decision) -> Result<[u8; 24], RecordError> {
        if self.grant == 0 || self.number == 0 {
            return Err(RecordError);
        }
        let mut bytes = [0; 24];
        bytes[..4].copy_from_slice(b"SPA1");
        bytes[4] = match decision {
            Decision::Deny => 1,
            Decision::AllowOnce => 2,
        };
        bytes[8..16].copy_from_slice(&self.grant.to_le_bytes());
        bytes[16..].copy_from_slice(&self.number.to_le_bytes());
        Ok(bytes)
    }
}
