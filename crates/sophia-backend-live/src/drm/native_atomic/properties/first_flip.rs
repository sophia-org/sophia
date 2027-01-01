//! Repeats a busy first flip of a screen that borrows its renderer (t552).

use crate::prelude::*;
use std::time::{Duration, Instant};

/// All repeats together, from the first refusal.
const LIMIT: Duration = Duration::from_millis(128);
const PAUSES_MSEC: [u64; 7] = [1, 2, 4, 8, 16, 32, 48];

/// How a first flip went that the driver called busy at least once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BusyFirstFlip {
    pub retries: u8,
    pub waited: Duration,
    pub end: BusyFirstFlipEnd,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BusyFirstFlipEnd {
    Accepted,
    /// Busy until the limit.
    StillBusy,
    /// Some other error, which is not this module's to answer.
    Failed,
}

/// Some drivers finish the blocking modeset while they still hold its event,
/// and refuse the first nonblocking flip. Every attempt is a new commit, and
/// an accepted one is never repeated. Any other error ends the repeats.
pub(crate) fn flip_while_busy<T>(
    mut submit: impl FnMut() -> io::Result<T>,
    mut now: impl FnMut() -> Instant,
    mut pause: impl FnMut(Duration),
) -> (io::Result<T>, Option<BusyFirstFlip>) {
    let mut result = submit();
    if !is_busy(&result) {
        return (result, None);
    }
    let start = now();
    let mut retries = 0;
    for wait in PAUSES_MSEC.map(Duration::from_millis) {
        if now().saturating_duration_since(start) + wait >= LIMIT {
            break;
        }
        pause(wait);
        // The pause may have lasted longer than asked.
        if now().saturating_duration_since(start) >= LIMIT {
            break;
        }
        retries += 1;
        result = submit();
        if !is_busy(&result) {
            break;
        }
    }
    let end = match &result {
        Ok(_) => BusyFirstFlipEnd::Accepted,
        Err(_) if is_busy(&result) => BusyFirstFlipEnd::StillBusy,
        Err(_) => BusyFirstFlipEnd::Failed,
    };
    let waited = now().saturating_duration_since(start);
    (
        result,
        Some(BusyFirstFlip {
            retries,
            waited,
            end,
        }),
    )
}

fn is_busy<T>(result: &io::Result<T>) -> bool {
    result
        .as_ref()
        .is_err_and(|error| error.raw_os_error() == Some(rustix::io::Errno::BUSY.raw_os_error()))
}

#[path = "../../../../tests/support/first_flip_retry.rs"]
mod tests;
