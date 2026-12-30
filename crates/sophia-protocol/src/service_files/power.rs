//! The `session` and `power` services of revision 5: which actions could be
//! started now, and the actions themselves. A bit is no promise, and an action
//! that can lose work is Session's to confirm, never the client's.
use super::{ServiceState, get, get_state, invalid, put, put_state, require};
use crate::BinaryCodecError;

/// What Session itself could start now. No provider supplies this.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SessionFacts {
    pub can_lock: bool,
    pub can_log_out: bool,
}

/// What the host would allow this user now, without a password.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PowerFacts {
    pub can_restart: bool,
    pub can_shut_down: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum SessionAction {
    Lock = 1,
    LogOut = 2,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum PowerAction {
    Restart = 1,
    ShutDown = 2,
}

fn put_bits(body: &mut [u8], first: bool, second: bool) {
    put(body, 16, 4, u64::from(first) | u64::from(second) << 1);
}

fn get_bits(body: &[u8]) -> Result<(bool, bool), BinaryCodecError> {
    let bits = get(body, 16, 4);
    require(bits <= 3 && get(body, 10, 6) == 0 && get(body, 20, 4) == 0)?;
    Ok((bits & 1 != 0, bits & 2 != 0))
}

pub(super) fn put_session(body: &mut [u8], state: ServiceState<SessionFacts>) {
    if let Some(facts) = put_state(body, state) {
        put_bits(body, facts.can_lock, facts.can_log_out);
    }
}

pub(super) fn get_session(body: &[u8]) -> Result<ServiceState<SessionFacts>, BinaryCodecError> {
    let (can_lock, can_log_out) = get_bits(body)?;
    let facts = SessionFacts {
        can_lock,
        can_log_out,
    };
    get_state(body, facts, |_| Ok(()))
}

pub(super) fn put_power(body: &mut [u8], state: ServiceState<PowerFacts>) {
    if let Some(facts) = put_state(body, state) {
        put_bits(body, facts.can_restart, facts.can_shut_down);
    }
}

pub(super) fn get_power(body: &[u8]) -> Result<ServiceState<PowerFacts>, BinaryCodecError> {
    let (can_restart, can_shut_down) = get_bits(body)?;
    let facts = PowerFacts {
        can_restart,
        can_shut_down,
    };
    get_state(body, facts, |_| Ok(()))
}

pub(super) fn get_session_action(body: &[u8]) -> Result<SessionAction, BinaryCodecError> {
    // The reserved bytes after the action are read with it.
    match get(body, 8, 8) {
        1 => Ok(SessionAction::Lock),
        2 => Ok(SessionAction::LogOut),
        _ => Err(invalid()),
    }
}

pub(super) fn get_power_action(body: &[u8]) -> Result<PowerAction, BinaryCodecError> {
    match get(body, 8, 8) {
        1 => Ok(PowerAction::Restart),
        2 => Ok(PowerAction::ShutDown),
        _ => Err(invalid()),
    }
}
