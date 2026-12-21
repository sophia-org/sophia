//! The private v1 records in docs/sophia-driver-files.md.
use sophia_protocol::InputEventKind;

pub(super) const BYTES: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Key,
    Button,
    Motion,
}

/// An event body has no authority or origin. Do not format its contents.
#[derive(Clone, Copy)]
pub struct Transition {
    pub kind: InputEventKind,
    /// Only the delivery owner can produce a repeat.
    pub repeat: bool,
    pub x: i32,
    pub y: i32,
}

impl Transition {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let ([[16, 0, kind, pressed], code, x, y], []) = bytes.as_chunks::<4>() else {
            return None;
        };
        let code = u32::from_le_bytes(*code);
        let x = i32::from_le_bytes(*x);
        let y = i32::from_le_bytes(*y);
        let pressed = *pressed;
        let kind = match (*kind, code, pressed) {
            (1, 1..=767, 0 | 1) if x == 0 && y == 0 => InputEventKind::Key {
                keycode: code,
                pressed: pressed == 1,
            },
            (2, 272..=276, 0 | 1) => InputEventKind::PointerButton {
                button: code,
                pressed: pressed == 1,
            },
            (3, 0, 0) => InputEventKind::PointerMotion,
            _ => return None,
        };
        Some(Self {
            kind,
            x,
            y,
            repeat: false,
        })
    }
}

impl Kind {
    pub(super) fn of(kind: InputEventKind) -> Kind {
        match kind {
            InputEventKind::Key { .. } => Kind::Key,
            InputEventKind::PointerButton { .. } => Kind::Button,
            InputEventKind::PointerMotion => Kind::Motion,
            _ => unreachable!("only decoded transitions enter the queue"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Outcome {
    Applied = 0,
    NotTargetable = 1,
    Protected = 2,
    EpochChanged = 3,
    GrantEnded = 4,
    TargetRetired = 5,
    Expired = 6,
    Unavailable = 7,
}

impl Outcome {
    pub(crate) fn encode(self, sequence: u64) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(BYTES);
        bytes.extend(sequence.to_le_bytes());
        bytes.extend(if self == Self::Applied { 1u32 } else { 2u32 }.to_le_bytes());
        bytes.extend((self as u32).to_le_bytes());
        bytes
    }
}
