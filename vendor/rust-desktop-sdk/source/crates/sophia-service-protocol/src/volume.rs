//! The `volume` service and its actions, from revision 3.
use super::{ACTION_OUTCOME, HEADER, open, put, put_state, state};
use super::{Invalid, State, VOLUME, VOLUME_ACTION, VOLUME_SNAPSHOT, candidate, check, fact, get};

/// The most devices in one direction.
pub const VOLUME_DEVICES: usize = 8;
pub const VOLUME_NAME_BYTES: usize = 48;
/// The least time between two accepted `volume` snapshots.
pub const VOLUME_INTERVAL_MS: u64 = 100;
/// How long a `volume` value may go without a replacement.
pub const VOLUME_SILENCE_MS: u64 = 30_000;
/// The longest a `volume` provider may wait before it submits again.
pub const VOLUME_REFRESH_MS: u64 = 10_000;
/// How long a provider has to answer an action.
pub const ACTION_TIMEOUT_MS: u64 = 2000;

const ROW: usize = 8 + VOLUME_NAME_BYTES;
const ROWS: usize = 48;
pub(super) const BODY: usize = ROWS + 2 * VOLUME_DEVICES * ROW;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Output = 1,
    Input = 2,
}

/// A device that the host can make its default. Its identifier is good for one
/// direction, while the same provider stays connected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    pub id: u32,
    /// 1 to 48 bytes without control characters. It can name a person.
    pub name: String,
}

/// The default device of one direction, and those that could replace it.
/// `None` is a fact the host does not have. Never show it as zero.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Endpoint {
    pub default: Option<u32>,
    /// Position of the host's own control, in thousandths. Not decibels.
    pub level_permille: Option<u16>,
    /// What the host reports. It does not prove that a microphone is off.
    pub muted: Option<bool>,
    pub can_set_level: bool,
    pub can_set_mute: bool,
    pub can_set_default: bool,
    pub devices: Vec<Device>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VolumeFacts {
    /// One default serves both directions, so a choice changes both.
    pub linked: bool,
    pub output: Endpoint,
    pub input: Endpoint,
}

impl Endpoint {
    fn check(&self) -> Result<(), Invalid> {
        let listed = |id| self.devices.iter().filter(|device| device.id == id).count();
        check(
            self.devices.len() <= VOLUME_DEVICES
                && self.devices.iter().all(|device| {
                    device.id != 0
                        && listed(device.id) == 1
                        && (1..=VOLUME_NAME_BYTES).contains(&device.name.len())
                        && !device.name.chars().any(char::is_control)
                })
                && self.default.is_none_or(|id| listed(id) == 1)
                && self.level_permille.is_none_or(|level| level <= 1000)
                // A level or mute is that of the default device.
                && (self.default.is_some()
                    || (self.level_permille.is_none() && self.muted.is_none()))
                && (!self.can_set_level || self.level_permille.is_some())
                && (!self.can_set_mute || self.muted.is_some())
                && (!self.can_set_default || !self.devices.is_empty()),
        )
    }
}

impl VolumeFacts {
    fn check(&self) -> Result<(), Invalid> {
        self.output.check()?;
        self.input.check()?;
        let differ = self.output.default.is_some()
            && self.input.default.is_some()
            && self.output.default != self.input.default;
        check(
            (!self.output.devices.is_empty() || !self.input.devices.is_empty())
                && (!self.linked || !differ),
        )
    }
}

/// States a final value. The contract has no toggle or step.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    /// In thousandths, up to 1000.
    Level(u16),
    Mute(bool),
    /// Makes the named device the default.
    Default,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Action {
    pub direction: Direction,
    pub device: u32,
    pub change: Change,
}

/// How an action ended. It never says what the state now is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionOutcome {
    /// The host accepted the request.
    Done = 1,
    /// Nothing was attempted.
    Refused = 2,
    /// The host reported an error.
    Failed = 3,
    /// No answer came, and the change may have happened. Do not repeat it.
    /// Only Session reports this.
    Unknown = 4,
}

fn flag(value: u64) -> Result<bool, Invalid> {
    check(value <= 1)?;
    Ok(value == 1)
}

fn zero(bytes: &[u8]) -> Result<(), Invalid> {
    check(bytes.iter().all(|byte| *byte == 0))
}

fn endpoint(body: &[u8], index: usize) -> Result<Endpoint, Invalid> {
    let can = get(body, 20, 4) >> (3 * index);
    let bit = |number: usize| 1u64 << (3 * index + number);
    let count = get(body, 12 + 2 * index, 2) as usize;
    check(count <= VOLUME_DEVICES)?;
    let rows = &body[ROWS + index * VOLUME_DEVICES * ROW..][..VOLUME_DEVICES * ROW];
    let (used, unused) = rows.split_at(count * ROW);
    zero(unused)?;
    let mut devices = Vec::with_capacity(count);
    for at in (0..used.len()).step_by(ROW) {
        let row = &used[at..at + ROW];
        let length = get(row, 4, 2) as usize;
        check(length <= VOLUME_NAME_BYTES && get(row, 6, 2) == 0)?;
        zero(&row[8 + length..])?;
        devices.push(Device {
            id: get(row, 0, 4) as u32,
            name: std::str::from_utf8(&row[8..8 + length])
                .map_err(|_| Invalid)?
                .to_owned(),
        });
    }
    Ok(Endpoint {
        default: fact(body, bit(2), 40 + 4 * index, 4)?.map(|id| id as u32),
        level_permille: fact(body, bit(0), 32 + 4 * index, 2)?.map(|level| level as u16),
        muted: fact(body, bit(1), 34 + 4 * index, 2)?
            .map(flag)
            .transpose()?,
        can_set_level: can & 1 != 0,
        can_set_mute: can & 2 != 0,
        can_set_default: can & 4 != 0,
        devices,
    })
}

/// A current `volume` object.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Volume {
    pub generation: u64,
    /// An action must name this. It changes with the devices, a default or the
    /// provider, but not with a level.
    pub target_generation: u64,
    pub state: State<VolumeFacts>,
}

pub fn decode_volume(bytes: &[u8], epoch: u64) -> Result<Volume, Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(kind == VOLUME)?;
    let (generation, target_generation) = (get(body, 0, 8), get(body, 24, 8));
    check(generation != 0 && target_generation != 0)?;
    check(get(body, 16, 4) <= 63 && get(body, 20, 4) <= 63)?;
    let facts = VolumeFacts {
        linked: flag(get(body, 10, 2))?,
        output: endpoint(body, 0)?,
        input: endpoint(body, 1)?,
    };
    let empty = facts == VolumeFacts::default();
    let state = state(body, facts, VolumeFacts::check)?;
    check(empty || matches!(state, State::Available(_)))?;
    Ok(Volume {
        generation,
        target_generation,
        state,
    })
}

/// `demand` is the generation of the active demand that `state` answers.
pub fn encode_volume_snapshot(
    epoch: u64,
    submission: u64,
    demand: u64,
    state: &State<VolumeFacts>,
) -> Result<[u8; HEADER + BODY], Invalid> {
    check(demand != 0)?;
    let mut bytes = candidate(epoch, submission, VOLUME_SNAPSHOT)?;
    let body = &mut bytes[HEADER..];
    put(body, 0, 8, demand);
    let Some(facts) = put_state(body, state.as_ref()) else {
        return Ok(bytes);
    };
    facts.check()?;
    put(body, 10, 2, facts.linked.into());
    let (mut present, mut can) = (0, 0);
    for (index, end) in [&facts.output, &facts.input].into_iter().enumerate() {
        let known = [
            (32, 2, end.level_permille.map(u64::from)),
            (34, 2, end.muted.map(u64::from)),
            (40, 4, end.default.map(u64::from)),
        ];
        let allowed = [end.can_set_level, end.can_set_mute, end.can_set_default];
        for (number, ((at, width, value), allowed)) in known.into_iter().zip(allowed).enumerate() {
            let bit = 1 << (3 * index + number);
            if let Some(value) = value {
                present |= bit;
                put(body, at + 4 * index, width, value);
            }
            if allowed {
                can |= bit;
            }
        }
        put(body, 12 + 2 * index, 2, end.devices.len() as u64);
        for (row, device) in end.devices.iter().enumerate() {
            let at = ROWS + (index * VOLUME_DEVICES + row) * ROW;
            put(body, at, 4, device.id.into());
            put(body, at + 4, 2, device.name.len() as u64);
            body[at + 8..][..device.name.len()].copy_from_slice(device.name.as_bytes());
        }
    }
    put(body, 16, 4, present);
    put(body, 20, 4, can);
    Ok(bytes)
}

/// `target` is the target generation of the object that the client showed.
pub fn encode_volume_action(
    epoch: u64,
    submission: u64,
    target: u64,
    action: Action,
) -> Result<[u8; 56], Invalid> {
    let (kind, value) = match action.change {
        Change::Level(level) => (1, level),
        Change::Mute(muted) => (2, muted.into()),
        Change::Default => (3, 0),
    };
    check(target != 0 && action.device != 0 && value <= 1000)?;
    let mut bytes = candidate(epoch, submission, VOLUME_ACTION)?;
    let body = &mut bytes[HEADER..];
    put(body, 0, 8, target);
    put(body, 8, 2, kind);
    put(body, 10, 2, action.direction as u64);
    put(body, 12, 4, action.device.into());
    put(body, 16, 2, value.into());
    Ok(bytes)
}

/// Answers one `Perform`. `Unknown` is not a provider's to report.
pub fn encode_action_outcome(
    epoch: u64,
    submission: u64,
    action: u64,
    outcome: ActionOutcome,
) -> Result<[u8; 48], Invalid> {
    check(action != 0 && outcome != ActionOutcome::Unknown)?;
    let mut bytes = candidate(epoch, submission, ACTION_OUTCOME)?;
    put(&mut bytes, HEADER, 8, action);
    put(&mut bytes, HEADER + 8, 2, outcome as u64);
    Ok(bytes)
}

pub(super) fn action(body: &[u8]) -> Result<Action, Invalid> {
    let (device, value) = (get(body, 12, 4) as u32, get(body, 16, 2));
    check(device != 0)?;
    zero(&body[18..])?;
    Ok(Action {
        direction: match get(body, 10, 2) {
            1 => Direction::Output,
            2 => Direction::Input,
            _ => return Err(Invalid),
        },
        device,
        change: match (get(body, 8, 2), value) {
            (1, 0..=1000) => Change::Level(value as u16),
            (2, 0..=1) => Change::Mute(value == 1),
            (3, 0) => Change::Default,
            _ => return Err(Invalid),
        },
    })
}

pub(super) fn outcome(body: &[u8]) -> Result<ActionOutcome, Invalid> {
    match get(body, 8, 8) {
        1 => Ok(ActionOutcome::Done),
        2 => Ok(ActionOutcome::Refused),
        3 => Ok(ActionOutcome::Failed),
        4 => Ok(ActionOutcome::Unknown),
        _ => Err(Invalid),
    }
}
