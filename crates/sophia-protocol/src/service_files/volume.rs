//! The `volume` service of revision 3: its facts, and the actions that change
//! the host. No value here belongs to one host's sound system.
use super::{ServiceState, get, get_fact, get_state, invalid, put, put_state, require};
use crate::BinaryCodecError;

pub const VOLUME_DEVICES: usize = 8;
pub const VOLUME_NAME_BYTES: usize = 48;
const DEVICE_BYTES: usize = 8 + VOLUME_NAME_BYTES;
const DEVICES_AT: usize = 48;
pub(super) const VOLUME_BODY_BYTES: usize = DEVICES_AT + 2 * VOLUME_DEVICES * DEVICE_BYTES;

const LEVEL: u64 = 1;
const MUTED: u64 = 1 << 1;
const DEFAULT: u64 = 1 << 2;
/// The input's bits follow the output's three.
const INPUT_SHIFT: usize = 3;
const EVERY_BIT: u64 = 0x3f;

/// A device's name: 1 to 48 bytes of UTF-8 without control characters.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct VolumeName {
    length: usize,
    bytes: [u8; VOLUME_NAME_BYTES],
}

impl VolumeName {
    pub fn new(name: &str) -> Result<Self, BinaryCodecError> {
        require(
            (1..=VOLUME_NAME_BYTES).contains(&name.len()) && !name.chars().any(char::is_control),
        )?;
        let mut bytes = [0; VOLUME_NAME_BYTES];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        Ok(Self {
            length: name.len(),
            bytes,
        })
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}

impl std::fmt::Debug for VolumeName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(formatter)
    }
}

/// A device that the host can make its default. The identifier belongs to one
/// direction of one provider connection and is never reused there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VolumeDevice {
    pub id: u32,
    pub name: VolumeName,
}

/// The default device of one direction, and those that could replace it.
/// `None` is a fact the host does not have, never zero.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VolumeEndpoint {
    pub default_device: Option<u32>,
    /// Position of the host's own control, in thousandths. Not decibels.
    pub level_permille: Option<u16>,
    /// What the host reports. It does not prove that a microphone is off.
    pub muted: Option<bool>,
    pub can_set_level: bool,
    pub can_set_muted: bool,
    pub can_set_default: bool,
    /// Devices come first, then `None`.
    pub devices: [Option<VolumeDevice>; VOLUME_DEVICES],
}

impl VolumeEndpoint {
    fn validate(&self) -> Result<(), BinaryCodecError> {
        let known = || self.devices.iter().flatten();
        let unique = self.devices.iter().enumerate().all(|(at, device)| {
            device.is_none_or(|device| {
                device.id != 0
                    && self.devices[..at]
                        .iter()
                        .all(|earlier| earlier.is_some_and(|earlier| earlier.id != device.id))
            })
        });
        require(
            unique
                && self
                    .default_device
                    .is_none_or(|id| known().any(|device| device.id == id))
                && self.level_permille.is_none_or(|level| level <= 1000)
                && (self.default_device.is_some()
                    || self.level_permille.is_none() && self.muted.is_none())
                && (self.level_permille.is_some() || !self.can_set_level)
                && (self.muted.is_some() || !self.can_set_muted)
                && (known().next().is_some() || !self.can_set_default),
        )
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VolumeFacts {
    /// The host has one default for both directions, so a choice changes both.
    pub linked: bool,
    pub output: VolumeEndpoint,
    pub input: VolumeEndpoint,
}

impl VolumeFacts {
    fn validate(&self) -> Result<(), BinaryCodecError> {
        self.output.validate()?;
        self.input.validate()?;
        let agree = match (self.output.default_device, self.input.default_device) {
            (Some(output), Some(input)) => output == input,
            _ => true,
        };
        require(
            (self.output.devices[0].is_some() || self.input.devices[0].is_some())
                && (agree || !self.linked),
        )
    }
}

pub(super) fn put_volume(
    body: &mut [u8],
    state: ServiceState<VolumeFacts>,
) -> Result<(), BinaryCodecError> {
    let Some(facts) = put_state(body, state) else {
        return Ok(());
    };
    facts.validate()?;
    put(body, 10, 2, u64::from(facts.linked));
    let (mut present, mut can) = (0, 0);
    for (index, endpoint) in [facts.output, facts.input].iter().enumerate() {
        let shift = index * INPUT_SHIFT;
        for (bit, at, width, value) in [
            (
                LEVEL,
                32 + index * 4,
                2,
                endpoint.level_permille.map(u64::from),
            ),
            (MUTED, 34 + index * 4, 2, endpoint.muted.map(u64::from)),
            (
                DEFAULT,
                40 + index * 4,
                4,
                endpoint.default_device.map(u64::from),
            ),
        ] {
            if let Some(value) = value {
                present |= bit << shift;
                put(body, at, width, value);
            }
        }
        for (bit, allowed) in [
            (LEVEL, endpoint.can_set_level),
            (MUTED, endpoint.can_set_muted),
            (DEFAULT, endpoint.can_set_default),
        ] {
            can |= if allowed { bit << shift } else { 0 };
        }
        let count = endpoint.devices.iter().flatten().count();
        put(body, 12 + index * 2, 2, count as u64);
        for (row, device) in endpoint.devices.iter().flatten().enumerate() {
            let at = DEVICES_AT + (index * VOLUME_DEVICES + row) * DEVICE_BYTES;
            put(body, at, 4, u64::from(device.id));
            put(body, at + 4, 2, device.name.length as u64);
            body[at + 8..at + DEVICE_BYTES].copy_from_slice(&device.name.bytes);
        }
    }
    put(body, 16, 4, present);
    put(body, 20, 4, can);
    Ok(())
}

fn get_device(row: &[u8]) -> Result<VolumeDevice, BinaryCodecError> {
    let length = get(row, 4, 2) as usize;
    require(length <= VOLUME_NAME_BYTES && get(row, 6, 2) == 0)?;
    let (name, rest) = row[8..].split_at(length);
    require(rest.iter().all(|byte| *byte == 0))?;
    Ok(VolumeDevice {
        id: get(row, 0, 4) as u32,
        name: VolumeName::new(std::str::from_utf8(name).map_err(|_| invalid())?)?,
    })
}

fn get_flag(value: u64) -> Result<bool, BinaryCodecError> {
    require(value <= 1)?;
    Ok(value == 1)
}

fn get_endpoint(body: &[u8], index: usize) -> Result<VolumeEndpoint, BinaryCodecError> {
    let shift = index * INPUT_SHIFT;
    let (present, can) = (get(body, 16, 4), get(body, 20, 4));
    let fact = |bit: u64, at, width| {
        let value = get_fact(body, bit << shift, at + index * 4, width)?;
        Ok::<_, BinaryCodecError>((present & bit << shift != 0).then_some(value))
    };
    let count = get(body, 12 + index * 2, 2) as usize;
    require(count <= VOLUME_DEVICES)?;
    let mut devices = [None; VOLUME_DEVICES];
    let start = DEVICES_AT + index * VOLUME_DEVICES * DEVICE_BYTES;
    let (rows, _) = body[start..].as_chunks::<DEVICE_BYTES>();
    for (at, (row, device)) in rows.iter().zip(&mut devices).enumerate() {
        if at < count {
            *device = Some(get_device(row)?);
        } else {
            require(row.iter().all(|byte| *byte == 0))?;
        }
    }
    Ok(VolumeEndpoint {
        default_device: fact(DEFAULT, 40, 4)?.map(|id| id as u32),
        level_permille: fact(LEVEL, 32, 2)?.map(|level| level as u16),
        muted: fact(MUTED, 34, 2)?.map(get_flag).transpose()?,
        can_set_level: can & LEVEL << shift != 0,
        can_set_muted: can & MUTED << shift != 0,
        can_set_default: can & DEFAULT << shift != 0,
        devices,
    })
}

pub(super) fn get_volume(body: &[u8]) -> Result<ServiceState<VolumeFacts>, BinaryCodecError> {
    require(get(body, 16, 4) <= EVERY_BIT && get(body, 20, 4) <= EVERY_BIT)?;
    let facts = VolumeFacts {
        linked: get_flag(get(body, 10, 2))?,
        output: get_endpoint(body, 0)?,
        input: get_endpoint(body, 1)?,
    };
    let state = get_state(body, facts, VolumeFacts::validate)?;
    require(matches!(state, ServiceState::Available(_)) || facts == VolumeFacts::default())?;
    Ok(state)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum VolumeDirection {
    Output = 1,
    Input = 2,
}

/// Each change states a final value. There is no toggle or step, because the
/// client may be showing an older state than the host has.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VolumeChange {
    Level(u16),
    Muted(bool),
    /// Make the named device the default.
    Default,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VolumeAction {
    pub direction: VolumeDirection,
    pub device: u32,
    pub change: VolumeChange,
}

/// How an action ended. It never says what the level now is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum ActionOutcome {
    /// The host accepted the request.
    Done = 1,
    /// Nothing was attempted.
    Refused = 2,
    /// The host reported an error.
    Failed = 3,
    /// No answer came. The change may or may not have happened. Do not repeat
    /// the action.
    Unknown = 4,
}

pub(super) fn put_action(body: &mut [u8], action: VolumeAction) -> Result<(), BinaryCodecError> {
    let (kind, value) = match action.change {
        VolumeChange::Level(level) => (1, u64::from(level)),
        VolumeChange::Muted(muted) => (2, u64::from(muted)),
        VolumeChange::Default => (3, 0),
    };
    require(action.device != 0 && value <= 1000)?;
    put(body, 8, 2, kind);
    put(body, 10, 2, action.direction as u64);
    put(body, 12, 4, u64::from(action.device));
    put(body, 16, 2, value);
    Ok(())
}

pub(super) fn get_action(body: &[u8]) -> Result<VolumeAction, BinaryCodecError> {
    let (device, value) = (get(body, 12, 4) as u32, get(body, 16, 2));
    require(device != 0 && get(body, 18, 6) == 0)?;
    Ok(VolumeAction {
        direction: match get(body, 10, 2) {
            1 => VolumeDirection::Output,
            2 => VolumeDirection::Input,
            _ => return Err(invalid()),
        },
        device,
        change: match (get(body, 8, 2), value) {
            (1, 0..=1000) => VolumeChange::Level(value as u16),
            (2, 0 | 1) => VolumeChange::Muted(value == 1),
            (3, 0) => VolumeChange::Default,
            _ => return Err(invalid()),
        },
    })
}

pub(super) fn get_outcome(body: &[u8]) -> Result<ActionOutcome, BinaryCodecError> {
    require(get(body, 10, 6) == 0)?;
    Ok(match get(body, 8, 2) {
        1 => ActionOutcome::Done,
        2 => ActionOutcome::Refused,
        3 => ActionOutcome::Failed,
        4 => ActionOutcome::Unknown,
        _ => return Err(invalid()),
    })
}
