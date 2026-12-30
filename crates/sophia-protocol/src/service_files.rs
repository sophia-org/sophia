//! Service role file records, defined by
//! `protocol/sophia-service-files-v1.kdl`. Parsing checks byte shape and the
//! declared value rules. The export owns admission, epochs, demand and custody.
use crate::BinaryCodecError;

pub const SERVICE_FILE_REVISION: u16 = 1;
pub const SERVICE_FILE_HEADER_BYTES: usize = 32;
pub const SERVICE_FILE_MAX_RECORD_BYTES: usize = 1024;
pub const SERVICE_FILE_JOURNAL_RECORDS: u32 = 64;
pub const SERVICE_FILE_JOURNAL_BYTES: u32 = 4096;
pub const SERVICE_FILE_INTERVAL_MS: u32 = 1000;
pub const SERVICE_FILE_SILENCE_MS: u32 = 3000;

const API_VERSION: u64 = 1;
const UNSUPPORTED_REVISION: u64 = 1;
const CPU_BUSY: u64 = 1;
const LOGICAL_CPUS: u64 = 1 << 1;
const MEMORY: u64 = 1 << 2;
const SWAP: u64 = 1 << 3;

fn invalid() -> BinaryCodecError {
    BinaryCodecError::InvalidRecord("service file record")
}

fn require(valid: bool) -> Result<(), BinaryCodecError> {
    if valid { Ok(()) } else { Err(invalid()) }
}

fn put(bytes: &mut [u8], at: usize, width: usize, value: u64) {
    bytes[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
}

fn get(bytes: &[u8], at: usize, width: usize) -> u64 {
    let mut raw = [0; 8];
    raw[..width].copy_from_slice(&bytes[at..at + width]);
    u64::from_le_bytes(raw)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum ServiceFileKind {
    Limits = 1,
    System = 2,
    Negotiated = 16,
    Refused = 17,
    Submitted = 18,
    ObjectPublished = 19,
    Demand = 32,
    Negotiate = 256,
    SystemSnapshot = 257,
}

impl ServiceFileKind {
    fn decode(value: u64) -> Result<Self, BinaryCodecError> {
        Ok(match value {
            1 => Self::Limits,
            2 => Self::System,
            16 => Self::Negotiated,
            17 => Self::Refused,
            18 => Self::Submitted,
            19 => Self::ObjectPublished,
            32 => Self::Demand,
            256 => Self::Negotiate,
            257 => Self::SystemSnapshot,
            _ => return Err(BinaryCodecError::UnknownMessageKind(value as u16)),
        })
    }

    pub const fn body_bytes(self) -> usize {
        match self {
            Self::Negotiated | Self::Refused | Self::Negotiate => 8,
            Self::Submitted | Self::Demand => 16,
            Self::ObjectPublished => 24,
            Self::Limits => 32,
            Self::System | Self::SystemSnapshot => 56,
        }
    }

    pub const fn is_candidate(self) -> bool {
        self as u16 >= 256
    }

    pub const fn is_object(self) -> bool {
        (self as u16) < 16
    }
}

/// The identities in a record's header. An object has neither a submission nor
/// a sequence, a candidate has only a submission and an event only a sequence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceFileHeader {
    pub kind: ServiceFileKind,
    pub connection_epoch: u64,
    pub submission_id: u64,
    pub sequence: u64,
}

impl ServiceFileHeader {
    fn validate(self) -> Result<(), BinaryCodecError> {
        let event = !self.kind.is_object() && !self.kind.is_candidate();
        require(
            self.connection_epoch != 0
                && (self.submission_id != 0) == self.kind.is_candidate()
                && (self.sequence != 0) == event,
        )
    }

    fn record(self) -> Result<Vec<u8>, BinaryCodecError> {
        self.validate()?;
        let total = SERVICE_FILE_HEADER_BYTES + self.kind.body_bytes();
        let mut bytes = vec![0; total];
        put(&mut bytes, 0, 4, total as u64);
        put(&mut bytes, 4, 2, API_VERSION);
        put(&mut bytes, 6, 2, self.kind as u64);
        put(&mut bytes, 8, 8, self.connection_epoch);
        put(&mut bytes, 16, 8, self.submission_id);
        put(&mut bytes, 24, 8, self.sequence);
        Ok(bytes)
    }
}

/// Checks a whole record's envelope and returns its header and body.
pub fn decode_service_file_record(
    bytes: &[u8],
) -> Result<(ServiceFileHeader, &[u8]), BinaryCodecError> {
    if bytes.len() < SERVICE_FILE_HEADER_BYTES {
        return Err(BinaryCodecError::Truncated);
    }
    require(get(bytes, 0, 4) == bytes.len() as u64)?;
    let version = get(bytes, 4, 2);
    if version != API_VERSION {
        return Err(BinaryCodecError::UnsupportedVersion(version as u16));
    }
    let header = ServiceFileHeader {
        kind: ServiceFileKind::decode(get(bytes, 6, 2))?,
        connection_epoch: get(bytes, 8, 8),
        submission_id: get(bytes, 16, 8),
        sequence: get(bytes, 24, 8),
    };
    header.validate()?;
    let body = &bytes[SERVICE_FILE_HEADER_BYTES..];
    require(body.len() == header.kind.body_bytes())?;
    Ok((header, body))
}

/// The limits an implementation may choose. The others are fixed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceFileLimits {
    pub assembly_timeout_ms: u32,
    pub ack_progress_timeout_ms: u32,
}

impl Default for ServiceFileLimits {
    fn default() -> Self {
        Self {
            assembly_timeout_ms: 12_000,
            ack_progress_timeout_ms: 2000,
        }
    }
}

impl ServiceFileLimits {
    fn validate(self) -> Result<(), BinaryCodecError> {
        require(
            (1..=12_000).contains(&self.assembly_timeout_ms)
                && (1..=2000).contains(&self.ack_progress_timeout_ms),
        )
    }
}

const FIXED_LIMITS: [(usize, usize, u64); 7] = [
    (0, 2, SERVICE_FILE_REVISION as u64),
    (2, 2, 0),
    (4, 4, SERVICE_FILE_JOURNAL_RECORDS as u64),
    (8, 4, SERVICE_FILE_JOURNAL_BYTES as u64),
    (12, 4, SERVICE_FILE_MAX_RECORD_BYTES as u64),
    (24, 4, SERVICE_FILE_INTERVAL_MS as u64),
    (28, 4, SERVICE_FILE_SILENCE_MS as u64),
];

/// An amount in use out of a total, in bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceUsage {
    pub total_bytes: u64,
    pub used_bytes: u64,
}

/// Facts a provider could measure. `None` is a fact it could not, never zero.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SystemFacts {
    /// Time not idle across online logical processors, in thousandths.
    pub cpu_busy_permille: Option<u16>,
    pub logical_cpus: Option<u16>,
    pub memory: Option<ServiceUsage>,
    /// A total of zero means that the host has no swap.
    pub swap: Option<ServiceUsage>,
}

impl SystemFacts {
    fn validate(self) -> Result<(), BinaryCodecError> {
        let within = |usage: ServiceUsage| usage.used_bytes <= usage.total_bytes;
        require(
            self != Self::default()
                && self.cpu_busy_permille.is_none_or(|busy| busy <= 1000)
                && self.logical_cpus != Some(0)
                && self
                    .memory
                    .is_none_or(|memory| memory.total_bytes != 0 && within(memory))
                && self.swap.is_none_or(within),
        )
    }
}

/// A service's state. Only an available service carries facts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceState<T> {
    Available(T),
    Waiting,
    Unsupported,
}

fn put_system(body: &mut [u8], state: ServiceState<SystemFacts>) -> Result<(), BinaryCodecError> {
    let facts = match state {
        ServiceState::Available(facts) => facts,
        ServiceState::Waiting => {
            put(body, 8, 2, 2);
            return Ok(());
        }
        ServiceState::Unsupported => {
            put(body, 8, 2, 3);
            return Ok(());
        }
    };
    facts.validate()?;
    put(body, 8, 2, 1);
    let mut present = 0;
    if let Some(busy) = facts.cpu_busy_permille {
        present |= CPU_BUSY;
        put(body, 10, 2, u64::from(busy));
    }
    if let Some(count) = facts.logical_cpus {
        present |= LOGICAL_CPUS;
        put(body, 12, 2, u64::from(count));
    }
    for (bit, at, usage) in [(MEMORY, 24, facts.memory), (SWAP, 40, facts.swap)] {
        if let Some(usage) = usage {
            present |= bit;
            put(body, at, 8, usage.total_bytes);
            put(body, at + 8, 8, usage.used_bytes);
        }
    }
    put(body, 16, 4, present);
    Ok(())
}

fn get_system(body: &[u8]) -> Result<ServiceState<SystemFacts>, BinaryCodecError> {
    let present = get(body, 16, 4);
    require(
        present <= (CPU_BUSY | LOGICAL_CPUS | MEMORY | SWAP)
            && get(body, 14, 2) == 0
            && get(body, 20, 4) == 0,
    )?;
    // A fact without its bit must be zero, or two readers could disagree.
    let field = |bit, at, width| {
        let value = get(body, at, width);
        require(present & bit != 0 || value == 0)?;
        Ok::<_, BinaryCodecError>(value)
    };
    let usage = |bit, at| {
        let usage = ServiceUsage {
            total_bytes: field(bit, at, 8)?,
            used_bytes: field(bit, at + 8, 8)?,
        };
        Ok::<_, BinaryCodecError>((present & bit != 0).then_some(usage))
    };
    let busy = field(CPU_BUSY, 10, 2)? as u16;
    let count = field(LOGICAL_CPUS, 12, 2)? as u16;
    let facts = SystemFacts {
        cpu_busy_permille: (present & CPU_BUSY != 0).then_some(busy),
        logical_cpus: (present & LOGICAL_CPUS != 0).then_some(count),
        memory: usage(MEMORY, 24)?,
        swap: usage(SWAP, 40)?,
    };
    match get(body, 8, 2) {
        1 => {
            facts.validate()?;
            Ok(ServiceState::Available(facts))
        }
        state @ (2 | 3) => {
            require(present == 0)?;
            Ok(if state == 2 {
                ServiceState::Waiting
            } else {
                ServiceState::Unsupported
            })
        }
        _ => Err(invalid()),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceFileObject {
    Limits(ServiceFileLimits),
    System {
        generation: u64,
        state: ServiceState<SystemFacts>,
    },
}

pub fn encode_service_file_object(
    connection_epoch: u64,
    object: ServiceFileObject,
) -> Result<Vec<u8>, BinaryCodecError> {
    let kind = match object {
        ServiceFileObject::Limits(_) => ServiceFileKind::Limits,
        ServiceFileObject::System { .. } => ServiceFileKind::System,
    };
    let mut bytes = ServiceFileHeader {
        kind,
        connection_epoch,
        submission_id: 0,
        sequence: 0,
    }
    .record()?;
    let body = &mut bytes[SERVICE_FILE_HEADER_BYTES..];
    match object {
        ServiceFileObject::Limits(limits) => {
            limits.validate()?;
            for (at, width, value) in FIXED_LIMITS {
                put(body, at, width, value);
            }
            put(body, 16, 4, u64::from(limits.assembly_timeout_ms));
            put(body, 20, 4, u64::from(limits.ack_progress_timeout_ms));
        }
        ServiceFileObject::System { generation, state } => {
            require(generation != 0)?;
            put(body, 0, 8, generation);
            put_system(body, state)?;
        }
    }
    Ok(bytes)
}

pub fn decode_service_file_object(
    bytes: &[u8],
) -> Result<(ServiceFileHeader, ServiceFileObject), BinaryCodecError> {
    let (header, body) = decode_service_file_record(bytes)?;
    let object = match header.kind {
        ServiceFileKind::Limits => {
            require(
                FIXED_LIMITS
                    .iter()
                    .all(|&(at, width, value)| get(body, at, width) == value),
            )?;
            let limits = ServiceFileLimits {
                assembly_timeout_ms: get(body, 16, 4) as u32,
                ack_progress_timeout_ms: get(body, 20, 4) as u32,
            };
            limits.validate()?;
            ServiceFileObject::Limits(limits)
        }
        ServiceFileKind::System => {
            let generation = get(body, 0, 8);
            require(generation != 0)?;
            ServiceFileObject::System {
                generation,
                state: get_system(body)?,
            }
        }
        _ => return Err(invalid()),
    };
    Ok((header, object))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceFileCandidate {
    /// An empty or unsupported range is valid here. The export refuses it.
    Negotiate {
        minimum_revision: u16,
        maximum_revision: u16,
    },
    SystemSnapshot {
        demand_generation: u64,
        state: ServiceState<SystemFacts>,
    },
}

pub fn encode_service_file_candidate(
    connection_epoch: u64,
    submission_id: u64,
    candidate: ServiceFileCandidate,
) -> Result<Vec<u8>, BinaryCodecError> {
    let kind = match candidate {
        ServiceFileCandidate::Negotiate { .. } => ServiceFileKind::Negotiate,
        ServiceFileCandidate::SystemSnapshot { .. } => ServiceFileKind::SystemSnapshot,
    };
    let mut bytes = ServiceFileHeader {
        kind,
        connection_epoch,
        submission_id,
        sequence: 0,
    }
    .record()?;
    let body = &mut bytes[SERVICE_FILE_HEADER_BYTES..];
    match candidate {
        ServiceFileCandidate::Negotiate {
            minimum_revision,
            maximum_revision,
        } => {
            put(body, 0, 2, u64::from(minimum_revision));
            put(body, 2, 2, u64::from(maximum_revision));
        }
        ServiceFileCandidate::SystemSnapshot {
            demand_generation,
            state,
        } => {
            require(demand_generation != 0)?;
            put(body, 0, 8, demand_generation);
            put_system(body, state)?;
        }
    }
    Ok(bytes)
}

pub fn decode_service_file_candidate(
    bytes: &[u8],
) -> Result<(ServiceFileHeader, ServiceFileCandidate), BinaryCodecError> {
    let (header, body) = decode_service_file_record(bytes)?;
    let candidate = match header.kind {
        ServiceFileKind::Negotiate => {
            require(get(body, 4, 4) == 0)?;
            ServiceFileCandidate::Negotiate {
                minimum_revision: get(body, 0, 2) as u16,
                maximum_revision: get(body, 2, 2) as u16,
            }
        }
        ServiceFileKind::SystemSnapshot => {
            let demand_generation = get(body, 0, 8);
            require(demand_generation != 0)?;
            ServiceFileCandidate::SystemSnapshot {
                demand_generation,
                state: get_system(body)?,
            }
        }
        _ => return Err(invalid()),
    };
    Ok((header, candidate))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum ServiceId {
    System = 1,
}

/// What Session fixed for this connection before launch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceProfile {
    Provider(ServiceId),
    Reader,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceFileEvent {
    Negotiated(ServiceProfile),
    /// The client's revision range does not include this revision.
    Refused,
    Submitted {
        submission_id: u64,
        candidate_kind: ServiceFileKind,
    },
    SystemPublished {
        generation: u64,
        qid_path: u64,
    },
    Demand {
        generation: u64,
        active: bool,
    },
}

pub fn encode_service_file_event(
    connection_epoch: u64,
    sequence: u64,
    event: ServiceFileEvent,
) -> Result<Vec<u8>, BinaryCodecError> {
    let kind = match event {
        ServiceFileEvent::Negotiated(_) => ServiceFileKind::Negotiated,
        ServiceFileEvent::Refused => ServiceFileKind::Refused,
        ServiceFileEvent::Submitted { .. } => ServiceFileKind::Submitted,
        ServiceFileEvent::SystemPublished { .. } => ServiceFileKind::ObjectPublished,
        ServiceFileEvent::Demand { .. } => ServiceFileKind::Demand,
    };
    let mut bytes = ServiceFileHeader {
        kind,
        connection_epoch,
        submission_id: 0,
        sequence,
    }
    .record()?;
    let body = &mut bytes[SERVICE_FILE_HEADER_BYTES..];
    match event {
        ServiceFileEvent::Negotiated(profile) => {
            let (profile, service) = match profile {
                ServiceProfile::Provider(service) => (1, service as u64),
                ServiceProfile::Reader => (2, 0),
            };
            put(body, 0, 2, u64::from(SERVICE_FILE_REVISION));
            put(body, 2, 2, profile);
            put(body, 4, 2, service);
        }
        ServiceFileEvent::Refused => put(body, 0, 2, UNSUPPORTED_REVISION),
        ServiceFileEvent::Submitted {
            submission_id,
            candidate_kind,
        } => {
            require(submission_id != 0 && candidate_kind.is_candidate())?;
            put(body, 0, 8, submission_id);
            put(body, 8, 2, candidate_kind as u64);
        }
        ServiceFileEvent::SystemPublished {
            generation,
            qid_path,
        } => {
            require(generation != 0 && qid_path != 0)?;
            put(body, 0, 2, ServiceFileKind::System as u64);
            put(body, 8, 8, generation);
            put(body, 16, 8, qid_path);
        }
        ServiceFileEvent::Demand { generation, active } => {
            require(generation != 0)?;
            put(body, 0, 8, generation);
            put(body, 8, 2, u64::from(active));
        }
    }
    Ok(bytes)
}

pub fn decode_service_file_event(
    bytes: &[u8],
) -> Result<(ServiceFileHeader, ServiceFileEvent), BinaryCodecError> {
    let (header, body) = decode_service_file_record(bytes)?;
    let event = match header.kind {
        ServiceFileKind::Negotiated => {
            require(get(body, 0, 2) == u64::from(SERVICE_FILE_REVISION) && get(body, 6, 2) == 0)?;
            ServiceFileEvent::Negotiated(match (get(body, 2, 2), get(body, 4, 2)) {
                (1, 1) => ServiceProfile::Provider(ServiceId::System),
                (2, 0) => ServiceProfile::Reader,
                _ => return Err(invalid()),
            })
        }
        ServiceFileKind::Refused => {
            require(get(body, 0, 8) == UNSUPPORTED_REVISION)?;
            ServiceFileEvent::Refused
        }
        ServiceFileKind::Submitted => {
            let submission_id = get(body, 0, 8);
            let candidate_kind = ServiceFileKind::decode(get(body, 8, 2))?;
            require(submission_id != 0 && candidate_kind.is_candidate() && get(body, 10, 6) == 0)?;
            ServiceFileEvent::Submitted {
                submission_id,
                candidate_kind,
            }
        }
        ServiceFileKind::ObjectPublished => {
            let (generation, qid_path) = (get(body, 8, 8), get(body, 16, 8));
            require(
                get(body, 0, 8) == ServiceFileKind::System as u64
                    && generation != 0
                    && qid_path != 0,
            )?;
            ServiceFileEvent::SystemPublished {
                generation,
                qid_path,
            }
        }
        ServiceFileKind::Demand => {
            let (generation, active) = (get(body, 0, 8), get(body, 8, 8));
            require(generation != 0 && active <= 1)?;
            ServiceFileEvent::Demand {
                generation,
                active: active == 1,
            }
        }
        _ => return Err(invalid()),
    };
    Ok((header, event))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceFileSubmit {
    pub connection_epoch: u64,
    pub submission_id: u64,
    pub candidate_bytes: u32,
}

impl ServiceFileSubmit {
    fn validate(self) -> Result<(), BinaryCodecError> {
        require(
            self.connection_epoch != 0
                && self.submission_id != 0
                && (40..=SERVICE_FILE_MAX_RECORD_BYTES as u32).contains(&self.candidate_bytes),
        )
    }

    pub fn encode(self) -> Result<[u8; 24], BinaryCodecError> {
        self.validate()?;
        let mut bytes = [0; 24];
        put(&mut bytes, 0, 8, self.connection_epoch);
        put(&mut bytes, 8, 8, self.submission_id);
        put(&mut bytes, 16, 4, u64::from(self.candidate_bytes));
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        require(bytes.len() == 24 && get(bytes, 20, 4) == 0)?;
        let submit = Self {
            connection_epoch: get(bytes, 0, 8),
            submission_id: get(bytes, 8, 8),
            candidate_bytes: get(bytes, 16, 4) as u32,
        };
        submit.validate()?;
        Ok(submit)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceFileAck {
    pub connection_epoch: u64,
    pub sequence: u64,
}

impl ServiceFileAck {
    pub fn encode(self) -> Result<[u8; 16], BinaryCodecError> {
        require(self.connection_epoch != 0 && self.sequence != 0)?;
        let mut bytes = [0; 16];
        put(&mut bytes, 0, 8, self.connection_epoch);
        put(&mut bytes, 8, 8, self.sequence);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        require(bytes.len() == 16)?;
        let ack = Self {
            connection_epoch: get(bytes, 0, 8),
            sequence: get(bytes, 8, 8),
        };
        require(ack.connection_epoch != 0 && ack.sequence != 0)?;
        Ok(ack)
    }
}
