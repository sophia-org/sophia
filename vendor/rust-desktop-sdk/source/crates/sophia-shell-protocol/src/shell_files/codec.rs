use super::records::*;

fn field<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], ShellFileCodecError> {
    let end = offset.checked_add(N).ok_or(ShellFileCodecError::Length)?;
    bytes
        .get(offset..end)
        .and_then(|field| field.try_into().ok())
        .ok_or(ShellFileCodecError::Length)
}

pub(super) fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, ShellFileCodecError> {
    Ok(u16::from_le_bytes(field(bytes, offset)?))
}

pub(super) fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, ShellFileCodecError> {
    Ok(u32::from_le_bytes(field(bytes, offset)?))
}

pub(super) fn u64_at(bytes: &[u8], offset: usize) -> Result<u64, ShellFileCodecError> {
    Ok(u64::from_le_bytes(field(bytes, offset)?))
}

pub fn shell_file_class(kind: ShellFileKind) -> ShellFileClass {
    match kind {
        #[cfg(feature = "experimental-shell-r22")]
        ShellFileKind::OutputBindings => ShellFileClass::Object,
        ShellFileKind::Limits
        | ShellFileKind::Outputs
        | ShellFileKind::Catalog
        | ShellFileKind::Indicators
        | ShellFileKind::Descriptors
        | ShellFileKind::Tabs
        | ShellFileKind::Shortcuts
        | ShellFileKind::FocusedLabels
        | ShellFileKind::ImageLimits
        | ShellFileKind::ImageFormats => ShellFileClass::Object,
        ShellFileKind::Negotiate
        | ShellFileKind::AllocationRequest
        | ShellFileKind::ResourceBegin
        | ShellFileKind::ResourceEnd
        | ShellFileKind::ResourceCancel
        | ShellFileKind::ResourceRetire
        | ShellFileKind::Candidate
        | ShellFileKind::FrameDemand
        | ShellFileKind::FrameDemandCancel
        | ShellFileKind::ActionAck
        | ShellFileKind::NativeAllocationRequest
        | ShellFileKind::NativeCandidate
        | ShellFileKind::NativeInputAck
        | ShellFileKind::NativeActivate
        | ShellFileKind::CatalogCandidate
        | ShellFileKind::CatalogActivate
        | ShellFileKind::IndicatorActivate
        | ShellFileKind::DescriptorCandidate
        | ShellFileKind::DescriptorActivationAck
        | ShellFileKind::TabsCandidate
        | ShellFileKind::ReferenceCandidate
        | ShellFileKind::LauncherCandidate
        | ShellFileKind::LauncherActivationAck
        | ShellFileKind::ImageBegin
        | ShellFileKind::FrameStreamOpen
        | ShellFileKind::FrameStreamClose
        | ShellFileKind::FrameCommit
        | ShellFileKind::IndicatorStep => ShellFileClass::Candidate,
        ShellFileKind::Negotiated
        | ShellFileKind::Refused
        | ShellFileKind::Submitted
        | ShellFileKind::ObjectPublished
        | ShellFileKind::AllocationResult
        | ShellFileKind::ResourceStatus
        | ShellFileKind::ResourceReleased
        | ShellFileKind::CandidateOutcome
        | ShellFileKind::FramePermit
        | ShellFileKind::Action
        | ShellFileKind::NativeOpening
        | ShellFileKind::NativeFocus
        | ShellFileKind::NativeFocusRevoked
        | ShellFileKind::NativeInput
        | ShellFileKind::NativeActivationOutcome
        | ShellFileKind::NativeClosed
        | ShellFileKind::CatalogActivationOutcome
        | ShellFileKind::IndicatorActivationOutcome
        | ShellFileKind::DescriptorOutcome
        | ShellFileKind::DescriptorActivation
        | ShellFileKind::ReferenceRequest
        | ShellFileKind::ReferenceOutcome
        | ShellFileKind::LauncherRequest
        | ShellFileKind::LauncherOutcome
        | ShellFileKind::LauncherActivation
        | ShellFileKind::LaunchOutcome
        | ShellFileKind::ImageAdmitted
        | ShellFileKind::SourceReleased
        | ShellFileKind::ChannelReady
        | ShellFileKind::ChannelClosed
        | ShellFileKind::FrameStreamOpened
        | ShellFileKind::FrameStreamClosed
        | ShellFileKind::FrameRefused
        | ShellFileKind::FrameOutcome
        | ShellFileKind::WheelSteps => ShellFileClass::Event,
    }
}

pub(super) fn kind(value: u16) -> Result<ShellFileKind, ShellFileCodecError> {
    Ok(match value {
        1 => ShellFileKind::Limits,
        2 => ShellFileKind::Outputs,
        3 => ShellFileKind::Catalog,
        4 => ShellFileKind::Indicators,
        5 => ShellFileKind::Descriptors,
        6 => ShellFileKind::Tabs,
        7 => ShellFileKind::Shortcuts,
        16 => ShellFileKind::Negotiated,
        17 => ShellFileKind::Refused,
        18 => ShellFileKind::Submitted,
        19 => ShellFileKind::ObjectPublished,
        32 => ShellFileKind::AllocationResult,
        33 => ShellFileKind::ResourceStatus,
        34 => ShellFileKind::ResourceReleased,
        35 => ShellFileKind::CandidateOutcome,
        36 => ShellFileKind::FramePermit,
        37 => ShellFileKind::Action,
        38 => ShellFileKind::NativeOpening,
        39 => ShellFileKind::NativeFocus,
        40 => ShellFileKind::NativeFocusRevoked,
        41 => ShellFileKind::NativeInput,
        42 => ShellFileKind::NativeActivationOutcome,
        43 => ShellFileKind::NativeClosed,
        44 => ShellFileKind::CatalogActivationOutcome,
        45 => ShellFileKind::IndicatorActivationOutcome,
        46 => ShellFileKind::DescriptorOutcome,
        47 => ShellFileKind::DescriptorActivation,
        48 => ShellFileKind::ReferenceRequest,
        49 => ShellFileKind::ReferenceOutcome,
        50 => ShellFileKind::LauncherRequest,
        51 => ShellFileKind::LauncherOutcome,
        52 => ShellFileKind::LauncherActivation,
        53 => ShellFileKind::LaunchOutcome,
        256 => ShellFileKind::Negotiate,
        257 => ShellFileKind::AllocationRequest,
        258 => ShellFileKind::ResourceBegin,
        259 => ShellFileKind::ResourceEnd,
        260 => ShellFileKind::ResourceCancel,
        261 => ShellFileKind::ResourceRetire,
        262 => ShellFileKind::Candidate,
        263 => ShellFileKind::FrameDemand,
        264 => ShellFileKind::FrameDemandCancel,
        265 => ShellFileKind::ActionAck,
        266 => ShellFileKind::NativeAllocationRequest,
        267 => ShellFileKind::NativeCandidate,
        268 => ShellFileKind::NativeInputAck,
        269 => ShellFileKind::NativeActivate,
        270 => ShellFileKind::CatalogCandidate,
        271 => ShellFileKind::CatalogActivate,
        272 => ShellFileKind::IndicatorActivate,
        273 => ShellFileKind::DescriptorCandidate,
        274 => ShellFileKind::DescriptorActivationAck,
        275 => ShellFileKind::TabsCandidate,
        276 => ShellFileKind::ReferenceCandidate,
        277 => ShellFileKind::LauncherCandidate,
        278 => ShellFileKind::LauncherActivationAck,
        _ => return Err(ShellFileCodecError::Kind),
    })
}

pub(super) fn validate_header(header: ShellFileHeader) -> Result<(), ShellFileCodecError> {
    let valid = header.connection_epoch != 0
        && match shell_file_class(header.kind) {
            ShellFileClass::Object => header.submission_id == 0 && header.sequence == 0,
            // A lean FrameCommit's word is a cumulative ACK; every other
            // candidate keeps a zero word.
            ShellFileClass::Candidate => {
                header.submission_id != 0
                    && (header.sequence == 0 || header.kind == ShellFileKind::FrameCommit)
            }
            ShellFileClass::Event => header.submission_id == 0 && header.sequence != 0,
        };
    valid.then_some(()).ok_or(ShellFileCodecError::Identity)
}

pub fn decode_shell_file_record(
    bytes: &[u8],
    expected: ShellFileClass,
) -> Result<ShellFileRecord<'_>, ShellFileCodecError> {
    decode_shell_file_record_at_revision(bytes, expected, 8)
}

/// Decode with the caller's negotiated revision. The ordinary entry point
/// retains its r1-r8 vocabulary; bytes never select a newer revision.
pub fn decode_shell_file_record_at_revision(
    bytes: &[u8],
    expected: ShellFileClass,
    revision: u16,
) -> Result<ShellFileRecord<'_>, ShellFileCodecError> {
    check_revision(revision)?;
    let size = bytes.len();
    if size < SHELL_FILE_HEADER_BYTES {
        return Err(ShellFileCodecError::Length);
    }
    let declared_size = usize::try_from(u32_at(bytes, 0)?).unwrap_or(0);
    if declared_size != size {
        return Err(ShellFileCodecError::Length);
    }
    if u16_at(bytes, 4)? != SHELL_FILE_API_VERSION {
        return Err(ShellFileCodecError::Version);
    }
    let header = ShellFileHeader {
        kind: kind_at_revision(u16_at(bytes, 6)?, revision)?,
        connection_epoch: u64_at(bytes, 8)?,
        submission_id: u64_at(bytes, 16)?,
        sequence: u64_at(bytes, 24)?,
    };
    validate_header(header)?;
    let class = shell_file_class(header.kind);
    if class != expected {
        return Err(ShellFileCodecError::Class);
    }
    let max_size = if header.kind == ShellFileKind::ImageFormats {
        SHELL_FILE_MAX_IMAGE_FORMATS_BYTES
    } else if class == ShellFileClass::Object {
        SHELL_FILE_MAX_OBJECT_BYTES
    } else {
        SHELL_FILE_MAX_TRANSACTION_BYTES
    };
    if size > max_size {
        return Err(ShellFileCodecError::Length);
    }
    Ok(ShellFileRecord {
        header,
        body: &bytes[SHELL_FILE_HEADER_BYTES..],
    })
}

pub fn encode_shell_file_record(
    header: ShellFileHeader,
    body: &[u8],
) -> Result<Vec<u8>, ShellFileCodecError> {
    encode_shell_file_record_at_revision(header, body, 8)
}

/// Encode an envelope without changing the revisions offered by a client.
pub fn encode_shell_file_record_at_revision(
    header: ShellFileHeader,
    body: &[u8],
    revision: u16,
) -> Result<Vec<u8>, ShellFileCodecError> {
    check_revision(revision)?;
    kind_at_revision(header.kind as u16, revision)?;
    validate_header(header)?;
    let size = SHELL_FILE_HEADER_BYTES
        .checked_add(body.len())
        .ok_or(ShellFileCodecError::Length)?;
    let class = shell_file_class(header.kind);
    let max_size = if header.kind == ShellFileKind::ImageFormats {
        SHELL_FILE_MAX_IMAGE_FORMATS_BYTES
    } else if class == ShellFileClass::Object {
        SHELL_FILE_MAX_OBJECT_BYTES
    } else {
        SHELL_FILE_MAX_TRANSACTION_BYTES
    };
    if size > max_size {
        return Err(ShellFileCodecError::Length);
    }
    let mut bytes = Vec::with_capacity(size);
    bytes.extend(
        u32::try_from(size)
            .map_err(|_| ShellFileCodecError::Length)?
            .to_le_bytes(),
    );
    bytes.extend(SHELL_FILE_API_VERSION.to_le_bytes());
    bytes.extend((header.kind as u16).to_le_bytes());
    bytes.extend(header.connection_epoch.to_le_bytes());
    bytes.extend(header.submission_id.to_le_bytes());
    bytes.extend(header.sequence.to_le_bytes());
    bytes.extend(body);
    Ok(bytes)
}

fn check_revision(revision: u16) -> Result<(), ShellFileCodecError> {
    ((1..=10).contains(&revision) || revision == 13)
        .then_some(())
        .ok_or(ShellFileCodecError::Version)
}

pub(super) fn kind_at_revision(
    value: u16,
    revision: u16,
) -> Result<ShellFileKind, ShellFileCodecError> {
    // Keep `kind` itself legacy-only: embedded kinds in Submitted and
    // ObjectPublished must not acquire new vocabulary through this addition.
    // The same image lifecycle records serve r9 ISB and optional r10 DMA-BUF.
    // Negotiated source-kind admission belongs to the role owner, not the codec.
    #[cfg(feature = "experimental-shell-r22")]
    if (revision, value) == (crate::shell_r22::selection::REVISION, 9) {
        return Ok(ShellFileKind::OutputBindings);
    }
    if revision == 10 {
        match value {
            8 => return Ok(ShellFileKind::FocusedLabels),
            59 => return Ok(ShellFileKind::WheelSteps),
            282 => return Ok(ShellFileKind::IndicatorStep),
            _ => {}
        }
    }
    if revision == 13 {
        match value {
            55 => return Ok(ShellFileKind::FrameStreamOpened),
            56 => return Ok(ShellFileKind::FrameStreamClosed),
            57 => return Ok(ShellFileKind::FrameRefused),
            58 => return Ok(ShellFileKind::FrameOutcome),
            279 => return Ok(ShellFileKind::FrameStreamOpen),
            280 => return Ok(ShellFileKind::FrameStreamClose),
            281 => return Ok(ShellFileKind::FrameCommit),
            _ => {}
        }
    }
    if matches!(revision, 9 | 10 | 13) {
        match value {
            0x7000 => return Ok(ShellFileKind::ImageBegin),
            0x7001 => return Ok(ShellFileKind::ImageAdmitted),
            0x7002 => return Ok(ShellFileKind::SourceReleased),
            0x7003 => return Ok(ShellFileKind::ChannelReady),
            0x7004 => return Ok(ShellFileKind::ChannelClosed),
            0x7005 => return Ok(ShellFileKind::ImageLimits),
            0x7006 => return Ok(ShellFileKind::ImageFormats),
            _ => {}
        }
    }
    kind(value)
}

pub fn decode_shell_file_submit(bytes: &[u8]) -> Result<ShellFileSubmit, ShellFileCodecError> {
    if bytes.len() != SHELL_FILE_SUBMIT_BYTES {
        return Err(ShellFileCodecError::Length);
    }
    if u32_at(bytes, 20)? != 0 {
        return Err(ShellFileCodecError::Reserved);
    }
    let submit = ShellFileSubmit {
        connection_epoch: u64_at(bytes, 0)?,
        submission_id: u64_at(bytes, 8)?,
        candidate_bytes: u32_at(bytes, 16)?,
    };
    if submit.connection_epoch == 0 || submit.submission_id == 0 {
        return Err(ShellFileCodecError::Identity);
    }
    let size = usize::try_from(submit.candidate_bytes).map_err(|_| ShellFileCodecError::Length)?;
    if !(SHELL_FILE_HEADER_BYTES..=SHELL_FILE_MAX_TRANSACTION_BYTES).contains(&size) {
        return Err(ShellFileCodecError::Length);
    }
    Ok(submit)
}

pub fn encode_shell_file_submit(submit: ShellFileSubmit) -> Result<Vec<u8>, ShellFileCodecError> {
    if submit.connection_epoch == 0 || submit.submission_id == 0 {
        return Err(ShellFileCodecError::Identity);
    }
    let size = usize::try_from(submit.candidate_bytes).map_err(|_| ShellFileCodecError::Length)?;
    if !(SHELL_FILE_HEADER_BYTES..=SHELL_FILE_MAX_TRANSACTION_BYTES).contains(&size) {
        return Err(ShellFileCodecError::Length);
    }
    let mut bytes = Vec::with_capacity(SHELL_FILE_SUBMIT_BYTES);
    bytes.extend(submit.connection_epoch.to_le_bytes());
    bytes.extend(submit.submission_id.to_le_bytes());
    bytes.extend(submit.candidate_bytes.to_le_bytes());
    bytes.extend([0; 4]);
    Ok(bytes)
}

pub fn decode_shell_file_ack(bytes: &[u8]) -> Result<ShellFileAck, ShellFileCodecError> {
    if bytes.len() != SHELL_FILE_ACK_BYTES {
        return Err(ShellFileCodecError::Length);
    }
    let ack = ShellFileAck {
        connection_epoch: u64_at(bytes, 0)?,
        sequence: u64_at(bytes, 8)?,
    };
    if ack.connection_epoch == 0 || ack.sequence == 0 {
        return Err(ShellFileCodecError::Identity);
    }
    Ok(ack)
}

pub fn encode_shell_file_ack(ack: ShellFileAck) -> Result<Vec<u8>, ShellFileCodecError> {
    if ack.connection_epoch == 0 || ack.sequence == 0 {
        return Err(ShellFileCodecError::Identity);
    }
    let mut bytes = Vec::with_capacity(SHELL_FILE_ACK_BYTES);
    bytes.extend(ack.connection_epoch.to_le_bytes());
    bytes.extend(ack.sequence.to_le_bytes());
    Ok(bytes)
}
