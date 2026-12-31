//! `FrameCommit` at draft shell revision 20: up to 128 targets, with their
//! flags. The rows are spliced into a revision 19 panel record that has none.
use super::Limits;
use super::pointer::{TARGET_BYTES, decode_target, encode_target};
use super::{get, put};
use crate::ContentTarget;
use crate::shell_files::{
    SHELL_FILE_HEADER_BYTES, SHELL_FILE_MAX_CANDIDATE_BYTES, SHELL_FRAME_REVISION, ShellFileClass,
    ShellFileCodecError, ShellFileHeader, ShellFilePayloadError, ShellFrameCommit,
    ShellFrameRecord, decode_panel_frame_record, encode_panel_frame_record,
};

pub const MAX_TARGETS: usize = 128;

const SCENE_BYTES_AT: usize = SHELL_FILE_HEADER_BYTES + 8;
const SCENE_AT: usize = SHELL_FILE_HEADER_BYTES + 16;
/// Surfaces and placements, then targets and a reserved half.
const COUNTS_AT: usize = SCENE_AT + 64;
const TARGETS_AT: usize = SCENE_AT + 68;
const ROWS_AT: usize = SCENE_AT + 72;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CommitError {
    Record(ShellFilePayloadError),
    /// More targets than `max_candidate_targets`.
    OverLimits,
}

impl<E: Into<ShellFilePayloadError>> From<E> for CommitError {
    fn from(error: E) -> Self {
        Self::Record(error.into())
    }
}

/// A commit of the bar and its popout. The revision 19 panel codec handles
/// everything but the targets, so `commit` itself holds none. An overlay is not
/// supported.
pub fn encode_commit(
    header: ShellFileHeader,
    limits: &Limits,
    commit: &ShellFrameCommit,
    targets: &[(ContentTarget, u32)],
) -> Result<Vec<u8>, CommitError> {
    if targets.len() > MAX_TARGETS || !commit.candidate.targets.is_empty() {
        return Err(ShellFilePayloadError::Value.into());
    }
    if targets.len() > limits.base.max_candidate_targets as usize {
        return Err(CommitError::OverLimits);
    }
    // shortcut: this copies the commit's few rows; borrow if commits get hot.
    let record = ShellFrameRecord::Commit(commit.clone());
    let mut bytes = encode_panel_frame_record(header, &record, SHELL_FRAME_REVISION)?;
    let surfaces = commit.candidate.surfaces.len();
    let mut rows = Vec::with_capacity(targets.len() * TARGET_BYTES);
    for (target, flags) in targets {
        if usize::from(target.surface_index) >= surfaces {
            return Err(ShellFilePayloadError::Value.into());
        }
        rows.extend(encode_target(limits, target, *flags)?);
    }
    let at = ROWS_AT + surfaces * 96;
    let size = (bytes.len() + rows.len()) as u32;
    put(&mut bytes, 0, size);
    put(
        &mut bytes,
        SCENE_BYTES_AT,
        (at - SCENE_AT + rows.len()) as u32,
    );
    put(&mut bytes, TARGETS_AT, targets.len() as u32);
    bytes.splice(at..at, rows);
    Ok(bytes)
}

pub fn decode_commit(
    limits: &Limits,
    bytes: &[u8],
) -> Result<(ShellFrameCommit, Vec<(ContentTarget, u32)>), CommitError> {
    let length = CommitError::from(ShellFileCodecError::Length);
    if bytes.len() < ROWS_AT || get(bytes, 0) as usize != bytes.len() {
        return Err(length);
    }
    let surfaces = match get(bytes, COUNTS_AT) {
        0x0001_0001 => 1,
        0x0002_0002 => 2,
        _ => return Err(ShellFilePayloadError::Value.into()),
    };
    let count = usize::from(u16::from_le_bytes([
        bytes[TARGETS_AT],
        bytes[TARGETS_AT + 1],
    ]));
    if count > MAX_TARGETS {
        return Err(ShellFilePayloadError::Value.into());
    }
    let at = ROWS_AT + surfaces * 96;
    let end = at + count * TARGET_BYTES;
    if bytes.len() < end || get(bytes, SCENE_BYTES_AT) as usize != end - SCENE_AT {
        return Err(length);
    }
    let mut old = [&bytes[..at], &bytes[end..]].concat();
    let size = old.len() as u32;
    put(&mut old, 0, size);
    put(&mut old, SCENE_BYTES_AT, (at - SCENE_AT) as u32);
    old[TARGETS_AT..TARGETS_AT + 2].fill(0);
    let record = decode_panel_frame_record(
        &old,
        ShellFileClass::Candidate,
        SHELL_FRAME_REVISION,
        SHELL_FILE_MAX_CANDIDATE_BYTES,
    )?;
    let ShellFrameRecord::Commit(commit) = record else {
        return Err(ShellFileCodecError::Kind.into());
    };
    if count > limits.base.max_candidate_targets as usize {
        return Err(CommitError::OverLimits);
    }
    let mut targets = Vec::with_capacity(count);
    for row in bytes[at..end].as_chunks::<TARGET_BYTES>().0 {
        let (target, flags) = decode_target(limits, row)?;
        if usize::from(target.surface_index) >= surfaces {
            return Err(ShellFilePayloadError::Value.into());
        }
        targets.push((target, flags));
    }
    Ok((commit, targets))
}
