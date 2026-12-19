//! Passive notification values. Only the owner assigns tickets and attribution.
use crate::RecordError;

pub const READ_BYTES: u32 = 1536;
pub const MAX_TICKET: u64 = u64::MAX >> 3;
pub const DISMISS: u16 = 5;
pub const LIFETIME_MS: u32 = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub grant: u64,
    pub number: u64,
    pub generation: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notice {
    pub urgency: u16,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Publication {
    pub id: Identity,
    pub notice: Notice,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Display {
    pub grant: u64,
    pub ticket: u64,
    pub generation: u64,
    pub source: u64,
    pub remaining_ms: u32,
    pub notice: Notice,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Activated(u16),
    Dismissed,
    Expired,
    Refused,
}

/// This fixed table is part of the trial. It does not depend on a platform locale.
pub fn valid_text(s: &str) -> bool {
    !s.chars().any(|c| {
        matches!(c as u32,
        0..=31 | 127..=159 | 0xad | 0x600..=0x605 | 0x61c | 0x6dd | 0x70f | 0x890..=0x891 | 0x8e2 |
        0x180e | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0xfeff |
        0xfff9..=0xfffb | 0x110bd | 0x110cd | 0x13430..=0x1343f | 0x1bca0..=0x1bca3 |
        0x1d173..=0x1d17a | 0xe0001 | 0xe0020..=0xe007f)
    })
}

impl Identity {
    fn check(self) -> Result<Self, RecordError> {
        if [self.grant, self.number, self.generation].contains(&0) {
            return Err(RecordError);
        }
        Ok(self)
    }

    pub fn follows(self, previous: Option<Self>) -> bool {
        self.check().is_ok()
            && match previous {
                None => self.generation == 1,
                Some(old) => {
                    old.grant == self.grant
                        && old.number == self.number
                        && old.generation.checked_add(1) == Some(self.generation)
                }
            }
    }

    fn header(self, magic: &[u8; 4], a: u16, b: u16) -> Result<[u8; 32], RecordError> {
        self.check()?;
        let mut bytes = [0; 32];
        bytes[..4].copy_from_slice(magic);
        bytes[4..6].copy_from_slice(&a.to_le_bytes());
        bytes[6..8].copy_from_slice(&b.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.grant.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.number.to_le_bytes());
        bytes[24..].copy_from_slice(&self.generation.to_le_bytes());
        Ok(bytes)
    }

    fn parse(bytes: &[u8], magic: &[u8; 4]) -> Result<(Self, u16, u16), RecordError> {
        if !(32..=READ_BYTES as usize).contains(&bytes.len()) || &bytes[..4] != magic {
            return Err(RecordError);
        }
        let word = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        let id = Self {
            grant: word(8),
            number: word(16),
            generation: word(24),
        }
        .check()?;
        Ok((
            id,
            u16::from_le_bytes([bytes[4], bytes[5]]),
            u16::from_le_bytes([bytes[6], bytes[7]]),
        ))
    }
}

impl Notice {
    fn valid(&self) -> bool {
        (1..=3).contains(&self.urgency)
            && (1..=128).contains(&self.summary.len())
            && valid_text(&self.summary)
            && self.body.len() <= 1024
            && valid_text(&self.body)
            && self.actions.len() <= 4
            && self
                .actions
                .iter()
                .all(|s| (1..=64).contains(&s.len()) && valid_text(s))
    }

    fn encode(&self, id: Identity, magic: &[u8; 4], extra: &[u8]) -> Result<Vec<u8>, RecordError> {
        if !self.valid() {
            return Err(RecordError);
        }
        let mut out = id
            .header(magic, self.urgency, self.actions.len() as u16)?
            .to_vec();
        out.extend_from_slice(extra);
        for s in [&self.summary, &self.body].into_iter().chain(&self.actions) {
            out.extend_from_slice(&(s.len() as u16).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        Ok(out)
    }

    fn decode(urgency: u16, count: u16, mut bytes: &[u8]) -> Result<Self, RecordError> {
        if count > 4 {
            return Err(RecordError);
        }
        let mut text = || {
            let (len, rest) = bytes.split_at_checked(2).ok_or(RecordError)?;
            let n = u16::from_le_bytes(len.try_into().unwrap());
            let (field, rest) = rest.split_at_checked(usize::from(n)).ok_or(RecordError)?;
            bytes = rest;
            std::str::from_utf8(field)
                .map(str::to_owned)
                .map_err(|_| RecordError)
        };
        let notice = Notice {
            urgency,
            summary: text()?,
            body: text()?,
            actions: (0..count).map(|_| text()).collect::<Result<_, _>>()?,
        };
        if !bytes.is_empty() || !notice.valid() {
            return Err(RecordError);
        }
        Ok(notice)
    }
}

impl Publication {
    pub fn encode(&self) -> Result<Vec<u8>, RecordError> {
        self.notice.encode(self.id, b"SNN1", &[])
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, RecordError> {
        let (id, urgency, count) = Identity::parse(bytes, b"SNN1")?;
        Ok(Self {
            id,
            notice: Notice::decode(urgency, count, &bytes[32..])?,
        })
    }
}

impl Display {
    fn check(&self) -> Result<(), RecordError> {
        if self.source == 0
            || self.ticket > MAX_TICKET
            || !(1..=LIFETIME_MS).contains(&self.remaining_ms)
        {
            return Err(RecordError);
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>, RecordError> {
        self.check()?;
        let id = Identity {
            grant: self.grant,
            number: self.ticket,
            generation: self.generation,
        };
        let mut extra = [0; 16];
        extra[..8].copy_from_slice(&self.source.to_le_bytes());
        extra[8..12].copy_from_slice(&self.remaining_ms.to_le_bytes());
        self.notice.encode(id, b"SND1", &extra)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, RecordError> {
        let (id, urgency, count) = Identity::parse(bytes, b"SND1")?;
        if bytes.len() < 48 || bytes[44..48] != [0; 4] {
            return Err(RecordError);
        }
        let display = Self {
            grant: id.grant,
            ticket: id.number,
            generation: id.generation,
            source: u64::from_le_bytes(bytes[32..40].try_into().unwrap()),
            remaining_ms: u32::from_le_bytes(bytes[40..44].try_into().unwrap()),
            notice: Notice::decode(urgency, count, &bytes[48..])?,
        };
        display.check()?;
        Ok(display)
    }

    /// Fields for a discrete edge target, in target ID, generation and action ID order.
    pub fn target(&self, index: u16) -> Result<(u64, u64, u64), RecordError> {
        if !(1..=MAX_TICKET).contains(&self.ticket)
            || self.grant == 0
            || (index != DISMISS
                && !(1..=self.notice.actions.len().min(4)).contains(&usize::from(index)))
        {
            return Err(RecordError);
        }
        Ok((
            self.ticket * 8 + u64::from(index),
            self.grant,
            u64::from(index),
        ))
    }
}

impl Outcome {
    pub fn encode(self, id: Identity) -> Result<[u8; 32], RecordError> {
        let (code, index) = match self {
            Self::Activated(index @ 1..=4) => (1, index),
            Self::Activated(_) => return Err(RecordError),
            Self::Dismissed => (2, 0),
            Self::Expired => (3, 0),
            Self::Refused => (4, 0),
        };
        id.header(b"SNR1", code, index)
    }
    pub fn decode(bytes: &[u8], expected: Identity, actions: usize) -> Result<Self, RecordError> {
        let (id, code, index) = Identity::parse(bytes, b"SNR1")?;
        if bytes.len() != 32 || id != expected || actions > 4 {
            return Err(RecordError);
        }
        match (code, index) {
            (1, 1..=4) if usize::from(index) <= actions => Ok(Self::Activated(index)),
            (2, 0) => Ok(Self::Dismissed),
            (3, 0) => Ok(Self::Expired),
            (4, 0) => Ok(Self::Refused),
            _ => Err(RecordError),
        }
    }
}
