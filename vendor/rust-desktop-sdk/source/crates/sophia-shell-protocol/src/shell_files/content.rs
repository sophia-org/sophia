use super::codec::u64_at;
use super::payload::*;
use super::*;
use crate::shell::encoding::content::{
    ShellContentValueKind, decode_shell_content_value, encode_shell_content_value,
    shell_content_value_bytes,
};
use crate::*;

pub fn encode_shell_file_limits(
    header: ShellFileHeader,
    limits: ContentLimits,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::Limits)?;
    let record = ShellContentRecord::Limits(limits);
    let body = encode_shell_content_value(&record)?;
    Ok(encode_shell_file_record(header, &body)?)
}

pub fn decode_shell_file_limits(bytes: &[u8]) -> Result<ContentLimits, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::Limits, 0)?;
    let decoded = decode_shell_content_value(ShellContentValueKind::Limits, r.body)?;
    match decoded {
        ShellContentRecord::Limits(limits) => Ok(limits),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShellFileTransactionRecord {
    pub transaction: TransactionId,
    pub record: ShellContentRecord,
}

/// Validated encoded size for allocation, resource lifecycle and outputs records.
/// ResourceBegin carries an upload slot and uses [`shell_file_resource_begin_bytes`].
/// This query borrows the payload and neither allocates nor changes session state.
pub fn shell_file_content_bytes(
    header: ShellFileHeader,
    value: &ShellFileTransactionRecord,
) -> Result<usize, ShellFilePayloadError> {
    let kind = match &value.record {
        ShellContentRecord::AllocationRequest(_) => ShellFileKind::AllocationRequest,
        ShellContentRecord::AllocationResult(_) => ShellFileKind::AllocationResult,
        ShellContentRecord::ResourceEnd(_) => ShellFileKind::ResourceEnd,
        ShellContentRecord::ResourceCancel(_) => ShellFileKind::ResourceCancel,
        ShellContentRecord::ResourceRetire(_) => ShellFileKind::ResourceRetire,
        ShellContentRecord::ResourceStatus(_) => ShellFileKind::ResourceStatus,
        ShellContentRecord::ResourceReleased(_) => ShellFileKind::ResourceReleased,
        ShellContentRecord::OutputFacts(_) => ShellFileKind::Outputs,
        _ => return Err(ShellFileCodecError::Kind.into()),
    };
    header_kind(header, kind)?;
    if !value.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let cap = if kind == ShellFileKind::Outputs {
        SHELL_FILE_OUTPUTS_MAX_BYTES
    } else {
        u32::MAX as usize
    };
    sized_record(8, shell_content_value_bytes(&value.record)?, cap)
}

pub fn encode_shell_file_allocation_request(
    header: ShellFileHeader,
    tx_record: ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::AllocationRequest)?;
    if !tx_record.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    match tx_record.record {
        ShellContentRecord::AllocationRequest(_) => {}
        _ => return Err(ShellFileCodecError::Kind.into()),
    }
    let payload = encode_shell_content_value(&tx_record.record)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(tx_record.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    Ok(encode_shell_file_record(header, &body)?)
}

pub fn decode_shell_file_allocation_request(
    bytes: &[u8],
) -> Result<ShellFileTransactionRecord, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::AllocationRequest, 8)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let decoded =
        decode_shell_content_value(ShellContentValueKind::AllocationRequest, &r.body[8..])?;
    match decoded {
        ShellContentRecord::AllocationRequest(_) => Ok(ShellFileTransactionRecord {
            transaction: tx,
            record: decoded,
        }),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}

pub fn encode_shell_file_allocation_result(
    header: ShellFileHeader,
    tx_record: ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::AllocationResult)?;
    let body = encode_shell_file_allocation_result_body(&tx_record)?;
    Ok(encode_shell_file_record(header, &body)?)
}

/// The journal supplies the event header; the body carries the correlation.
pub fn encode_shell_file_allocation_result_body(
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !tx_record.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    match tx_record.record {
        ShellContentRecord::AllocationResult(_) => {}
        _ => return Err(ShellFileCodecError::Kind.into()),
    }
    let payload = encode_shell_content_value(&tx_record.record)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(tx_record.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    Ok(body)
}

pub fn decode_shell_file_allocation_result(
    bytes: &[u8],
) -> Result<ShellFileTransactionRecord, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::AllocationResult, 8)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let decoded =
        decode_shell_content_value(ShellContentValueKind::AllocationResult, &r.body[8..])?;
    match decoded {
        ShellContentRecord::AllocationResult(_) => Ok(ShellFileTransactionRecord {
            transaction: tx,
            record: decoded,
        }),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}

/// The `outputs` object body: the facts' transaction ID followed by the
/// existing OutputFacts payload. Bounded by the 1 KiB outputs cap.
pub fn encode_shell_file_outputs(
    header: ShellFileHeader,
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::Outputs)?;
    let body = encode_shell_file_outputs_body(tx_record)?;
    let bytes = encode_shell_file_record(header, &body)?;
    if bytes.len() > SHELL_FILE_OUTPUTS_MAX_BYTES {
        return Err(ShellFileCodecError::Length.into());
    }
    Ok(bytes)
}

pub fn encode_shell_file_outputs_body(
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !tx_record.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let ShellContentRecord::OutputFacts(_) = &tx_record.record else {
        return Err(ShellFileCodecError::Kind.into());
    };
    let payload = encode_shell_content_value(&tx_record.record)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(tx_record.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    if SHELL_FILE_HEADER_BYTES + body.len() > SHELL_FILE_OUTPUTS_MAX_BYTES {
        return Err(ShellFileCodecError::Length.into());
    }
    Ok(body)
}

pub fn decode_shell_file_outputs(
    bytes: &[u8],
) -> Result<ShellFileTransactionRecord, ShellFilePayloadError> {
    if bytes.len() > SHELL_FILE_OUTPUTS_MAX_BYTES {
        return Err(ShellFileCodecError::Length.into());
    }
    let r = record(bytes, ShellFileKind::Outputs, 8)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let decoded = decode_shell_content_value(ShellContentValueKind::OutputFacts, &r.body[8..])?;
    Ok(ShellFileTransactionRecord {
        transaction: tx,
        record: decoded,
    })
}

/// Names the object a publication made current: its kind, the domain
/// generation it carries and the qid a pin of it reports through getattr.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellFileObjectPublished {
    pub object: ShellFileKind,
    pub generation: u64,
    pub qid: u64,
}

/// The kinds an announcement may name. Image objects are never announced.
fn published_kind(value: u16, revision: u16) -> Result<ShellFileKind, ShellFileCodecError> {
    let kind = super::codec::kind_at_revision(value, revision)?;
    if shell_file_class(kind) != ShellFileClass::Object
        || matches!(
            kind,
            ShellFileKind::ImageLimits | ShellFileKind::ImageFormats
        )
    {
        return Err(ShellFileCodecError::Kind);
    }
    Ok(kind)
}

/// Revisions 1 to 8. Labels need [`encode_shell_file_object_published_body_at_revision`].
pub fn encode_shell_file_object_published_body(
    value: ShellFileObjectPublished,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    encode_shell_file_object_published_body_at_revision(value, 8)
}

pub fn encode_shell_file_object_published_body_at_revision(
    value: ShellFileObjectPublished,
    revision: u16,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    published_kind(value.object as u16, revision)?;
    if value.qid == 0 {
        return Err(ShellFilePayloadError::Identity);
    }
    let mut body = Vec::with_capacity(24);
    body.extend((value.object as u16).to_le_bytes());
    body.extend([0; 6]);
    body.extend(value.generation.to_le_bytes());
    body.extend(value.qid.to_le_bytes());
    Ok(body)
}

/// Revisions 1 to 8. Labels need [`decode_shell_file_object_published_at_revision`].
pub fn decode_shell_file_object_published(
    bytes: &[u8],
) -> Result<ShellFileObjectPublished, ShellFilePayloadError> {
    decode_shell_file_object_published_at_revision(bytes, 8)
}

pub fn decode_shell_file_object_published_at_revision(
    bytes: &[u8],
    revision: u16,
) -> Result<ShellFileObjectPublished, ShellFilePayloadError> {
    let r = fixed_record(bytes, ShellFileKind::ObjectPublished, 24)?;
    reserved(&r.body[2..8])?;
    let value = ShellFileObjectPublished {
        object: published_kind(super::codec::u16_at(r.body, 0)?, revision)?,
        generation: u64_at(r.body, 8)?,
        qid: u64_at(r.body, 16)?,
    };
    if value.qid == 0 {
        return Err(ShellFilePayloadError::Identity);
    }
    Ok(value)
}

pub fn encode_shell_file_resource_end(
    header: ShellFileHeader,
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::ResourceEnd)?;
    let body = encode_shell_file_resource_end_body(tx_record)?;
    Ok(encode_shell_file_record(header, &body)?)
}

pub fn encode_shell_file_resource_end_body(
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !tx_record.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    match tx_record.record {
        ShellContentRecord::ResourceEnd(_) => {}
        _ => return Err(ShellFileCodecError::Kind.into()),
    }
    let payload = encode_shell_content_value(&tx_record.record)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(tx_record.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    Ok(body)
}

pub fn decode_shell_file_resource_end(
    bytes: &[u8],
) -> Result<ShellFileTransactionRecord, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::ResourceEnd, 8)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let decoded = decode_shell_content_value(ShellContentValueKind::ResourceEnd, &r.body[8..])?;
    match decoded {
        ShellContentRecord::ResourceEnd(_) => Ok(ShellFileTransactionRecord {
            transaction: tx,
            record: decoded,
        }),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}

pub fn encode_shell_file_resource_cancel(
    header: ShellFileHeader,
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::ResourceCancel)?;
    let body = encode_shell_file_resource_cancel_body(tx_record)?;
    Ok(encode_shell_file_record(header, &body)?)
}

pub fn encode_shell_file_resource_cancel_body(
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !tx_record.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    match tx_record.record {
        ShellContentRecord::ResourceCancel(_) => {}
        _ => return Err(ShellFileCodecError::Kind.into()),
    }
    let payload = encode_shell_content_value(&tx_record.record)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(tx_record.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    Ok(body)
}

pub fn decode_shell_file_resource_cancel(
    bytes: &[u8],
) -> Result<ShellFileTransactionRecord, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::ResourceCancel, 8)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let decoded = decode_shell_content_value(ShellContentValueKind::ResourceCancel, &r.body[8..])?;
    match decoded {
        ShellContentRecord::ResourceCancel(_) => Ok(ShellFileTransactionRecord {
            transaction: tx,
            record: decoded,
        }),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}

pub fn encode_shell_file_resource_retire(
    header: ShellFileHeader,
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::ResourceRetire)?;
    let body = encode_shell_file_resource_retire_body(tx_record)?;
    Ok(encode_shell_file_record(header, &body)?)
}

pub fn encode_shell_file_resource_retire_body(
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !tx_record.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    match tx_record.record {
        ShellContentRecord::ResourceRetire(_) => {}
        _ => return Err(ShellFileCodecError::Kind.into()),
    }
    let payload = encode_shell_content_value(&tx_record.record)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(tx_record.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    Ok(body)
}

pub fn decode_shell_file_resource_retire(
    bytes: &[u8],
) -> Result<ShellFileTransactionRecord, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::ResourceRetire, 8)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let decoded = decode_shell_content_value(ShellContentValueKind::ResourceRetire, &r.body[8..])?;
    match decoded {
        ShellContentRecord::ResourceRetire(_) => Ok(ShellFileTransactionRecord {
            transaction: tx,
            record: decoded,
        }),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}

pub fn encode_shell_file_resource_status(
    header: ShellFileHeader,
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::ResourceStatus)?;
    let body = encode_shell_file_resource_status_body(tx_record)?;
    Ok(encode_shell_file_record(header, &body)?)
}

pub fn encode_shell_file_resource_status_body(
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !tx_record.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    match tx_record.record {
        ShellContentRecord::ResourceStatus(_) => {}
        _ => return Err(ShellFileCodecError::Kind.into()),
    }
    let payload = encode_shell_content_value(&tx_record.record)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(tx_record.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    Ok(body)
}

pub fn decode_shell_file_resource_status(
    bytes: &[u8],
) -> Result<ShellFileTransactionRecord, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::ResourceStatus, 8)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let decoded = decode_shell_content_value(ShellContentValueKind::ResourceStatus, &r.body[8..])?;
    match decoded {
        ShellContentRecord::ResourceStatus(_) => Ok(ShellFileTransactionRecord {
            transaction: tx,
            record: decoded,
        }),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}

pub fn encode_shell_file_resource_released(
    header: ShellFileHeader,
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::ResourceReleased)?;
    let body = encode_shell_file_resource_released_body(tx_record)?;
    Ok(encode_shell_file_record(header, &body)?)
}

pub fn encode_shell_file_resource_released_body(
    tx_record: &ShellFileTransactionRecord,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !tx_record.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    match tx_record.record {
        ShellContentRecord::ResourceReleased(_) => {}
        _ => return Err(ShellFileCodecError::Kind.into()),
    }
    let payload = encode_shell_content_value(&tx_record.record)?;
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend(tx_record.transaction.raw().to_le_bytes());
    body.extend_from_slice(&payload);
    Ok(body)
}

pub fn decode_shell_file_resource_released(
    bytes: &[u8],
) -> Result<ShellFileTransactionRecord, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::ResourceReleased, 8)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let decoded =
        decode_shell_content_value(ShellContentValueKind::ResourceReleased, &r.body[8..])?;
    match decoded {
        ShellContentRecord::ResourceReleased(_) => Ok(ShellFileTransactionRecord {
            transaction: tx,
            record: decoded,
        }),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}

/// A `ResourceBegin` candidate: the transaction, the upload slot the chunks
/// that follow will be written to, and the unchanged content payload. Chunks
/// travel as writes to that slot, never as records of their own.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShellFileResourceBegin {
    pub transaction: TransactionId,
    pub slot: u16,
    pub record: ShellContentRecord,
}

/// Validated encoded size, including the transaction and upload-slot prefix.
pub fn shell_file_resource_begin_bytes(
    header: ShellFileHeader,
    value: &ShellFileResourceBegin,
) -> Result<usize, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::ResourceBegin)?;
    if !value.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    if value.slot >= SHELL_FILE_MAX_UPLOAD_SLOTS {
        return Err(ShellFilePayloadError::Value);
    }
    if !matches!(value.record, ShellContentRecord::ResourceBegin(_)) {
        return Err(ShellFileCodecError::Kind.into());
    }
    sized_record(
        16,
        shell_content_value_bytes(&value.record)?,
        u32::MAX as usize,
    )
}

pub fn encode_shell_file_resource_begin(
    header: ShellFileHeader,
    value: &ShellFileResourceBegin,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::ResourceBegin)?;
    let body = encode_shell_file_resource_begin_body(value)?;
    Ok(encode_shell_file_record(header, &body)?)
}

pub fn encode_shell_file_resource_begin_body(
    value: &ShellFileResourceBegin,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    if !value.transaction.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    if value.slot >= SHELL_FILE_MAX_UPLOAD_SLOTS {
        return Err(ShellFilePayloadError::Value);
    }
    match value.record {
        ShellContentRecord::ResourceBegin(_) => {}
        _ => return Err(ShellFileCodecError::Kind.into()),
    }
    let payload = encode_shell_content_value(&value.record)?;
    let mut body = Vec::with_capacity(16 + payload.len());
    body.extend(value.transaction.raw().to_le_bytes());
    body.extend(value.slot.to_le_bytes());
    body.extend([0u8; 6]);
    body.extend_from_slice(&payload);
    Ok(body)
}

pub fn decode_shell_file_resource_begin(
    bytes: &[u8],
) -> Result<ShellFileResourceBegin, ShellFilePayloadError> {
    let r = record(bytes, ShellFileKind::ResourceBegin, 16)?;
    let tx = TransactionId::from_raw(u64_at(r.body, 0)?);
    if !tx.is_valid() {
        return Err(ShellFilePayloadError::Identity);
    }
    let slot = super::codec::u16_at(r.body, 8)?;
    if slot >= SHELL_FILE_MAX_UPLOAD_SLOTS {
        return Err(ShellFilePayloadError::Value);
    }
    reserved(&r.body[10..16])?;
    let decoded = decode_shell_content_value(ShellContentValueKind::ResourceBegin, &r.body[16..])?;
    match decoded {
        ShellContentRecord::ResourceBegin(_) => Ok(ShellFileResourceBegin {
            transaction: tx,
            slot,
            record: decoded,
        }),
        _ => Err(ShellFileCodecError::Kind.into()),
    }
}
