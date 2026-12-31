//! Service role file records, defined by
//! `protocol/sophia-service-files-v1.kdl`. Parsing checks byte shape and the
//! declared value rules. The export owns admission, epochs, demand and custody.
use crate::BinaryCodecError;

mod battery;
mod content;
mod control;
mod network;
mod power;
mod system;
mod volume;
pub use battery::*;
pub use content::*;
pub use control::*;
pub use network::*;
pub use power::*;
pub use system::*;
pub use volume::*;

/// The newest revision with a layout. Revision 1 has only `system`, revision 2
/// adds `battery`, revision 3 adds `volume` and its actions, revision 4 adds
/// `network`, revision 5 adds `session` and `power`, and revision 6 adds `theme`
/// and `settings`.
pub const SERVICE_FILE_REVISION: u16 = 6;
pub const SERVICE_FILE_HEADER_BYTES: usize = 32;
/// For every record except `theme` and `settings`.
pub const SERVICE_FILE_MAX_RECORD_BYTES: usize = 1024;
pub const SERVICE_FILE_JOURNAL_RECORDS: u32 = 64;
pub const SERVICE_FILE_JOURNAL_BYTES: u32 = 4096;
pub const SERVICE_FILE_INTERVAL_MS: u32 = 1000;
pub const SERVICE_FILE_SILENCE_MS: u32 = 3000;

const API_VERSION: u64 = 1;
const UNSUPPORTED_REVISION: u64 = 1;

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
    Battery = 3,
    Volume = 4,
    Network = 5,
    Session = 6,
    Power = 7,
    Theme = 8,
    Settings = 9,
    Negotiated = 16,
    Refused = 17,
    Submitted = 18,
    ObjectPublished = 19,
    ActionResult = 20,
    Demand = 32,
    Perform = 33,
    PerformPower = 34,
    Negotiate = 256,
    SystemSnapshot = 257,
    BatterySnapshot = 258,
    VolumeSnapshot = 259,
    VolumeAction = 260,
    ActionOutcome = 261,
    NetworkSnapshot = 262,
    PowerSnapshot = 263,
    SessionAction = 264,
    PowerAction = 265,
}

impl ServiceFileKind {
    fn decode(value: u64) -> Result<Self, BinaryCodecError> {
        Ok(match value {
            1 => Self::Limits,
            2 => Self::System,
            3 => Self::Battery,
            4 => Self::Volume,
            5 => Self::Network,
            6 => Self::Session,
            7 => Self::Power,
            8 => Self::Theme,
            9 => Self::Settings,
            16 => Self::Negotiated,
            17 => Self::Refused,
            18 => Self::Submitted,
            19 => Self::ObjectPublished,
            20 => Self::ActionResult,
            32 => Self::Demand,
            33 => Self::Perform,
            34 => Self::PerformPower,
            256 => Self::Negotiate,
            257 => Self::SystemSnapshot,
            258 => Self::BatterySnapshot,
            259 => Self::VolumeSnapshot,
            260 => Self::VolumeAction,
            261 => Self::ActionOutcome,
            262 => Self::NetworkSnapshot,
            263 => Self::PowerSnapshot,
            264 => Self::SessionAction,
            265 => Self::PowerAction,
            _ => return Err(BinaryCodecError::UnknownMessageKind(value as u16)),
        })
    }

    /// The whole body, or for `theme` and `settings` the part before the contents.
    pub const fn body_bytes(self) -> usize {
        match self {
            Self::Negotiated | Self::Refused | Self::Negotiate => 8,
            Self::Submitted | Self::Demand | Self::ActionResult | Self::ActionOutcome => 16,
            Self::SessionAction | Self::PowerAction | Self::PerformPower => 16,
            Self::ObjectPublished | Self::Perform | Self::VolumeAction => 24,
            Self::Limits | Self::Battery | Self::BatterySnapshot => 32,
            Self::Session | Self::Power | Self::PowerSnapshot => 32,
            Self::Theme | Self::Settings => SERVICE_FILE_CONTENT_PREFIX_BYTES,
            Self::Network | Self::NetworkSnapshot => 40,
            Self::System | Self::SystemSnapshot => 56,
            Self::Volume | Self::VolumeSnapshot => VOLUME_BODY_BYTES,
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
    let fixed = header.kind.body_bytes();
    let contents = match header.kind {
        ServiceFileKind::Theme | ServiceFileKind::Settings if body.len() >= fixed => {
            get(body, 16, 4) as usize
        }
        _ => 0,
    };
    require(contents <= SERVICE_FILE_MAX_CONTENT_BYTES && body.len() == fixed + contents)?;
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
    // Fixed for every revision, because a client reads this before it negotiates.
    (0, 2, 1),
    (2, 2, 0),
    (4, 4, SERVICE_FILE_JOURNAL_RECORDS as u64),
    (8, 4, SERVICE_FILE_JOURNAL_BYTES as u64),
    (12, 4, SERVICE_FILE_MAX_RECORD_BYTES as u64),
    (24, 4, SERVICE_FILE_INTERVAL_MS as u64),
    (28, 4, SERVICE_FILE_SILENCE_MS as u64),
];

/// A service's state. Only an available service carries facts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceState<T> {
    Available(T),
    Waiting,
    Unsupported,
}

/// Writes the state and returns the facts still to be written.
fn put_state<T>(body: &mut [u8], state: ServiceState<T>) -> Option<T> {
    let (value, facts) = match state {
        ServiceState::Available(facts) => (1, Some(facts)),
        ServiceState::Waiting => (2, None),
        ServiceState::Unsupported => (3, None),
    };
    put(body, 8, 2, value);
    facts
}

/// Reads the state. Only an available service may have facts.
fn get_state<T>(
    body: &[u8],
    facts: T,
    validate: impl FnOnce(&T) -> Result<(), BinaryCodecError>,
) -> Result<ServiceState<T>, BinaryCodecError> {
    match get(body, 8, 2) {
        1 => {
            validate(&facts)?;
            Ok(ServiceState::Available(facts))
        }
        state @ (2 | 3) => {
            require(get(body, 16, 4) == 0)?;
            Ok(if state == 2 {
                ServiceState::Waiting
            } else {
                ServiceState::Unsupported
            })
        }
        _ => Err(invalid()),
    }
}

/// A fact's field. Without its bit it must be zero, or two readers could
/// disagree.
fn get_fact(body: &[u8], bit: u64, at: usize, width: usize) -> Result<u64, BinaryCodecError> {
    let value = get(body, at, width);
    require(get(body, 16, 4) & bit != 0 || value == 0)?;
    Ok(value)
}

// A volume record is about a kilobyte, and one exists at a time for each open.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceFileObject {
    Limits(ServiceFileLimits),
    System {
        generation: u64,
        state: ServiceState<SystemFacts>,
    },
    Battery {
        generation: u64,
        state: ServiceState<BatteryFacts>,
    },
    Volume {
        generation: u64,
        /// Changes with the devices, a default or the provider, not a level.
        target_generation: u64,
        state: ServiceState<VolumeFacts>,
    },
    Network {
        generation: u64,
        state: ServiceState<NetworkFacts>,
    },
    Session {
        generation: u64,
        /// Changes whenever a bit does.
        target_generation: u64,
        state: ServiceState<SessionFacts>,
    },
    Power {
        generation: u64,
        /// Changes with a bit or the provider.
        target_generation: u64,
        state: ServiceState<PowerFacts>,
    },
}

pub fn encode_service_file_object(
    connection_epoch: u64,
    object: ServiceFileObject,
) -> Result<Vec<u8>, BinaryCodecError> {
    let kind = match object {
        ServiceFileObject::Limits(_) => ServiceFileKind::Limits,
        ServiceFileObject::System { .. } => ServiceFileKind::System,
        ServiceFileObject::Battery { .. } => ServiceFileKind::Battery,
        ServiceFileObject::Volume { .. } => ServiceFileKind::Volume,
        ServiceFileObject::Network { .. } => ServiceFileKind::Network,
        ServiceFileObject::Session { .. } => ServiceFileKind::Session,
        ServiceFileObject::Power { .. } => ServiceFileKind::Power,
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
        ServiceFileObject::Battery { generation, state } => {
            require(generation != 0)?;
            put(body, 0, 8, generation);
            put_battery(body, state)?;
        }
        ServiceFileObject::Volume {
            generation,
            target_generation,
            state,
        } => {
            require(generation != 0 && target_generation != 0)?;
            put(body, 0, 8, generation);
            put(body, 24, 8, target_generation);
            put_volume(body, state)?;
        }
        ServiceFileObject::Network { generation, state } => {
            require(generation != 0)?;
            put(body, 0, 8, generation);
            put_network(body, state)?;
        }
        ServiceFileObject::Session {
            generation,
            target_generation,
            state,
        } => {
            require(generation != 0 && target_generation != 0)?;
            put(body, 0, 8, generation);
            put(body, 24, 8, target_generation);
            put_session(body, state);
        }
        ServiceFileObject::Power {
            generation,
            target_generation,
            state,
        } => {
            require(generation != 0 && target_generation != 0)?;
            put(body, 0, 8, generation);
            put(body, 24, 8, target_generation);
            put_power(body, state);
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
        ServiceFileKind::Volume => {
            let (generation, target_generation) = (get(body, 0, 8), get(body, 24, 8));
            require(generation != 0 && target_generation != 0)?;
            ServiceFileObject::Volume {
                generation,
                target_generation,
                state: get_volume(body)?,
            }
        }
        kind @ (ServiceFileKind::Session | ServiceFileKind::Power) => {
            let (generation, target_generation) = (get(body, 0, 8), get(body, 24, 8));
            require(generation != 0 && target_generation != 0)?;
            if kind == ServiceFileKind::Session {
                ServiceFileObject::Session {
                    generation,
                    target_generation,
                    state: get_session(body)?,
                }
            } else {
                ServiceFileObject::Power {
                    generation,
                    target_generation,
                    state: get_power(body)?,
                }
            }
        }
        kind @ (ServiceFileKind::System | ServiceFileKind::Battery | ServiceFileKind::Network) => {
            let generation = get(body, 0, 8);
            require(generation != 0)?;
            match kind {
                ServiceFileKind::System => ServiceFileObject::System {
                    generation,
                    state: get_system(body)?,
                },
                ServiceFileKind::Battery => ServiceFileObject::Battery {
                    generation,
                    state: get_battery(body)?,
                },
                _ => ServiceFileObject::Network {
                    generation,
                    state: get_network(body)?,
                },
            }
        }
        _ => return Err(invalid()),
    };
    Ok((header, object))
}

// A volume record is about a kilobyte, and one exists at a time for each open.
#[allow(clippy::large_enum_variant)]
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
    BatterySnapshot {
        demand_generation: u64,
        state: ServiceState<BatteryFacts>,
    },
    VolumeSnapshot {
        demand_generation: u64,
        state: ServiceState<VolumeFacts>,
    },
    /// From a reader. It names the target generation that the reader showed.
    VolumeAction {
        target_generation: u64,
        action: VolumeAction,
    },
    /// From a provider, once for each `Perform`. Never `Unknown`.
    ActionOutcome {
        action_id: u64,
        outcome: ActionOutcome,
    },
    NetworkSnapshot {
        demand_generation: u64,
        state: ServiceState<NetworkFacts>,
    },
    PowerSnapshot {
        demand_generation: u64,
        state: ServiceState<PowerFacts>,
    },
    /// From a reader. Session performs it.
    SessionAction {
        target_generation: u64,
        action: SessionAction,
    },
    /// From a reader. A provider performs it, after Session has confirmed it.
    PowerAction {
        target_generation: u64,
        action: PowerAction,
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
        ServiceFileCandidate::BatterySnapshot { .. } => ServiceFileKind::BatterySnapshot,
        ServiceFileCandidate::VolumeSnapshot { .. } => ServiceFileKind::VolumeSnapshot,
        ServiceFileCandidate::VolumeAction { .. } => ServiceFileKind::VolumeAction,
        ServiceFileCandidate::ActionOutcome { .. } => ServiceFileKind::ActionOutcome,
        ServiceFileCandidate::NetworkSnapshot { .. } => ServiceFileKind::NetworkSnapshot,
        ServiceFileCandidate::PowerSnapshot { .. } => ServiceFileKind::PowerSnapshot,
        ServiceFileCandidate::SessionAction { .. } => ServiceFileKind::SessionAction,
        ServiceFileCandidate::PowerAction { .. } => ServiceFileKind::PowerAction,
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
        ServiceFileCandidate::BatterySnapshot {
            demand_generation,
            state,
        } => {
            require(demand_generation != 0)?;
            put(body, 0, 8, demand_generation);
            put_battery(body, state)?;
        }
        ServiceFileCandidate::VolumeSnapshot {
            demand_generation,
            state,
        } => {
            require(demand_generation != 0)?;
            put(body, 0, 8, demand_generation);
            put_volume(body, state)?;
        }
        ServiceFileCandidate::VolumeAction {
            target_generation,
            action,
        } => {
            require(target_generation != 0)?;
            put(body, 0, 8, target_generation);
            put_action(body, action)?;
        }
        ServiceFileCandidate::ActionOutcome { action_id, outcome } => {
            require(action_id != 0 && outcome != ActionOutcome::Unknown)?;
            put(body, 0, 8, action_id);
            put(body, 8, 2, outcome as u64);
        }
        ServiceFileCandidate::NetworkSnapshot {
            demand_generation,
            state,
        } => {
            require(demand_generation != 0)?;
            put(body, 0, 8, demand_generation);
            put_network(body, state)?;
        }
        ServiceFileCandidate::PowerSnapshot {
            demand_generation,
            state,
        } => {
            require(demand_generation != 0)?;
            put(body, 0, 8, demand_generation);
            put_power(body, state);
        }
        ServiceFileCandidate::SessionAction {
            target_generation,
            action,
        } => {
            require(target_generation != 0)?;
            put(body, 0, 8, target_generation);
            put(body, 8, 2, action as u64);
        }
        ServiceFileCandidate::PowerAction {
            target_generation,
            action,
        } => {
            require(target_generation != 0)?;
            put(body, 0, 8, target_generation);
            put(body, 8, 2, action as u64);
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
        ServiceFileKind::VolumeSnapshot => {
            let demand_generation = get(body, 0, 8);
            require(demand_generation != 0 && get(body, 24, 8) == 0)?;
            ServiceFileCandidate::VolumeSnapshot {
                demand_generation,
                state: get_volume(body)?,
            }
        }
        ServiceFileKind::PowerSnapshot => {
            let demand_generation = get(body, 0, 8);
            require(demand_generation != 0 && get(body, 24, 8) == 0)?;
            ServiceFileCandidate::PowerSnapshot {
                demand_generation,
                state: get_power(body)?,
            }
        }
        kind @ (ServiceFileKind::SessionAction | ServiceFileKind::PowerAction) => {
            let target_generation = get(body, 0, 8);
            require(target_generation != 0)?;
            if kind == ServiceFileKind::SessionAction {
                ServiceFileCandidate::SessionAction {
                    target_generation,
                    action: get_session_action(body)?,
                }
            } else {
                ServiceFileCandidate::PowerAction {
                    target_generation,
                    action: get_power_action(body)?,
                }
            }
        }
        ServiceFileKind::VolumeAction => {
            let target_generation = get(body, 0, 8);
            require(target_generation != 0)?;
            ServiceFileCandidate::VolumeAction {
                target_generation,
                action: get_action(body)?,
            }
        }
        ServiceFileKind::ActionOutcome => {
            let (action_id, outcome) = (get(body, 0, 8), get_outcome(body)?);
            require(action_id != 0 && outcome != ActionOutcome::Unknown)?;
            ServiceFileCandidate::ActionOutcome { action_id, outcome }
        }
        kind @ (ServiceFileKind::SystemSnapshot
        | ServiceFileKind::BatterySnapshot
        | ServiceFileKind::NetworkSnapshot) => {
            let demand_generation = get(body, 0, 8);
            require(demand_generation != 0)?;
            match kind {
                ServiceFileKind::SystemSnapshot => ServiceFileCandidate::SystemSnapshot {
                    demand_generation,
                    state: get_system(body)?,
                },
                ServiceFileKind::BatterySnapshot => ServiceFileCandidate::BatterySnapshot {
                    demand_generation,
                    state: get_battery(body)?,
                },
                _ => ServiceFileCandidate::NetworkSnapshot {
                    demand_generation,
                    state: get_network(body)?,
                },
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
    /// Needs revision 2.
    Battery = 2,
    /// Needs revision 3.
    Volume = 3,
    /// Needs revision 4.
    Network = 4,
    /// Needs revision 5. Session supplies it, so it has no provider.
    Session = 5,
    /// Needs revision 5.
    Power = 6,
    /// Needs revision 6. The session's theme file, without a provider.
    Theme = 7,
    /// Needs revision 6. The component's own settings file, without a provider.
    Settings = 8,
}

impl ServiceId {
    /// Whether a provider supplies it. Session supplies the others itself.
    pub const fn has_provider(self) -> bool {
        !matches!(self, Self::Session | Self::Theme | Self::Settings)
    }

    /// The oldest revision that has this service.
    pub const fn revision(self) -> u16 {
        match self {
            Self::Session | Self::Power => 5,
            Self::Theme | Self::Settings => 6,
            earlier => earlier as u16,
        }
    }

    const fn object(self) -> ServiceFileKind {
        match self {
            Self::System => ServiceFileKind::System,
            Self::Battery => ServiceFileKind::Battery,
            Self::Volume => ServiceFileKind::Volume,
            Self::Network => ServiceFileKind::Network,
            Self::Session => ServiceFileKind::Session,
            Self::Power => ServiceFileKind::Power,
            Self::Theme => ServiceFileKind::Theme,
            Self::Settings => ServiceFileKind::Settings,
        }
    }
}

/// What Session fixed for this connection before launch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceProfile {
    Provider(ServiceId),
    Reader,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceFileEvent {
    Negotiated {
        revision: u16,
        profile: ServiceProfile,
    },
    /// The client's revision range has none that Session and the profile share.
    Refused,
    Submitted {
        submission_id: u64,
        candidate_kind: ServiceFileKind,
    },
    ObjectPublished {
        service: ServiceId,
        generation: u64,
        qid_path: u64,
    },
    Demand {
        generation: u64,
        active: bool,
    },
    /// To a reader, once for each accepted action.
    ActionResult {
        submission_id: u64,
        outcome: ActionOutcome,
    },
    /// To a provider. Session numbers actions within the connection.
    Perform {
        action_id: u64,
        action: VolumeAction,
    },
    /// The same to a provider of `power`.
    PerformPower {
        action_id: u64,
        action: PowerAction,
    },
}

pub fn encode_service_file_event(
    connection_epoch: u64,
    sequence: u64,
    event: ServiceFileEvent,
) -> Result<Vec<u8>, BinaryCodecError> {
    let kind = match event {
        ServiceFileEvent::Negotiated { .. } => ServiceFileKind::Negotiated,
        ServiceFileEvent::Refused => ServiceFileKind::Refused,
        ServiceFileEvent::Submitted { .. } => ServiceFileKind::Submitted,
        ServiceFileEvent::ObjectPublished { .. } => ServiceFileKind::ObjectPublished,
        ServiceFileEvent::Demand { .. } => ServiceFileKind::Demand,
        ServiceFileEvent::ActionResult { .. } => ServiceFileKind::ActionResult,
        ServiceFileEvent::Perform { .. } => ServiceFileKind::Perform,
        ServiceFileEvent::PerformPower { .. } => ServiceFileKind::PerformPower,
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
        ServiceFileEvent::Negotiated { revision, profile } => {
            require((1..=SERVICE_FILE_REVISION).contains(&revision))?;
            let (profile, service) = match profile {
                ServiceProfile::Provider(service) => {
                    require(revision >= service.revision() && service.has_provider())?;
                    (1, service as u64)
                }
                ServiceProfile::Reader => (2, 0),
            };
            put(body, 0, 2, u64::from(revision));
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
        ServiceFileEvent::ObjectPublished {
            service,
            generation,
            qid_path,
        } => {
            require(generation != 0 && qid_path != 0)?;
            put(body, 0, 2, service.object() as u64);
            put(body, 8, 8, generation);
            put(body, 16, 8, qid_path);
        }
        ServiceFileEvent::Demand { generation, active } => {
            require(generation != 0)?;
            put(body, 0, 8, generation);
            put(body, 8, 2, u64::from(active));
        }
        ServiceFileEvent::ActionResult {
            submission_id,
            outcome,
        } => {
            require(submission_id != 0)?;
            put(body, 0, 8, submission_id);
            put(body, 8, 2, outcome as u64);
        }
        ServiceFileEvent::Perform { action_id, action } => {
            require(action_id != 0)?;
            put(body, 0, 8, action_id);
            put_action(body, action)?;
        }
        ServiceFileEvent::PerformPower { action_id, action } => {
            require(action_id != 0)?;
            put(body, 0, 8, action_id);
            put(body, 8, 2, action as u64);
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
            let revision = get(body, 0, 2) as u16;
            require((1..=SERVICE_FILE_REVISION).contains(&revision) && get(body, 6, 2) == 0)?;
            let profile = match (get(body, 2, 2), get(body, 4, 2)) {
                (1, 1) => ServiceProfile::Provider(ServiceId::System),
                (1, 2) if revision >= ServiceId::Battery.revision() => {
                    ServiceProfile::Provider(ServiceId::Battery)
                }
                (1, 3) if revision >= ServiceId::Volume.revision() => {
                    ServiceProfile::Provider(ServiceId::Volume)
                }
                (1, 4) if revision >= ServiceId::Network.revision() => {
                    ServiceProfile::Provider(ServiceId::Network)
                }
                (1, 6) if revision >= ServiceId::Power.revision() => {
                    ServiceProfile::Provider(ServiceId::Power)
                }
                (2, 0) => ServiceProfile::Reader,
                _ => return Err(invalid()),
            };
            ServiceFileEvent::Negotiated { revision, profile }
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
            let service = match get(body, 0, 8) {
                2 => ServiceId::System,
                3 => ServiceId::Battery,
                4 => ServiceId::Volume,
                5 => ServiceId::Network,
                6 => ServiceId::Session,
                7 => ServiceId::Power,
                8 => ServiceId::Theme,
                9 => ServiceId::Settings,
                _ => return Err(invalid()),
            };
            require(generation != 0 && qid_path != 0)?;
            ServiceFileEvent::ObjectPublished {
                service,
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
        ServiceFileKind::ActionResult => {
            let submission_id = get(body, 0, 8);
            require(submission_id != 0)?;
            ServiceFileEvent::ActionResult {
                submission_id,
                outcome: get_outcome(body)?,
            }
        }
        ServiceFileKind::Perform => {
            let action_id = get(body, 0, 8);
            require(action_id != 0)?;
            ServiceFileEvent::Perform {
                action_id,
                action: get_action(body)?,
            }
        }
        ServiceFileKind::PerformPower => {
            let action_id = get(body, 0, 8);
            require(action_id != 0)?;
            ServiceFileEvent::PerformPower {
                action_id,
                action: get_power_action(body)?,
            }
        }
        _ => return Err(invalid()),
    };
    Ok((header, event))
}
