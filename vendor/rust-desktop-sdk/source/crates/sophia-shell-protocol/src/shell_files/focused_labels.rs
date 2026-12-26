//! The whole `FocusedLabels` object, which only revision 10 carries.
use super::codec::u64_at;
use super::payload::*;
use super::*;
use crate::shell::encoding::focused_labels::{
    decode_shell_focused_labels, encode_shell_focused_labels,
};
use crate::*;

const REVISION: u16 = 10;

/// The labels under their domain transaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShellFileFocusedLabels {
    pub transaction: TransactionId,
    pub labels: ShellFocusedLabels,
}

pub fn encode_shell_file_focused_labels(
    header: ShellFileHeader,
    value: &ShellFileFocusedLabels,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::FocusedLabels)?;
    same_epoch(header, value.labels.connection_epoch)?;
    let body = encode_shell_file_focused_labels_body(value)?;
    Ok(encode_shell_file_record_at_revision(
        header, &body, REVISION,
    )?)
}

pub fn encode_shell_file_focused_labels_body(
    value: &ShellFileFocusedLabels,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !value.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let payload = encode_shell_focused_labels(&value.labels)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(value.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    Ok(body)
}

pub fn decode_shell_file_focused_labels(
    bytes: &[u8],
) -> Result<ShellFileFocusedLabels, ShellFilePayloadError> {
    if bytes.len() > SHELL_FILE_FOCUSED_LABELS_MAX_BYTES {
        return Err(ShellFileCodecError::Length.into());
    }
    let r = decode_shell_file_record_at_revision(bytes, ShellFileClass::Object, REVISION)?;
    header_kind(r.header, ShellFileKind::FocusedLabels)?;
    let transaction = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let labels = decode_shell_focused_labels(&r.body[8..])?;
    same_epoch(r.header, labels.connection_epoch)?;
    Ok(ShellFileFocusedLabels {
        transaction,
        labels,
    })
}
