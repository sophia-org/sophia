//! How a native owner stops before another one takes its place.
//!
//! It is looked at once per turn, so the owner loop never waits for a picture.

use super::*;

/// A picture out for longer than this is late. Every usual refresh is far below.
const LATE: Duration = Duration::from_millis(500);

/// What the owner does this turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveNativeLeave {
    /// It still draws, because an earlier picture of some monitor is late.
    Serving,
    /// It submits nothing more and waits for what it submitted.
    Stopping,
    /// Only pictures of silent monitors are out, if any.
    Left,
}

/// Since when the owner is asked to leave, and since when it draws no more.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct NativeLeaving {
    asked: Option<Instant>,
    stopped: Option<Instant>,
    /// The stop cannot be taken back.
    given_up: bool,
}

impl NativeLeaving {
    pub(super) const fn stopped(&self) -> bool {
        self.stopped.is_some()
    }

    /// Whether the owner stops now. A late picture is waited for while the
    /// other monitors go on, but not one that is overdue already. The second
    /// limit ends it where monitors are late in turn.
    pub(super) fn stop(&mut self, now: Instant, waiting: &[Duration]) -> bool {
        let asked = *self.asked.get_or_insert(now);
        let late = waiting
            .iter()
            .any(|age| (LATE..LIVE_PRODUCTION_PAGE_FLIP_HARD_STALL).contains(age));
        if !late || now.duration_since(asked) >= LIVE_PRODUCTION_PAGE_FLIP_HARD_STALL {
            self.stopped.get_or_insert(now);
        }
        self.stopped()
    }

    /// Stops the owner for good, whatever is late: its topology is given up.
    pub(super) fn give_up(&mut self, now: Instant) {
        self.asked.get_or_insert(now);
        self.stopped.get_or_insert(now);
        self.given_up = true;
    }

    /// No other owner takes over after all.
    pub(super) fn stay(&mut self) {
        if !self.given_up {
            *self = Self::default();
        }
    }

    /// Whether nothing is left to wait for after the stop. `unsettled` is what
    /// else the owner has out. Nothing is submitted after the stop, so every
    /// picture is overdue once that is as long ago.
    pub(super) fn left(&self, now: Instant, waiting: &[Duration], unsettled: bool) -> bool {
        let Some(stopped) = self.stopped else {
            return false;
        };
        let silent = waiting
            .iter()
            .all(|age| *age >= LIVE_PRODUCTION_PAGE_FLIP_HARD_STALL);
        (silent && !unsettled)
            || now.duration_since(stopped) >= LIVE_PRODUCTION_PAGE_FLIP_HARD_STALL
    }
}

impl LiveProductionNativeScanout {
    /// The age of every picture the kernel has not reported.
    pub(crate) fn unreported_ages(&self) -> Vec<Duration> {
        (0..self.heads.len())
            .filter(|index| self.head_is_unreported(*index))
            .map(|index| {
                self.heads[index]
                    .submitted_at
                    .map_or(Duration::ZERO, |submitted| submitted.elapsed())
            })
            .collect()
    }

    /// Stops drawing for another owner to take over, or says that a late
    /// picture is still waited for.
    pub fn stop_for_replacement(&mut self) -> bool {
        let waiting = self.unreported_ages();
        self.leaving.stop(Instant::now(), &waiting)
    }

    /// No other owner takes over after all. An owner whose topology is given up
    /// stays stopped.
    pub fn stay(&mut self) {
        self.leaving.stay();
    }

    pub(crate) fn has_left(&self, runtime_in_flight: bool) -> bool {
        let waiting = self.unreported_ages();
        let unsettled = self.any_head_cleanup_pending()
            || self.heads.iter().any(|head| head.cursor_flight.is_some())
            || (runtime_in_flight && waiting.is_empty());
        self.leaving.left(Instant::now(), &waiting, unsettled)
    }
}
