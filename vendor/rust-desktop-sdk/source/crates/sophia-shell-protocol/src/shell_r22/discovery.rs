//! `SP2D`, the discovery record of `pixel-pull-v1` at draft revision 22: every
//! live target, with its binding and source. Only Session writes one, so it is
//! only read here. The caller checks what one record cannot show: that the
//! connection is its own, and that each target is a grant and binding it holds.
use super::{Checked, SOURCES, require};
use crate::byte_cursor::Cursor;
use crate::shell_files::{ShellFileCodecError, ShellFilePayloadError};
use crate::{ContentAllocationId, ContentGrant, ContentOutputId};

const HEADER_BYTES: usize = 40;
const ROW_BYTES: usize = 64;
/// Three bars, a popout and an overlay.
const MAX_ROWS: usize = 5;

pub const MAX_DISCOVERY_BYTES: usize = HEADER_BYTES + MAX_ROWS * ROW_BYTES;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetRole {
    Bar,
    Popout,
    Overlay,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target {
    pub allocation: ContentAllocationId,
    pub output: ContentOutputId,
    pub width: u64,
    pub height: u64,
    pub binding_generation: u64,
    pub source: u32,
    pub role: TargetRole,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Discovery {
    pub grant: ContentGrant,
    pub channel: u64,
    /// In the order of the record, which has no meaning.
    pub targets: Vec<Target>,
}

/// Reads one whole record. `overlay` says that the connection selected
/// `CONTENT_OVERLAY`.
///
/// # Errors
/// Any record that the draft does not allow.
pub fn decode(bytes: &[u8], overlay: bool) -> Checked<Discovery> {
    // Without the overlay four rows are the most, as the rules for rows imply.
    let rows = bytes
        .len()
        .checked_sub(HEADER_BYTES)
        .filter(|rest| rest % ROW_BYTES == 0 && rest / ROW_BYTES <= MAX_ROWS)
        .ok_or(ShellFileCodecError::Length)?
        / ROW_BYTES;
    // The length is exact from here on, so no read below can fall short.
    let mut r = Cursor::new(bytes);
    let mut word = || r.u64().map_err(|_| ShellFileCodecError::Length);
    let first = word()?;
    require(
        first as u32 == u32::from_le_bytes(*b"SP2D"),
        ShellFileCodecError::Kind,
    )?;
    require(
        (first >> 32) as usize == bytes.len(),
        ShellFileCodecError::Length,
    )?;
    let grant = ContentGrant {
        connection_epoch: word()?,
        content_grant_epoch: word()?,
    };
    let channel = word()?;
    require(
        grant.connection_epoch != 0 && grant.content_grant_epoch != 0 && channel != 0,
        ShellFilePayloadError::Identity,
    )?;
    // The count and the reserved word above it, which is zero.
    require(word()? == rows as u64, ShellFileCodecError::Length)?;
    let mut targets = Vec::with_capacity(rows);
    for _ in 0..rows {
        let words = [
            word()?,
            word()?,
            word()?,
            word()?,
            word()?,
            word()?,
            word()?,
        ];
        require(!words.contains(&0), ShellFilePayloadError::Identity)?;
        let [
            id,
            generation,
            output,
            output_generation,
            width,
            height,
            binding_generation,
        ] = words;
        let tail = word()?;
        let source = tail as u32;
        require(SOURCES.contains(&source), ShellFilePayloadError::Value)?;
        let role = match tail >> 32 {
            1 => TargetRole::Bar,
            2 => TargetRole::Popout,
            4 if overlay => TargetRole::Overlay,
            _ => return Err(ShellFilePayloadError::Value),
        };
        targets.push(Target {
            allocation: ContentAllocationId { id, generation },
            output: ContentOutputId {
                id: output,
                generation: output_generation,
            },
            width,
            height,
            binding_generation,
            source,
            role,
        });
    }
    require(agree(&targets), ShellFilePayloadError::Value)?;
    Ok(Discovery {
        grant,
        channel,
        targets,
    })
}

/// Each bar has its own output, binding and source. There is at most one popout
/// and one overlay, and each has those three values of one bar, its parent.
fn agree(targets: &[Target]) -> bool {
    let place = |t: &Target| (t.output, t.binding_generation, t.source);
    targets.iter().enumerate().all(|(at, t)| {
        let parent = t.role == TargetRole::Bar
            || targets
                .iter()
                .any(|bar| bar.role == TargetRole::Bar && place(bar) == place(t));
        let repeated = targets[..at].iter().any(|e| {
            e.allocation.id == t.allocation.id
                || e.role == t.role
                    && (t.role != TargetRole::Bar
                        || e.output.id == t.output.id
                        || e.binding_generation == t.binding_generation
                        || e.source == t.source)
        });
        parent && !repeated
    })
}
