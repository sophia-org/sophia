//! Native text v1. These records contain no routing or input authority.
//! Text and context are intentionally absent from debug output.

pub const HEADER: usize = 60;
pub const MAX_TEXT: usize = 256;
pub const MAX_CONTEXT: usize = 512;
pub const MAX_FRAME: usize = HEADER + MAX_TEXT + MAX_CONTEXT;
pub const TEXT: u16 = 1;
pub const KEYS: u16 = 2;
pub const METHOD: u16 = 4;
pub const REPEAT: u16 = 8;
pub const REPLACE: u16 = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum Kind {
    Bind = 1,
    Focus,
    Key,
    Commit,
    Preedit,
    Cancel,
    Edit,
    End,
    Ack,
    Compose,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Editor,
    Method,
}

impl Role {
    pub fn file(self) -> &'static [u8] {
        match self {
            Self::Editor => b"text-v1",
            Self::Method => b"compose-v1",
        }
    }

    pub fn allows(self, flags: u16) -> bool {
        match self {
            Self::Editor => matches!(flags, 1 | 3 | 5 | 7),
            Self::Method => flags == TEXT | METHOD,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Identity {
    pub lease: u64,
    pub event: u64,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Invalid;

/// Offsets index bytes. The order of cursor and anchor preserves selection direction.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Selection {
    pub cursor: u16,
    pub anchor: u16,
}

impl Selection {
    pub fn fits(self, text: &str) -> bool {
        text.is_char_boundary(self.cursor.into()) && text.is_char_boundary(self.anchor.into())
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct Record {
    pub kind: Kind,
    pub id: Identity,
    pub flags: u16,
    pub device: u64,
    pub keycode: u32,
    pub keysym: u32,
    pub modifiers: u16,
    pub code: u16,
    pub selection: Selection,
    pub text: String,
    pub context: String,
}

impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Record")
            .field("kind", &self.kind)
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl Record {
    pub fn new(kind: Kind, id: Identity) -> Self {
        Self {
            kind,
            id,
            flags: 0,
            device: 0,
            keycode: 0,
            keysym: 0,
            modifiers: 0,
            code: 0,
            selection: Selection::default(),
            text: String::new(),
            context: String::new(),
        }
    }

    pub fn valid(&self) -> bool {
        use Kind::*;
        if self.kind == Bind {
            if self.id != Identity::default() {
                return false;
            }
        } else if self.id.lease == 0 || self.id.event == 0 || self.id.revision == 0 {
            return false;
        }
        if self.text.len() > MAX_TEXT
            || self.context.len() > MAX_CONTEXT
            || self.text.contains('\0')
            || self.context.contains('\0')
            || (matches!(self.kind, Commit | Preedit | Compose) == self.text.is_empty())
            || (!matches!(self.kind, Ack | Compose) && !self.context.is_empty())
            || (self.kind != Key && (self.device != 0 || self.keycode != 0 || self.keysym != 0))
            || (!matches!(self.kind, Key | Edit) && self.modifiers != 0)
            || (!matches!(self.kind, Key | Edit | End) && self.code != 0)
        {
            return false;
        }
        let empty = self.selection == Selection::default();
        match self.kind {
            Bind | Focus => Role::Editor.allows(self.flags) && empty,
            Key => {
                self.flags == 0
                    && empty
                    && self.device != 0
                    && (1..=767).contains(&self.keycode)
                    && self.modifiers <= 31
                    && (1..=3).contains(&self.code)
            }
            Commit => {
                self.flags & !(REPEAT | REPLACE) == 0
                    && if self.flags & REPLACE == 0 {
                        empty
                    } else {
                        // Only the two participants holding the acknowledged context can check its boundaries.
                        usize::from(self.selection.cursor.max(self.selection.anchor)) <= MAX_CONTEXT
                    }
            }
            Preedit => self.flags == 0 && self.selection.fits(&self.text),
            Cancel => self.flags == 0 && empty,
            Edit => {
                self.flags & !REPEAT == 0
                    && empty
                    && match self.code {
                        1..=4 => self.modifiers <= 1,
                        5..=6 => self.modifiers == 0,
                        _ => false,
                    }
            }
            End => self.flags == 0 && empty && (1..=7).contains(&self.code),
            Ack => self.flags == 0 && self.selection.fits(&self.context),
            Compose => self.flags & !REPEAT == 0 && self.selection.fits(&self.context),
        }
    }

    /// Check an answer against the exact event still held by its sender.
    pub fn accepts(&self, answer: &Self, grant: u16) -> bool {
        use Kind::*;
        if self.id != answer.id || !answer.valid() {
            return false;
        }
        match self.kind {
            Compose => {
                grant & METHOD != 0
                    && matches!(answer.kind, Commit | Cancel | Preedit)
                    && answer.flags & REPEAT == 0
                    && (answer.flags & REPLACE == 0 || answer.selection.fits(&self.context))
            }
            Focus | Key | Commit | Preedit | Cancel | Edit => {
                answer.kind == Ack && (grant & METHOD != 0 || answer.context.is_empty())
            }
            Bind | Ack | End => false,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, Invalid> {
        if !self.valid() {
            return Err(Invalid);
        }
        let mut out = Vec::with_capacity(HEADER + self.text.len() + self.context.len());
        out.extend_from_slice(b"STX1");
        out.extend_from_slice(&(self.kind as u16).to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        for v in [self.id.lease, self.id.event, self.id.revision, self.device] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.keycode.to_le_bytes());
        out.extend_from_slice(&self.keysym.to_le_bytes());
        for v in [
            self.modifiers,
            self.code,
            self.selection.cursor,
            self.selection.anchor,
            self.text.len() as u16,
            self.context.len() as u16,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(self.text.as_bytes());
        out.extend_from_slice(self.context.as_bytes());
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Invalid> {
        use Kind::*;
        if !(HEADER..=MAX_FRAME).contains(&bytes.len()) || &bytes[..4] != b"STX1" {
            return Err(Invalid);
        }
        let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let wide =
            |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("header checked"));
        let kinds = [
            Bind, Focus, Key, Commit, Preedit, Cancel, Edit, End, Ack, Compose,
        ];
        let kind = *kinds
            .get(usize::from(word(4).checked_sub(1).ok_or(Invalid)?))
            .ok_or(Invalid)?;
        let (n, m) = (usize::from(word(56)), usize::from(word(58)));
        if n > MAX_TEXT || m > MAX_CONTEXT || HEADER + n + m != bytes.len() {
            return Err(Invalid);
        }
        let (text, context) = bytes[HEADER..].split_at(n);
        let rec = Self {
            kind,
            flags: word(6),
            id: Identity {
                lease: wide(8),
                event: wide(16),
                revision: wide(24),
            },
            device: wide(32),
            keycode: u32::from_le_bytes(bytes[40..44].try_into().map_err(|_| Invalid)?),
            keysym: u32::from_le_bytes(bytes[44..48].try_into().map_err(|_| Invalid)?),
            modifiers: word(48),
            code: word(50),
            selection: Selection {
                cursor: word(52),
                anchor: word(54),
            },
            text: std::str::from_utf8(text).map_err(|_| Invalid)?.to_owned(),
            context: std::str::from_utf8(context)
                .map_err(|_| Invalid)?
                .to_owned(),
        };
        rec.valid().then_some(rec).ok_or(Invalid)
    }
}
