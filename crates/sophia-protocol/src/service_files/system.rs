//! The `system` service.
use super::{ServiceState, get, get_fact, get_state, put, put_state, require};
use crate::BinaryCodecError;

const CPU_BUSY: u64 = 1;
const LOGICAL_CPUS: u64 = 1 << 1;
const MEMORY: u64 = 1 << 2;
const SWAP: u64 = 1 << 3;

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

pub(super) fn put_system(
    body: &mut [u8],
    state: ServiceState<SystemFacts>,
) -> Result<(), BinaryCodecError> {
    let Some(facts) = put_state(body, state) else {
        return Ok(());
    };
    facts.validate()?;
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

pub(super) fn get_system(body: &[u8]) -> Result<ServiceState<SystemFacts>, BinaryCodecError> {
    let present = get(body, 16, 4);
    require(
        present <= (CPU_BUSY | LOGICAL_CPUS | MEMORY | SWAP)
            && get(body, 14, 2) == 0
            && get(body, 20, 4) == 0,
    )?;
    let usage = |bit, at| {
        let usage = ServiceUsage {
            total_bytes: get_fact(body, bit, at, 8)?,
            used_bytes: get_fact(body, bit, at + 8, 8)?,
        };
        Ok::<_, BinaryCodecError>((present & bit != 0).then_some(usage))
    };
    let busy = get_fact(body, CPU_BUSY, 10, 2)? as u16;
    let count = get_fact(body, LOGICAL_CPUS, 12, 2)? as u16;
    let facts = SystemFacts {
        cpu_busy_permille: (present & CPU_BUSY != 0).then_some(busy),
        logical_cpus: (present & LOGICAL_CPUS != 0).then_some(count),
        memory: usage(MEMORY, 24)?,
        swap: usage(SWAP, 40)?,
    };
    get_state(body, facts, |facts| facts.validate())
}
