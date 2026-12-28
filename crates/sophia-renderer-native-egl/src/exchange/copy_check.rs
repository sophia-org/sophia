//! Values come from the worker's one retained sheet and private targets.
use super::{Observation, Uncertain};
use rustix::event::PollFlags;

pub(crate) fn writable(flags: PollFlags) -> Result<bool, Uncertain> {
    if !(flags - (PollFlags::IN | PollFlags::OUT)).is_empty() {
        return Err(Uncertain);
    }
    Ok(flags.contains(PollFlags::OUT))
}

pub(crate) fn completed(status: Option<khronos_egl::Int>) -> Observation {
    match status {
        Some(khronos_egl::CONDITION_SATISFIED) => Observation::Complete,
        Some(khronos_egl::TIMEOUT_EXPIRED) => Observation::Pending,
        _ => Observation::Failed,
    }
}

pub(crate) fn funded(
    source: u64,
    target: u64,
    total: u64,
    guard: &impl super::Reservation,
) -> bool {
    guard.bytes() == total
        && ceiling(0, source, total) == Some(source)
        && ceiling(0, target, total).is_some()
}

pub(crate) fn ceiling(bytes: u64, reserved: u64, total: u64) -> Option<u64> {
    if reserved == 0 || reserved > 4194304 || total > 12582912 {
        return None;
    }
    let bound = bytes.checked_add(reserved)?.min(total);
    (bound > bytes).then_some(bound)
}

#[cfg(test)]
#[path = "../../tests/support/exchange_copy_check.rs"]
mod tests;
