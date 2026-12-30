//! The `battery` service of revision 2: charge, flow and external power.
use super::{ServiceState, get, get_fact, get_state, invalid, put, put_state, require};
use crate::BinaryCodecError;

const CHARGE: u64 = 1;
const FLOW: u64 = 1 << 1;
const EXTERNAL_POWER: u64 = 1 << 2;
const TIME_LEFT: u64 = 1 << 3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum BatteryFlow {
    Discharging = 1,
    Charging = 2,
    Full = 3,
    /// On external power, but neither charging nor full.
    Holding = 4,
}

/// All batteries that power the host, as one. `None` is a fact the provider
/// could not measure, never zero.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BatteryFacts {
    /// Energy left out of the current full capacity, in thousandths.
    pub charge_permille: Option<u16>,
    pub flow: Option<BatteryFlow>,
    pub external_power: Option<bool>,
    /// The host's estimate until empty while discharging, or until full while
    /// charging.
    pub time_left_seconds: Option<u32>,
}

impl BatteryFacts {
    fn validate(self) -> Result<(), BinaryCodecError> {
        let moving = matches!(
            self.flow,
            Some(BatteryFlow::Discharging | BatteryFlow::Charging)
        );
        require(
            self != Self::default()
                && self.charge_permille.is_none_or(|charge| charge <= 1000)
                && (moving || self.time_left_seconds.is_none()),
        )
    }
}

pub(super) fn put_battery(
    body: &mut [u8],
    state: ServiceState<BatteryFacts>,
) -> Result<(), BinaryCodecError> {
    let Some(facts) = put_state(body, state) else {
        return Ok(());
    };
    facts.validate()?;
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
    Ok(())
}

pub(super) fn get_battery(body: &[u8]) -> Result<ServiceState<BatteryFacts>, BinaryCodecError> {
    let present = get(body, 16, 4);
    require(present <= (CHARGE | FLOW | EXTERNAL_POWER | TIME_LEFT) && get(body, 24, 8) == 0)?;
    let charge = get_fact(body, CHARGE, 10, 2)? as u16;
    let flow = match get_fact(body, FLOW, 12, 2)? {
        0 => {
            require(present & FLOW == 0)?;
            None
        }
        1 => Some(BatteryFlow::Discharging),
        2 => Some(BatteryFlow::Charging),
        3 => Some(BatteryFlow::Full),
        4 => Some(BatteryFlow::Holding),
        _ => return Err(invalid()),
    };
    let external = get_fact(body, EXTERNAL_POWER, 14, 2)?;
    require(external <= 1)?;
    let time = get_fact(body, TIME_LEFT, 20, 4)? as u32;
    let facts = BatteryFacts {
        charge_permille: (present & CHARGE != 0).then_some(charge),
        flow,
        external_power: (present & EXTERNAL_POWER != 0).then_some(external == 1),
        time_left_seconds: (present & TIME_LEFT != 0).then_some(time),
    };
    get_state(body, facts, |facts| facts.validate())
}
