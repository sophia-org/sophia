//! `AllocationRequest` and `AllocationResult` of draft revision 22: the older
//! file records, then the binding generation. The codec checks one record by
//! itself. Session judges the generation, so one never issued still decodes.
//!
//! shortcut: a nonzero `opening_event_id` is refused, because no selection here
//! has `NAMED_OPENINGS`. Carry the field once one does.
use super::{Checked, require};
use crate::shell_files::{
    SHELL_FILE_HEADER_BYTES, ShellFileCodecError, ShellFileHeader, ShellFileKind,
    ShellFilePayloadError, ShellFileTransactionRecord, decode_shell_file_allocation_request,
    decode_shell_file_allocation_result, encode_shell_file_allocation_request,
    encode_shell_file_allocation_result,
};

pub const REQUEST_BYTES: usize = SHELL_FILE_HEADER_BYTES + 144;
pub const RESULT_BYTES: usize = SHELL_FILE_HEADER_BYTES + 176;

/// A record and the binding generation that it names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoundRecord {
    pub value: ShellFileTransactionRecord,
    pub binding_generation: u64,
}

/// `header` is the envelope of the whole record.
///
/// # Errors
/// Any value that [`decode_request`] would refuse.
pub fn encode_request(header: ShellFileHeader, record: &BoundRecord) -> Checked<Vec<u8>> {
    let old = encode_shell_file_allocation_request(header, record.value.clone())?;
    extend(old, REQUEST_BYTES, record.binding_generation)
}

/// Checks the values that [`encode_request`] would refuse.
pub(super) fn check_request(record: &BoundRecord) -> Checked<()> {
    let header = ShellFileHeader {
        kind: ShellFileKind::AllocationRequest,
        connection_epoch: 1,
        submission_id: 1,
        sequence: 0,
    };
    encode_request(header, record).map(|_| ())
}

/// # Errors
/// Any record that the draft does not allow without named openings or overlays.
pub fn decode_request(bytes: &[u8]) -> Checked<BoundRecord> {
    // The older body, then the opening, which is zero, and the binding.
    let (old, binding_generation) = split(bytes, REQUEST_BYTES, 8)?;
    Ok(BoundRecord {
        value: decode_shell_file_allocation_request(&old)?,
        binding_generation,
    })
}

/// `header` is the envelope of the whole record.
///
/// # Errors
/// Any value that [`decode_result`] would refuse.
pub fn encode_result(header: ShellFileHeader, record: &BoundRecord) -> Checked<Vec<u8>> {
    let old = encode_shell_file_allocation_result(header, record.value.clone())?;
    extend(old, RESULT_BYTES, record.binding_generation)
}

/// # Errors
/// Any record that the draft does not allow.
pub fn decode_result(bytes: &[u8]) -> Checked<BoundRecord> {
    let (old, binding_generation) = split(bytes, RESULT_BYTES, 0)?;
    Ok(BoundRecord {
        value: decode_shell_file_allocation_result(&old)?,
        binding_generation,
    })
}

fn extend(mut bytes: Vec<u8>, size: usize, binding_generation: u64) -> Checked<Vec<u8>> {
    require(binding_generation != 0, ShellFilePayloadError::Identity)?;
    bytes.resize(size - 8, 0);
    bytes.extend(binding_generation.to_le_bytes());
    bytes[..4].copy_from_slice(&(size as u32).to_le_bytes());
    Ok(bytes)
}

/// The same record in its older size, and the binding generation. `gap` is the
/// number of bytes between the two, all zero.
fn split(bytes: &[u8], size: usize, gap: usize) -> Checked<(Vec<u8>, u64)> {
    let exact = bytes.len() == size && bytes[..4] == (size as u32).to_le_bytes();
    require(exact, ShellFileCodecError::Length)?;
    let (head, binding) = bytes
        .split_last_chunk()
        .ok_or(ShellFileCodecError::Length)?;
    let (old, gap) = head.split_at(head.len() - gap);
    require(
        gap.iter().all(|byte| *byte == 0),
        ShellFileCodecError::Reserved,
    )?;
    let binding_generation = u64::from_le_bytes(*binding);
    require(binding_generation != 0, ShellFilePayloadError::Identity)?;
    let mut old = old.to_vec();
    let size = old.len() as u32;
    old[..4].copy_from_slice(&size.to_le_bytes());
    Ok((old, binding_generation))
}
