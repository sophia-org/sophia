//! Passive records for `sophia_service_fs_v1`, defined by
//! `spec/sophia-service-files-v1.kdl`. A decoded record grants nothing.
//!
//! Only what a client needs is here: it decodes objects and events, and
//! encodes candidates and controls.

mod contents;
mod network;
mod power;
mod volume;
pub use contents::*;
pub use network::*;
pub use power::*;
pub use volume::*;

/// The largest record the contract allows, except for `theme` and `settings`.
pub const MAX_RECORD_BYTES: usize = 1024;
/// The least time between two accepted `system`, `battery`, `network` or `power`
/// snapshots.
pub const INTERVAL_MS: u64 = 1000;
/// How long a `system` or `network` value may go without a replacement before Session
/// withdraws it.
pub const SILENCE_MS: u64 = 3000;
/// The same for `battery` and `power`.
pub const BATTERY_SILENCE_MS: u64 = 30_000;
/// The longest a `battery` or `power` provider may wait before it submits again.
pub const BATTERY_REFRESH_MS: u64 = 10_000;
/// The newest revision. Battery needs revision 2, volume revision 3, network
/// revision 4, session and power revision 5, and theme and settings revision 6.
pub const REVISION: u16 = 6;

const HEADER: usize = 32;
const LIMITS: u64 = 1;
const SYSTEM: u64 = 2;
const BATTERY: u64 = 3;
const VOLUME: u64 = 4;
const NETWORK: u64 = 5;
const SESSION: u64 = 6;
const POWER: u64 = 7;
const THEME: u64 = 8;
const SETTINGS: u64 = 9;
const NEGOTIATE: u64 = 256;
const SNAPSHOT: u64 = 257;
const BATTERY_SNAPSHOT: u64 = 258;
const VOLUME_SNAPSHOT: u64 = 259;
const VOLUME_ACTION: u64 = 260;
const ACTION_OUTCOME: u64 = 261;
const NETWORK_SNAPSHOT: u64 = 262;
const POWER_SNAPSHOT: u64 = 263;
const SESSION_ACTION: u64 = 264;
const POWER_ACTION: u64 = 265;

const CPU_BUSY: u64 = 1;
const LOGICAL_CPUS: u64 = 2;
const MEMORY: u64 = 4;
const SWAP: u64 = 8;

const CHARGE: u64 = 1;
const FLOW: u64 = 2;
const EXTERNAL_POWER: u64 = 4;
const TIME_LEFT: u64 = 8;

/// The bytes or values break the contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Invalid;

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid service record")
    }
}

impl std::error::Error for Invalid {}

fn check(valid: bool) -> Result<(), Invalid> {
    if valid { Ok(()) } else { Err(Invalid) }
}

fn get(bytes: &[u8], at: usize, width: usize) -> u64 {
    bytes[at..at + width]
        .iter()
        .rev()
        .fold(0, |value, byte| value << 8 | u64::from(*byte))
}

fn put(bytes: &mut [u8], at: usize, width: usize, value: u64) {
    bytes[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Service {
    System,
    Battery,
    Volume,
    Network,
    /// Session itself supplies this. It has no provider.
    Session,
    Power,
    /// Session itself supplies this. It has no provider.
    Theme,
    /// The same.
    Settings,
}

/// What Session fixed for this connection before launch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    /// Publishes facts for one service.
    Provider(Service),
    /// Reads the services it was granted.
    Reader,
}

/// An amount in use out of a total, in bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Usage {
    pub total_bytes: u64,
    pub used_bytes: u64,
}

/// `None` is a fact the provider could not measure. Never show it as zero.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SystemFacts {
    /// Time not idle across online logical processors, in thousandths.
    pub cpu_busy_permille: Option<u16>,
    pub logical_cpus: Option<u16>,
    pub memory: Option<Usage>,
    /// A total of zero means that the host has no swap.
    pub swap: Option<Usage>,
}

impl SystemFacts {
    fn check(&self) -> Result<(), Invalid> {
        check(
            *self != Self::default()
                && self.cpu_busy_permille.is_none_or(|busy| busy <= 1000)
                && self.logical_cpus != Some(0)
                && self.memory.is_none_or(|memory| memory.total_bytes != 0)
                && [self.memory, self.swap]
                    .into_iter()
                    .flatten()
                    .all(|usage| usage.used_bytes <= usage.total_bytes),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatteryFlow {
    Discharging = 1,
    Charging = 2,
    Full = 3,
    /// On external power, but neither charging nor full.
    Holding = 4,
}

/// All batteries that power the host, as one. `None` is a fact the provider
/// could not measure. Never show it as zero.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BatteryFacts {
    /// Energy left out of the current full capacity, in thousandths.
    pub charge_permille: Option<u16>,
    pub flow: Option<BatteryFlow>,
    pub external_power: Option<bool>,
    /// The host's estimate until empty while discharging, or until full while
    /// charging. No other flow has one.
    pub time_left_seconds: Option<u32>,
}

impl BatteryFacts {
    fn check(&self) -> Result<(), Invalid> {
        let moving = matches!(
            self.flow,
            Some(BatteryFlow::Discharging | BatteryFlow::Charging)
        );
        check(
            *self != Self::default()
                && self.charge_permille.is_none_or(|charge| charge <= 1000)
                && (moving || self.time_left_seconds.is_none()),
        )
    }
}

/// Only an available service has facts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State<T = SystemFacts> {
    Available(T),
    /// No current facts. Some may arrive later.
    Waiting,
    /// The provider says this host cannot supply the service.
    Unsupported,
}

impl<T> State<T> {
    fn as_ref(&self) -> State<&T> {
        match self {
            State::Available(facts) => State::Available(facts),
            State::Waiting => State::Waiting,
            State::Unsupported => State::Unsupported,
        }
    }
}

/// The two limits an owner may choose. The rest are fixed, and checked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub assembly_timeout_ms: u32,
    pub ack_progress_timeout_ms: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Negotiated {
        revision: u16,
        profile: Profile,
    },
    /// The owner supports none of the offered revisions.
    Refused,
    /// The owner took custody of a candidate.
    Submitted {
        submission: u64,
        candidate_kind: u16,
    },
    ObjectPublished {
        service: Service,
        generation: u64,
        qid_path: u64,
    },
    Demand {
        generation: u64,
        active: bool,
    },
    /// To a reader, once for each submitted action.
    ActionResult {
        submission: u64,
        outcome: ActionOutcome,
    },
    /// To a provider. Do it at most once, and answer with this identifier.
    Perform {
        id: u64,
        action: Action,
    },
    /// The same to a provider of `power`. Session has already asked the person.
    PerformPower {
        id: u64,
        action: PowerAction,
    },
}

/// Checks the whole `api` file against the expected profile and returns the
/// connection epoch.
pub fn decode_api(bytes: &[u8], profile: Profile) -> Result<u64, Invalid> {
    let prefix: &[u8] = match profile {
        Profile::Provider(_) => b"sophia-service-files version=1 role=provider epoch=",
        Profile::Reader => b"sophia-service-files version=1 role=reader epoch=",
    };
    let digits = bytes
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(b" fd_transfer=none\n"))
        .ok_or(Invalid)?;
    // A leading zero also covers the reserved epoch zero.
    check(digits.iter().all(u8::is_ascii_digit) && digits.first() != Some(&b'0'))?;
    std::str::from_utf8(digits)
        .ok()
        .and_then(|digits| digits.parse().ok())
        .ok_or(Invalid)
}

/// Checks the envelope and epoch. Returns the kind, sequence and body.
fn open(bytes: &[u8], epoch: u64) -> Result<(u64, u64, &[u8]), Invalid> {
    check(bytes.len() >= HEADER)?;
    let (kind, sequence) = (get(bytes, 6, 2), get(bytes, 24, 8));
    let body = match kind {
        16 | 17 => 8,
        18 | 20 | 32 | 34 => 16,
        19 | 33 => 24,
        LIMITS | BATTERY => 32,
        SYSTEM => 56,
        VOLUME => volume::BODY,
        NETWORK => network::BODY,
        SESSION | POWER => power::BODY,
        THEME | SETTINGS => contents::body_bytes(bytes)?,
        _ => return Err(Invalid),
    };
    check(
        bytes.len() == HEADER + body
            && get(bytes, 0, 4) == bytes.len() as u64
            && get(bytes, 4, 2) == 1
            && epoch != 0
            && get(bytes, 8, 8) == epoch
            && get(bytes, 16, 8) == 0
            // Objects carry no sequence, events always do.
            && (sequence != 0) == (kind >= 16),
    )?;
    Ok((kind, sequence, &bytes[HEADER..]))
}

pub fn decode_limits(bytes: &[u8], epoch: u64) -> Result<Limits, Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(
        kind == LIMITS
            && get(body, 0, 4) == 1
            && get(body, 4, 4) == 64
            && get(body, 8, 4) == 4096
            && get(body, 12, 4) == MAX_RECORD_BYTES as u64
            && (1..=12_000).contains(&get(body, 16, 4))
            && (1..=2000).contains(&get(body, 20, 4))
            && get(body, 24, 4) == INTERVAL_MS
            && get(body, 28, 4) == SILENCE_MS,
    )?;
    Ok(Limits {
        assembly_timeout_ms: get(body, 16, 4) as u32,
        ack_progress_timeout_ms: get(body, 20, 4) as u32,
    })
}

/// A fact without its bit must be zero, so it cannot be shown by mistake.
fn fact(body: &[u8], bit: u64, at: usize, width: usize) -> Result<Option<u64>, Invalid> {
    let (present, value) = (get(body, 16, 4) & bit != 0, get(body, at, width));
    check(present || value == 0)?;
    Ok(present.then_some(value))
}

/// Facts come with the available state, and with no other.
fn state<T>(
    body: &[u8],
    facts: T,
    valid: impl FnOnce(&T) -> Result<(), Invalid>,
) -> Result<State<T>, Invalid> {
    match (get(body, 8, 2), get(body, 16, 4)) {
        (1, _) => {
            valid(&facts)?;
            Ok(State::Available(facts))
        }
        (2, 0) => Ok(State::Waiting),
        (3, 0) => Ok(State::Unsupported),
        _ => Err(Invalid),
    }
}

/// Returns the object's generation and state.
pub fn decode_battery(bytes: &[u8], epoch: u64) -> Result<(u64, State<BatteryFacts>), Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(kind == BATTERY)?;
    let generation = get(body, 0, 8);
    check(generation != 0 && get(body, 16, 4) <= 15 && get(body, 24, 8) == 0)?;
    let flow = match fact(body, FLOW, 12, 2)? {
        None => None,
        Some(1) => Some(BatteryFlow::Discharging),
        Some(2) => Some(BatteryFlow::Charging),
        Some(3) => Some(BatteryFlow::Full),
        Some(4) => Some(BatteryFlow::Holding),
        Some(_) => return Err(Invalid),
    };
    let external = fact(body, EXTERNAL_POWER, 14, 2)?;
    check(external.is_none_or(|value| value <= 1))?;
    let facts = BatteryFacts {
        charge_permille: fact(body, CHARGE, 10, 2)?.map(|value| value as u16),
        flow,
        external_power: external.map(|value| value == 1),
        time_left_seconds: fact(body, TIME_LEFT, 20, 4)?.map(|value| value as u32),
    };
    Ok((generation, state(body, facts, BatteryFacts::check)?))
}

/// Returns the object's generation and state.
pub fn decode_system(bytes: &[u8], epoch: u64) -> Result<(u64, State), Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(kind == SYSTEM)?;
    let (generation, present) = (get(body, 0, 8), get(body, 16, 4));
    check(generation != 0 && present <= 15 && get(body, 14, 2) == 0 && get(body, 20, 4) == 0)?;
    let usage = |bit, at| {
        let (total, used) = (fact(body, bit, at, 8)?, fact(body, bit, at + 8, 8)?);
        Ok(total.zip(used).map(|(total_bytes, used_bytes)| Usage {
            total_bytes,
            used_bytes,
        }))
    };
    let facts = SystemFacts {
        cpu_busy_permille: fact(body, CPU_BUSY, 10, 2)?.map(|value| value as u16),
        logical_cpus: fact(body, LOGICAL_CPUS, 12, 2)?.map(|value| value as u16),
        memory: usage(MEMORY, 24)?,
        swap: usage(SWAP, 40)?,
    };
    Ok((generation, state(body, facts, SystemFacts::check)?))
}

/// Returns the event's sequence and value.
pub fn decode_event(bytes: &[u8], epoch: u64) -> Result<(u64, Event), Invalid> {
    let (kind, sequence, body) = open(bytes, epoch)?;
    let event = match kind {
        16 => {
            let revision = get(body, 0, 2) as u16;
            check((1..=REVISION).contains(&revision) && get(body, 6, 2) == 0)?;
            let profile = match (get(body, 2, 2), get(body, 4, 2)) {
                (1, 1) => Profile::Provider(Service::System),
                (1, 2) if revision >= 2 => Profile::Provider(Service::Battery),
                (1, 3) if revision >= 3 => Profile::Provider(Service::Volume),
                (1, 4) if revision >= 4 => Profile::Provider(Service::Network),
                (1, 6) if revision >= 5 => Profile::Provider(Service::Power),
                (2, 0) => Profile::Reader,
                _ => return Err(Invalid),
            };
            Event::Negotiated { revision, profile }
        }
        17 => {
            check(get(body, 0, 8) == 1)?;
            Event::Refused
        }
        18 => {
            let (submission, kind) = (get(body, 0, 8), get(body, 8, 8));
            check(submission != 0 && (NEGOTIATE..=POWER_ACTION).contains(&kind))?;
            Event::Submitted {
                submission,
                candidate_kind: kind as u16,
            }
        }
        19 => {
            let (generation, qid_path) = (get(body, 8, 8), get(body, 16, 8));
            check(generation != 0 && qid_path != 0)?;
            let service = match get(body, 0, 8) {
                SYSTEM => Service::System,
                BATTERY => Service::Battery,
                VOLUME => Service::Volume,
                NETWORK => Service::Network,
                SESSION => Service::Session,
                POWER => Service::Power,
                THEME => Service::Theme,
                SETTINGS => Service::Settings,
                _ => return Err(Invalid),
            };
            Event::ObjectPublished {
                service,
                generation,
                qid_path,
            }
        }
        32 => {
            let (generation, active) = (get(body, 0, 8), get(body, 8, 8));
            check(generation != 0 && active <= 1)?;
            Event::Demand {
                generation,
                active: active == 1,
            }
        }
        20 | 33 | 34 => {
            let id = get(body, 0, 8);
            check(id != 0)?;
            match kind {
                20 => Event::ActionResult {
                    submission: id,
                    outcome: volume::outcome(body)?,
                },
                33 => Event::Perform {
                    id,
                    action: volume::action(body)?,
                },
                _ => Event::PerformPower {
                    id,
                    action: power::power_action(body)?,
                },
            }
        }
        _ => return Err(Invalid),
    };
    Ok((sequence, event))
}

fn candidate<const N: usize>(epoch: u64, submission: u64, kind: u64) -> Result<[u8; N], Invalid> {
    check(epoch != 0 && submission != 0)?;
    let mut bytes = [0; N];
    put(&mut bytes, 0, 4, N as u64);
    put(&mut bytes, 4, 2, 1);
    put(&mut bytes, 6, 2, kind);
    put(&mut bytes, 8, 8, epoch);
    put(&mut bytes, 16, 8, submission);
    Ok(bytes)
}

/// Offers every revision up to [`REVISION`].
pub fn encode_negotiate(epoch: u64, submission: u64) -> Result<[u8; 40], Invalid> {
    let mut bytes = candidate(epoch, submission, NEGOTIATE)?;
    put(&mut bytes, HEADER, 2, 1);
    put(&mut bytes, HEADER + 2, 2, REVISION.into());
    Ok(bytes)
}

/// Writes the state, and returns the facts that must follow it.
fn put_state<T>(body: &mut [u8], state: State<T>) -> Option<T> {
    let (value, facts) = match state {
        State::Available(facts) => (1, Some(facts)),
        State::Waiting => (2, None),
        State::Unsupported => (3, None),
    };
    put(body, 8, 2, value);
    facts
}

/// `demand` is the generation of the active demand that `state` answers.
pub fn encode_battery_snapshot(
    epoch: u64,
    submission: u64,
    demand: u64,
    state: State<BatteryFacts>,
) -> Result<[u8; 64], Invalid> {
    check(demand != 0)?;
    let mut bytes = candidate(epoch, submission, BATTERY_SNAPSHOT)?;
    let body = &mut bytes[HEADER..];
    put(body, 0, 8, demand);
    let Some(facts) = put_state(body, state) else {
        return Ok(bytes);
    };
    facts.check()?;
    let mut present = 0;
    for (bit, at, width, value) in [
        (CHARGE, 10, 2, facts.charge_permille.map(u64::from)),
        (FLOW, 12, 2, facts.flow.map(|flow| flow as u64)),
        (EXTERNAL_POWER, 14, 2, facts.external_power.map(u64::from)),
        (TIME_LEFT, 20, 4, facts.time_left_seconds.map(u64::from)),
    ] {
        if let Some(value) = value {
            present |= bit;
            put(body, at, width, value);
        }
    }
    put(body, 16, 4, present);
    Ok(bytes)
}

/// `demand` is the generation of the active demand that `state` answers.
pub fn encode_snapshot(
    epoch: u64,
    submission: u64,
    demand: u64,
    state: State,
) -> Result<[u8; 88], Invalid> {
    check(demand != 0)?;
    let mut bytes = candidate(epoch, submission, SNAPSHOT)?;
    let body = &mut bytes[HEADER..];
    put(body, 0, 8, demand);
    let Some(facts) = put_state(body, state) else {
        return Ok(bytes);
    };
    facts.check()?;
    let mut present = 0;
    if let Some(busy) = facts.cpu_busy_permille {
        present |= CPU_BUSY;
        put(body, 10, 2, busy.into());
    }
    if let Some(count) = facts.logical_cpus {
        present |= LOGICAL_CPUS;
        put(body, 12, 2, count.into());
    }
    for (bit, at, usage) in [(MEMORY, 24, facts.memory), (SWAP, 40, facts.swap)] {
        if let Some(usage) = usage {
            present |= bit;
            put(body, at, 8, usage.total_bytes);
            put(body, at + 8, 8, usage.used_bytes);
        }
    }
    put(body, 16, 4, present);
    Ok(bytes)
}

/// The control that transfers custody of one assembled candidate.
pub fn encode_submit(epoch: u64, submission: u64, length: u32) -> Result<[u8; 24], Invalid> {
    check(epoch != 0 && submission != 0 && (40..=MAX_RECORD_BYTES as u32).contains(&length))?;
    let mut bytes = [0; 24];
    put(&mut bytes, 0, 8, epoch);
    put(&mut bytes, 8, 8, submission);
    put(&mut bytes, 16, 4, length.into());
    Ok(bytes)
}

/// Acknowledges every event up to and including `sequence`.
pub fn encode_ack(epoch: u64, sequence: u64) -> Result<[u8; 16], Invalid> {
    check(epoch != 0 && sequence != 0)?;
    let mut bytes = [0; 16];
    put(&mut bytes, 0, 8, epoch);
    put(&mut bytes, 8, 8, sequence);
    Ok(bytes)
}
