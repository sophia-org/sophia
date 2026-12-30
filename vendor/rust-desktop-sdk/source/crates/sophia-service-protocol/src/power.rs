//! The `session` and `power` services of revision 5. They share one layout.
use crate::{
    HEADER, Invalid, POWER, POWER_ACTION, POWER_SNAPSHOT, SESSION, SESSION_ACTION, State,
    candidate, check, get, open, put, put_state, state,
};

pub(crate) const BODY: usize = 32;

/// What `session` could start now. An available service may have nothing to
/// start. `true` is no promise: it can still be refused.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SessionFacts {
    pub can_lock: bool,
    pub can_log_out: bool,
}

/// The same for `power`, without a password.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PowerFacts {
    pub can_restart: bool,
    pub can_shut_down: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionAction {
    Lock = 1,
    LogOut = 2,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerAction {
    Restart = 1,
    ShutDown = 2,
}

/// The current object of `session` or `power`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Choices<T> {
    pub generation: u64,
    /// An action must name this. It changes whenever a choice does.
    pub target_generation: u64,
    pub state: State<T>,
}

fn choices<T>(
    bytes: &[u8],
    epoch: u64,
    want: u64,
    facts: impl FnOnce(bool, bool) -> T,
) -> Result<Choices<T>, Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(kind == want)?;
    let (generation, target_generation) = (get(body, 0, 8), get(body, 24, 8));
    let bits = get(body, 16, 4);
    check(generation != 0 && target_generation != 0 && bits <= 3)?;
    check(get(body, 10, 6) == 0 && get(body, 20, 4) == 0)?;
    Ok(Choices {
        generation,
        target_generation,
        state: state(body, facts(bits & 1 != 0, bits & 2 != 0), |_| Ok(()))?,
    })
}

pub fn decode_session(bytes: &[u8], epoch: u64) -> Result<Choices<SessionFacts>, Invalid> {
    choices(bytes, epoch, SESSION, |can_lock, can_log_out| {
        SessionFacts {
            can_lock,
            can_log_out,
        }
    })
}

pub fn decode_power(bytes: &[u8], epoch: u64) -> Result<Choices<PowerFacts>, Invalid> {
    choices(bytes, epoch, POWER, |can_restart, can_shut_down| {
        PowerFacts {
            can_restart,
            can_shut_down,
        }
    })
}

/// The action in a `PerformPower`. The reserved bytes are read with it.
pub(crate) fn power_action(body: &[u8]) -> Result<PowerAction, Invalid> {
    match get(body, 8, 8) {
        1 => Ok(PowerAction::Restart),
        2 => Ok(PowerAction::ShutDown),
        _ => Err(Invalid),
    }
}

/// `demand` is the generation of the active demand that `state` answers.
pub fn encode_power_snapshot(
    epoch: u64,
    submission: u64,
    demand: u64,
    state: State<PowerFacts>,
) -> Result<[u8; HEADER + BODY], Invalid> {
    check(demand != 0)?;
    let mut bytes = candidate(epoch, submission, POWER_SNAPSHOT)?;
    let body = &mut bytes[HEADER..];
    put(body, 0, 8, demand);
    if let Some(facts) = put_state(body, state) {
        let bits = u64::from(facts.can_restart) | u64::from(facts.can_shut_down) << 1;
        put(body, 16, 4, bits);
    }
    Ok(bytes)
}

fn start(
    epoch: u64,
    submission: u64,
    target: u64,
    kind: u64,
    action: u64,
) -> Result<[u8; 48], Invalid> {
    check(target != 0)?;
    let mut bytes = candidate(epoch, submission, kind)?;
    put(&mut bytes, HEADER, 8, target);
    put(&mut bytes, HEADER + 8, 2, action);
    Ok(bytes)
}

/// `target` is the target generation of the object that the user was shown.
pub fn encode_session_action(
    epoch: u64,
    submission: u64,
    target: u64,
    action: SessionAction,
) -> Result<[u8; 48], Invalid> {
    start(epoch, submission, target, SESSION_ACTION, action as u64)
}

/// `target` is the target generation of the object that the user was shown.
pub fn encode_power_action(
    epoch: u64,
    submission: u64,
    target: u64,
    action: PowerAction,
) -> Result<[u8; 48], Invalid> {
    start(epoch, submission, target, POWER_ACTION, action as u64)
}
