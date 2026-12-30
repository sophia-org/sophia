//! Private 9P pixel records shared by windows and components. The role
//! supplies the authenticated route and owns its own admission and journal.
//! No producer-supplied address or descriptor is part of an offer.
use super::{Request, Scope, WindowImageLayout};
use sophia_9p::Errno;
use sophia_protocol::{
    ContentGrant, ContentReason, ContentResourceId, ContentResourceStatus, Rect,
    ShellContentRecord, Size, TransactionId, shell_files::ShellFileTransactionRecord,
};

pub const FILE: &[u8] = b"pixel-pull-v1";
pub const EVENT_SIZE: usize = 96;
pub const OFFER_SIZE: usize = 128;

fn numbered(magic: &[u8; 4], size: usize, words: &[u64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(size);
    bytes.extend_from_slice(magic);
    bytes.extend_from_slice(&(size as u32).to_le_bytes());
    for n in words {
        bytes.extend_from_slice(&n.to_le_bytes());
    }
    bytes
}
fn word(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}
fn int(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

pub fn discovery(
    pull: bool,
    epochs: [u64; 3],
    topology: u64,
    sites: impl ExactSizeIterator<Item = ([u64; 2], [u64; 2], Size)>,
) -> Vec<u8> {
    let mut b = numbered(
        if pull { b"SP1D" } else { b"ST1D" },
        40 + 48 * sites.len(),
        &[epochs[0], epochs[1], epochs[2], topology],
    );
    for (allocation, output, size) in sites {
        for n in allocation
            .into_iter()
            .chain(output)
            .chain([size.width as u64, size.height as u64])
        {
            b.extend_from_slice(&n.to_le_bytes());
        }
    }
    b
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loan {
    pub number: u64,
    pub resource: ContentResourceId,
}

impl Loan {
    pub fn event(
        self,
        pull: bool,
        scope: Scope,
        seq: u64,
        event: Result<Request, ContentReason>,
    ) -> Vec<u8> {
        let mut b = numbered(
            match (pull, event.is_err()) {
                (true, true) => b"SP1R",
                (true, false) => b"SP1Q",
                (false, true) => b"ST1R",
                (false, false) => b"ST1Q",
            },
            EVENT_SIZE,
            &[
                scope.connection,
                scope.grant,
                scope.channel,
                seq,
                self.number,
                self.resource.id,
                self.resource.generation,
            ],
        );
        match event {
            Err(reason) => {
                b.resize(88, 0);
                b.extend_from_slice(&(reason as u64).to_le_bytes());
            }
            Ok(request) => {
                let r = request.area;
                for v in [r.x, r.y, r.width, r.height] {
                    b.extend_from_slice(&v.to_le_bytes())
                }
                b.extend_from_slice(&(request.bytes as u64).to_le_bytes());
                b.resize(EVENT_SIZE, 0);
            }
        }
        b
    }

    pub fn status(
        self,
        grant: ContentGrant,
        reason: ContentReason,
        extent: u64,
    ) -> ShellFileTransactionRecord {
        let status = ContentResourceStatus {
            grant,
            resource: self.resource,
            status: match reason {
                ContentReason::None => 2,
                ContentReason::Cancelled => 4,
                _ => 3,
            },
            reason: reason as u16,
            next_ordinal: 0,
            admitted_bytes: if reason == ContentReason::None {
                extent
            } else {
                0
            },
        };
        ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(self.number),
            record: ShellContentRecord::ResourceStatus(status),
        }
    }
}

/// Decode once for both roles, then match the allocation and output against
/// the role's live target before asking the common receiver for storage.
pub struct Submission {
    pub loan: Loan,
    pub allocation: [u64; 2],
    pub output: [u64; 2],
    pub damage: Rect,
    size: Size,
}

impl Submission {
    pub fn decode(b: &[u8], pull: bool, epochs: [u64; 3], topology: u64) -> Result<Self, Errno> {
        if b.len() != OFFER_SIZE
            || &b[..4] != if pull { b"SP1O" } else { b"ST1O" }
            || int(b, 4) != OFFER_SIZE as i32
        {
            return Err(Errno::EINVAL);
        }
        if [word(b, 8), word(b, 16), word(b, 24)] != epochs || word(b, 88) != topology {
            return Err(Errno::ESTALE);
        }
        let loan = Loan {
            number: word(b, 32),
            resource: ContentResourceId {
                id: word(b, 40),
                generation: word(b, 48),
            },
        };
        let size = Size {
            width: int(b, 96),
            height: int(b, 100),
        };
        if loan.number == 0
            || loan.resource.id == 0
            || loan.resource.generation == 0
            || size.width <= 0
            || size.height <= 0
            || size.width.checked_mul(4) != Some(int(b, 104))
            || int(b, 108) != 1
        {
            return Err(Errno::EINVAL);
        }
        Ok(Self {
            loan,
            size,
            allocation: [word(b, 56), word(b, 64)],
            output: [word(b, 72), word(b, 80)],
            damage: Rect {
                x: int(b, 112),
                y: int(b, 116),
                width: int(b, 120),
                height: int(b, 124),
            },
        })
    }
    pub fn layout(&self, frame: u64, expected: Size) -> Result<WindowImageLayout, Errno> {
        if self.size != expected {
            return Err(Errno::EINVAL);
        }
        Ok(WindowImageLayout {
            frame,
            size: self.size,
            stride: self.size.width as u32 * 4,
            format: 1,
        })
    }
}
