//! Draft shell revision 22 (`spec/sophia-shell-r22.md`): selection, Limits,
//! the allocation and frame records, pull discovery and how it is judged, the loans
//! of pixel sources, and the `OutputBindings` object, kind 9. The general envelope codec does not know
//! this object, so its envelope is read and written here.
use crate::byte_cursor::Cursor;
use crate::shell_files::{
    SHELL_FILE_API_VERSION, SHELL_FILE_HEADER_BYTES, ShellFileCodecError, ShellFilePayloadError,
};
use crate::{ContentGrant, ContentOutputId, TransactionId};
use std::ops::RangeInclusive;

pub mod allocation;
pub mod client;
pub mod discovery;
pub mod frame;
pub mod input;
pub mod loans;
pub mod matching;
pub mod record;
pub mod selection;

pub const OUTPUT_BINDINGS: u16 = 9;
pub const MAX_BINDING_ROWS: usize = 19;

const MAX_OUTPUTS: usize = 16;
const SOURCES: RangeInclusive<u32> = 1..=3;
const PREFIX_BYTES: usize = SHELL_FILE_HEADER_BYTES + 48;
const ROW_BYTES: usize = 40;

/// Why an output has no bar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum UnboundReason {
    UnsupportedScale = 1,
    NoSource = 2,
    LeftOut = 3,
    SourceSettling = 4,
    GenerationsExhausted = 5,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingState {
    Bound {
        generation: u64,
        source: u32,
    },
    /// The values of the binding that is being retired.
    Retiring {
        generation: u64,
        source: u32,
    },
    Unbound(UnboundReason),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputBinding {
    pub output: ContentOutputId,
    pub state: BindingState,
}

/// One whole publication. The caller checks what one object cannot show: that
/// `bindings_revision` rises by one and that `facts_generation` is that of the
/// `Outputs` it holds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutputBindings {
    pub transaction: TransactionId,
    pub grant: ContentGrant,
    pub facts_generation: u64,
    pub bindings_revision: u64,
    /// In the order of the record, which has no meaning.
    pub rows: Vec<OutputBinding>,
}

type Checked<T> = Result<T, ShellFilePayloadError>;

fn require(valid: bool, error: impl Into<ShellFilePayloadError>) -> Checked<()> {
    if valid { Ok(()) } else { Err(error.into()) }
}

impl OutputBindings {
    /// `max_bar_sources` is the value of the connection's Limits, 1 to 3.
    fn check(&self, max_bar_sources: u32) -> Checked<()> {
        require(
            SOURCES.contains(&max_bar_sources),
            ShellFilePayloadError::Value,
        )?;
        require(
            self.rows.len() <= MAX_BINDING_ROWS,
            ShellFileCodecError::Length,
        )?;
        require(
            self.transaction.is_valid()
                && self.grant.connection_epoch != 0
                && self.grant.content_grant_epoch != 0
                && self.facts_generation != 0
                && self.bindings_revision != 0,
            ShellFilePayloadError::Identity,
        )?;
        let mut not_retiring = 0;
        for (at, row) in self.rows.iter().enumerate() {
            require(
                row.output.id != 0 && row.output.generation != 0,
                ShellFilePayloadError::Identity,
            )?;
            let held = row.state.held();
            if let Some((generation, source)) = held {
                require(generation != 0, ShellFilePayloadError::Identity)?;
                require(
                    (1..=max_bar_sources).contains(&source),
                    ShellFilePayloadError::Value,
                )?;
            }
            not_retiring += usize::from(!matches!(row.state, BindingState::Retiring { .. }));
            let repeated = self.rows[..at].iter().any(|earlier| {
                earlier.output.id == row.output.id
                    || held
                        .zip(earlier.state.held())
                        .is_some_and(|(a, b)| a.0 == b.0 || a.1 == b.1)
            });
            require(!repeated, ShellFilePayloadError::Value)?;
        }
        // Each row that is not Retiring has a row in Outputs, which holds 16.
        require(not_retiring <= MAX_OUTPUTS, ShellFilePayloadError::Value)
    }

    /// The whole file, envelope included.
    ///
    /// # Errors
    /// Any value that [`OutputBindings::decode`] would refuse.
    pub fn encode(&self, max_bar_sources: u32) -> Checked<Vec<u8>> {
        self.check(max_bar_sources)?;
        let size = PREFIX_BYTES + ROW_BYTES * self.rows.len();
        let mut bytes = Vec::with_capacity(size);
        bytes.extend((size as u32).to_le_bytes());
        bytes.extend(SHELL_FILE_API_VERSION.to_le_bytes());
        bytes.extend(OUTPUT_BINDINGS.to_le_bytes());
        // The submission id and the sequence of an object are zero.
        for word in [self.grant.connection_epoch, 0, 0] {
            bytes.extend(word.to_le_bytes());
        }
        for word in [
            self.transaction.raw(),
            self.grant.connection_epoch,
            self.grant.content_grant_epoch,
            self.facts_generation,
            // The row count, then a reserved word.
            self.rows.len() as u64,
            self.bindings_revision,
        ] {
            bytes.extend(word.to_le_bytes());
        }
        for row in &self.rows {
            let (state, reason) = match row.state {
                BindingState::Bound { .. } => (1u16, 0),
                BindingState::Retiring { .. } => (2, 0),
                BindingState::Unbound(reason) => (3, reason as u16),
            };
            let (generation, source) = row.state.held().unwrap_or((0, 0));
            for word in [row.output.id, row.output.generation, generation] {
                bytes.extend(word.to_le_bytes());
            }
            bytes.extend(state.to_le_bytes());
            bytes.extend(reason.to_le_bytes());
            bytes.extend(source.to_le_bytes());
            bytes.extend([0; 8]);
        }
        Ok(bytes)
    }

    /// Reads one whole file. The caller has selected revision 22.
    ///
    /// # Errors
    /// Any record that the draft does not allow, or a `max_bar_sources` that
    /// is not 1 to 3.
    pub fn decode(bytes: &[u8], max_bar_sources: u32) -> Checked<Self> {
        let rows = bytes
            .len()
            .checked_sub(PREFIX_BYTES)
            .filter(|rest| rest % ROW_BYTES == 0 && rest / ROW_BYTES <= MAX_BINDING_ROWS)
            .ok_or(ShellFileCodecError::Length)?
            / ROW_BYTES;
        // The length is exact from here on, so no read below can fall short.
        let mut r = Cursor::new(bytes);
        let mut word = || r.u64().map_err(|_| ShellFileCodecError::Length);
        let first = word()?;
        require(
            first as u32 as usize == bytes.len(),
            ShellFileCodecError::Length,
        )?;
        require(
            (first >> 32) as u16 == SHELL_FILE_API_VERSION,
            ShellFileCodecError::Version,
        )?;
        require(
            (first >> 48) as u16 == OUTPUT_BINDINGS,
            ShellFileCodecError::Kind,
        )?;
        let epoch = word()?;
        require(word()? == 0 && word()? == 0, ShellFileCodecError::Identity)?;
        let transaction = TransactionId::from_raw(word()?);
        let grant = ContentGrant {
            connection_epoch: word()?,
            content_grant_epoch: word()?,
        };
        require(
            epoch == grant.connection_epoch,
            ShellFileCodecError::Identity,
        )?;
        let facts_generation = word()?;
        // The count and the reserved word above it, which is zero.
        require(word()? == rows as u64, ShellFileCodecError::Length)?;
        let mut value = Self {
            transaction,
            grant,
            facts_generation,
            bindings_revision: word()?,
            rows: Vec::with_capacity(rows),
        };
        for _ in 0..rows {
            let output = ContentOutputId {
                id: word()?,
                generation: word()?,
            };
            let generation = word()?;
            let tail = word()?;
            let source = (tail >> 32) as u32;
            let state = match (tail as u16, (tail >> 16) as u16) {
                (1, 0) => BindingState::Bound { generation, source },
                (2, 0) => BindingState::Retiring { generation, source },
                (3, reason) if generation == 0 && source == 0 => {
                    BindingState::Unbound(UnboundReason::read(reason)?)
                }
                _ => return Err(ShellFilePayloadError::Value),
            };
            require(word()? == 0, ShellFileCodecError::Reserved)?;
            value.rows.push(OutputBinding { output, state });
        }
        value.check(max_bar_sources)?;
        Ok(value)
    }
}

impl BindingState {
    /// The binding generation and source of a row that has them.
    pub fn held(self) -> Option<(u64, u32)> {
        match self {
            Self::Bound { generation, source } | Self::Retiring { generation, source } => {
                Some((generation, source))
            }
            Self::Unbound(_) => None,
        }
    }
}

impl UnboundReason {
    fn read(value: u16) -> Checked<Self> {
        Ok(match value {
            1 => Self::UnsupportedScale,
            2 => Self::NoSource,
            3 => Self::LeftOut,
            4 => Self::SourceSettling,
            5 => Self::GenerationsExhausted,
            _ => return Err(ShellFilePayloadError::Value),
        })
    }
}
