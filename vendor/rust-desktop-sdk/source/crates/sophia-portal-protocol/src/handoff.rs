//! Passive handoff-v1 records. Only the owner selects namespaces and paths.
use crate::RecordError;

pub const MAX_FILE: u64 = 65536;
pub const READ_BYTES: u32 = 4128;
const URI_TYPE: &str = "text/uri-list";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum Operation {
    Open = 1,
    Save,
    Http,
    Https,
    Mailto,
    Tel,
}

impl Operation {
    pub fn file(self) -> bool {
        matches!(self, Self::Open | Self::Save)
    }

    pub fn accepts_uri(self, uri: &[u8]) -> bool {
        if !(1..=2048).contains(&uri.len())
            || !uri.iter().all(|b| b.is_ascii_graphic() && *b != b'\\')
        {
            return false;
        }
        let prefix: &[u8] = match self {
            Self::Open | Self::Save => return false,
            Self::Http => b"http://",
            Self::Https => b"https://",
            Self::Mailto => b"mailto:",
            Self::Tel => b"tel:",
        };
        uri.strip_prefix(prefix)
            .and_then(|s| s.first())
            .is_some_and(|first| {
                !matches!(self, Self::Http | Self::Https) || !b"/?#".contains(first)
            })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub operation: Operation,
    pub grant: u64,
    pub transfer: u64,
    pub generation: u64,
}

impl Identity {
    fn header(self, magic: &[u8; 4], index: u16) -> Result<[u8; 32], RecordError> {
        if [self.grant, self.transfer, self.generation].contains(&0) {
            return Err(RecordError);
        }
        let mut out = [0; 32];
        out[..4].copy_from_slice(magic);
        out[4..6].copy_from_slice(&(self.operation as u16).to_le_bytes());
        out[6..8].copy_from_slice(&index.to_le_bytes());
        out[8..16].copy_from_slice(&self.grant.to_le_bytes());
        out[16..24].copy_from_slice(&self.transfer.to_le_bytes());
        out[24..32].copy_from_slice(&self.generation.to_le_bytes());
        Ok(out)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    id: Identity,
    types: Vec<String>,
}

fn concrete(ty: &str) -> bool {
    let part = |s: &str| {
        s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&b))
    };
    ty.len() <= 255
        && ty
            .split_once('/')
            .is_some_and(|(major, minor)| part(major) && part(minor))
}

fn word(b: &[u8]) -> u64 {
    u64::from_le_bytes(b.try_into().unwrap())
}

impl Offer {
    pub fn new(id: Identity, types: Vec<String>) -> Result<Self, RecordError> {
        id.header(b"SHO1", 0)?;
        if !(1..=16).contains(&types.len())
            || types
                .iter()
                .enumerate()
                .any(|(i, t)| !concrete(t) || types[..i].contains(t))
            || (!id.operation.file() && types != [URI_TYPE])
        {
            return Err(RecordError);
        }
        Ok(Self { id, types })
    }

    pub fn identity(&self) -> Identity {
        self.id
    }

    pub fn types(&self) -> &[String] {
        &self.types
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = self
            .id
            .header(b"SHO1", self.types.len() as u16)
            .expect("validated offer")
            .to_vec();
        for ty in &self.types {
            out.push(ty.len() as u8);
            out.extend(ty.as_bytes());
        }
        out
    }

    pub fn decode(b: &[u8], operation: Operation, grant: u64) -> Result<Self, RecordError> {
        if b.len() < 32 || b.len() > READ_BYTES as usize {
            return Err(RecordError);
        }
        let id = Identity {
            operation,
            grant,
            transfer: word(&b[16..24]),
            generation: word(&b[24..32]),
        };
        let count = u16::from_le_bytes([b[6], b[7]]);
        if !(1..=16).contains(&count) || id.header(b"SHO1", count)? != b[..32] {
            return Err(RecordError);
        }
        let mut tail = &b[32..];
        let mut types = Vec::new();
        for _ in 0..count {
            let (&n, rest) = tail.split_first().ok_or(RecordError)?;
            let (ty, rest) = rest.split_at_checked(n.into()).ok_or(RecordError)?;
            types.push(str::from_utf8(ty).map_err(|_| RecordError)?.to_owned());
            tail = rest;
        }
        if !tail.is_empty() {
            return Err(RecordError);
        }
        Self::new(id, types)
    }

    /// Index zero cancels. Only a save declares the length in advance.
    pub fn select(&self, index: u16, size: u64) -> Result<Selection, RecordError> {
        if usize::from(index) > self.types.len()
            || size > MAX_FILE
            || (size != 0 && (index == 0 || self.id.operation != Operation::Save))
        {
            return Err(RecordError);
        }
        Ok(Selection {
            id: self.id,
            index,
            size,
        })
    }

    pub fn decode_selection(&self, b: &[u8]) -> Result<Selection, RecordError> {
        if b.len() != 40 {
            return Err(RecordError);
        }
        let selected = self.select(u16::from_le_bytes([b[6], b[7]]), word(&b[32..]))?;
        if selected.encode() != b {
            return Err(RecordError);
        }
        Ok(selected)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    id: Identity,
    index: u16,
    size: u64,
}

impl Selection {
    pub fn index(self) -> u16 {
        self.index
    }
    pub fn declared(self) -> u64 {
        self.size
    }

    fn packet(self, magic: &[u8; 4], size: u64) -> [u8; 40] {
        let mut bytes = [0; 40];
        bytes[..32].copy_from_slice(
            &self
                .id
                .header(magic, self.index)
                .expect("validated selection"),
        );
        bytes[32..].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    pub fn encode(self) -> [u8; 40] {
        self.packet(b"SHS1", self.size)
    }

    pub fn descriptor(self, size: u64) -> Result<[u8; 40], RecordError> {
        if self.index == 0
            || !self.id.operation.file()
            || size > MAX_FILE
            || (self.id.operation == Operation::Save && self.size != size)
        {
            return Err(RecordError);
        }
        Ok(self.packet(b"SHF1", size))
    }

    pub fn receipt(self, size: u64, uri: &[u8]) -> Result<Vec<u8>, RecordError> {
        if self.id.operation.file() {
            self.descriptor(size)?;
            if !uri.is_empty() {
                return Err(RecordError);
            }
        } else if self.index == 0 || size != uri.len() as u64 || !self.id.operation.accepts_uri(uri)
        {
            return Err(RecordError);
        }
        let mut bytes = self.packet(b"SHR1", size).to_vec();
        bytes.extend(uri);
        Ok(bytes)
    }

    pub fn decode_receipt(self, b: &[u8]) -> Result<(u64, &[u8]), RecordError> {
        if b.len() < 40 {
            return Err(RecordError);
        }
        let size = word(&b[32..40]);
        let uri = &b[40..];
        if self.receipt(size, uri)? != b {
            return Err(RecordError);
        }
        Ok((size, uri))
    }
}
