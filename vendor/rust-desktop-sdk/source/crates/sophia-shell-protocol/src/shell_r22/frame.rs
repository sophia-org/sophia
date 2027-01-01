//! The frame records of draft revision 22 that name a binding. Their layouts
//! are the older ones, with the binding generation in the place of
//! `facts_generation`. That field is 0 in every value here, in and out, so the
//! generation of `Outputs` cannot be sent as a binding. The codec checks one
//! record by itself. Session judges the generation, so one never issued still
//! decodes.
use super::{Checked, require};
use crate::ContentTarget;
use crate::shell_files::{
    SHELL_FILE_MAX_CANDIDATE_BYTES, SHELL_FRAME_REVISION, ShellFileClass, ShellFileCodecError,
    ShellFileHeader, ShellFilePayloadError, ShellFrameCommit, ShellFrameRecord,
    decode_panel_frame_record, encode_panel_frame_record,
};
use crate::shell_r20::{
    Limits,
    commit::{self, CommitError},
};

/// `FrameStreamOpen`, `Close`, `Opened`, `Closed` or `FrameOutcome`, and the
/// binding generation that it names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoundFrame {
    pub record: ShellFrameRecord,
    pub binding_generation: u64,
}

/// A `FrameCommit` of one binding's bar, or of its bar and popout. As in
/// revision 20, `commit` itself holds no targets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoundCommit {
    pub commit: ShellFrameCommit,
    pub binding_generation: u64,
    pub targets: Vec<(ContentTarget, u32)>,
}

/// # Errors
/// Any value that [`decode`] would refuse, or a `facts_generation` that is not 0.
pub fn encode(header: ShellFileHeader, frame: &BoundFrame) -> Checked<Vec<u8>> {
    let mut record = frame.record.clone();
    bind(place(&mut record)?, frame.binding_generation)?;
    encode_panel_frame_record(header, &record, SHELL_FRAME_REVISION)
}

/// # Errors
/// Any record that the draft does not allow. `FrameRefused` names no binding
/// and keeps its older codec. `FrameCommit` has [`decode_commit`].
pub fn decode(bytes: &[u8], expected: ShellFileClass) -> Checked<BoundFrame> {
    let mut record = decode_panel_frame_record(
        bytes,
        expected,
        SHELL_FRAME_REVISION,
        SHELL_FILE_MAX_CANDIDATE_BYTES,
    )?;
    let binding_generation = std::mem::take(place(&mut record)?);
    Ok(BoundFrame {
        record,
        binding_generation,
    })
}

/// # Errors
/// Any value that [`decode_commit`] would refuse, or a `facts_generation` that
/// is not 0.
pub fn encode_commit(
    header: ShellFileHeader,
    limits: &Limits,
    frame: &BoundCommit,
) -> Result<Vec<u8>, CommitError> {
    let mut value = frame.commit.clone();
    bind(
        &mut value.candidate.facts_generation,
        frame.binding_generation,
    )?;
    one_allocation_each(&value)?;
    commit::encode_commit(header, limits, &value, &frame.targets)
}

/// # Errors
/// Any record that the draft does not allow without overlays, or more targets
/// than `limits` grants.
pub fn decode_commit(limits: &Limits, bytes: &[u8]) -> Result<BoundCommit, CommitError> {
    let (mut commit, targets) = commit::decode_commit(limits, bytes)?;
    one_allocation_each(&commit)?;
    let binding_generation = std::mem::take(&mut commit.candidate.facts_generation);
    Ok(BoundCommit {
        commit,
        binding_generation,
        targets,
    })
}

/// The field that carries the binding generation.
fn place(record: &mut ShellFrameRecord) -> Checked<&mut u64> {
    match record {
        ShellFrameRecord::Open { key, .. }
        | ShellFrameRecord::Close { key, .. }
        | ShellFrameRecord::Opened { key, .. }
        | ShellFrameRecord::Closed { key, .. } => Ok(&mut key.facts_generation),
        ShellFrameRecord::Outcome {
            facts_generation, ..
        } => Ok(facts_generation),
        ShellFrameRecord::Refused { .. } | ShellFrameRecord::Commit(_) => {
            Err(ShellFileCodecError::Kind.into())
        }
    }
}

/// The older codecs refuse a zero generation, so only the field is checked.
fn bind(place: &mut u64, binding_generation: u64) -> Checked<()> {
    require(*place == 0, ShellFilePayloadError::Value)?;
    *place = binding_generation;
    Ok(())
}

/// Session never reuses an allocation id on a connection. The older codec
/// accepts one id with two generations.
fn one_allocation_each(commit: &ShellFrameCommit) -> Checked<()> {
    let repeated = matches!(&commit.candidate.surfaces[..],
        [bar, popout] if bar.allocation.id == popout.allocation.id);
    require(!repeated, ShellFilePayloadError::Value)
}
