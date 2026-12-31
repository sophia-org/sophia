//! The `theme` and `settings` services of revision 6: the bytes of a file that
//! the operator named. Session does not interpret them.
use super::{
    SERVICE_FILE_HEADER_BYTES, ServiceFileHeader, ServiceFileKind, ServiceId, ServiceState,
    decode_service_file_record, get, get_state, invalid, put, put_state, require,
};
use crate::BinaryCodecError;

pub const SERVICE_FILE_MAX_CONTENT_BYTES: usize = 65_536;
pub const SERVICE_FILE_CONTENT_PREFIX_BYTES: usize = 32;
/// The largest `theme` or `settings` record. Every other record is smaller.
pub const SERVICE_FILE_MAX_CONTENT_RECORD_BYTES: usize =
    SERVICE_FILE_HEADER_BYTES + SERVICE_FILE_CONTENT_PREFIX_BYTES + SERVICE_FILE_MAX_CONTENT_BYTES;

/// One whole version of a file. An empty file is valid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceContent<'a> {
    /// Starts at 1 in each session and grows when the bytes change.
    pub version: u64,
    pub bytes: &'a [u8],
}

/// A `theme` or `settings` record. It is separate from `ServiceFileObject`
/// because it borrows its bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceFileContent<'a> {
    pub service: ServiceId,
    pub generation: u64,
    /// Never unsupported.
    pub state: ServiceState<ServiceContent<'a>>,
}

fn validate(content: &ServiceContent<'_>) -> Result<(), BinaryCodecError> {
    require(content.version != 0 && content.bytes.len() <= SERVICE_FILE_MAX_CONTENT_BYTES)
}

pub fn encode_service_file_content(
    connection_epoch: u64,
    content: ServiceFileContent<'_>,
) -> Result<Vec<u8>, BinaryCodecError> {
    let kind = match content.service {
        ServiceId::Theme => ServiceFileKind::Theme,
        ServiceId::Settings => ServiceFileKind::Settings,
        _ => return Err(invalid()),
    };
    require(content.generation != 0 && content.state != ServiceState::Unsupported)?;
    let mut record = ServiceFileHeader {
        kind,
        connection_epoch,
        submission_id: 0,
        sequence: 0,
    }
    .record()?;
    let body = &mut record[SERVICE_FILE_HEADER_BYTES..];
    put(body, 0, 8, content.generation);
    if let Some(content) = put_state(body, content.state) {
        validate(&content)?;
        put(body, 16, 4, content.bytes.len() as u64);
        put(body, 24, 8, content.version);
        record.extend_from_slice(content.bytes);
        let total = record.len() as u64;
        put(&mut record, 0, 4, total);
    }
    Ok(record)
}

pub fn decode_service_file_content(
    record: &[u8],
) -> Result<(ServiceFileHeader, ServiceFileContent<'_>), BinaryCodecError> {
    let (header, body) = decode_service_file_record(record)?;
    let service = match header.kind {
        ServiceFileKind::Theme => ServiceId::Theme,
        ServiceFileKind::Settings => ServiceId::Settings,
        _ => return Err(invalid()),
    };
    let generation = get(body, 0, 8);
    require(generation != 0 && get(body, 10, 6) == 0 && get(body, 20, 4) == 0)?;
    let content = ServiceContent {
        version: get(body, 24, 8),
        bytes: &body[SERVICE_FILE_CONTENT_PREFIX_BYTES..],
    };
    // A waiting record has no bytes, so only its version is left to check.
    let state = get_state(body, content, validate)?;
    require(match state {
        ServiceState::Available(_) => true,
        ServiceState::Waiting => content.version == 0,
        ServiceState::Unsupported => false,
    })?;
    Ok((
        header,
        ServiceFileContent {
            service,
            generation,
            state,
        },
    ))
}
