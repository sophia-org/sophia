use std::time::{Duration, Instant};

const SHOW_BUDGET: Duration = Duration::from_secs(10);

enum Display {
    Waiting(Instant),
    Locked(Duration),
    Shown,
}

/// Session starts this clock on admission and moves the same budget into
/// the copy owner. Time spent waiting for the first allocation counts too.
pub struct Timing {
    display: Display,
    redraw: bool,
    late_streak: u8,
}

impl Timing {
    pub fn new(now: Instant) -> Self {
        Self {
            display: Display::Waiting(now + SHOW_BUDGET),
            redraw: false,
            late_streak: 0,
        }
    }

    pub fn lock(&mut self, now: Instant) {
        let remaining = match self.display {
            Display::Waiting(until) => until.saturating_duration_since(now),
            Display::Shown => SHOW_BUDGET,
            Display::Locked(_) => return,
        };
        self.display = Display::Locked(remaining);
        self.redraw = false;
    }

    pub fn unlock(&mut self, now: Instant) {
        if let Display::Locked(remaining) = self.display {
            self.display = Display::Waiting(now + remaining);
            self.redraw = true;
        }
    }

    /// The owner verifies that this exact picture belongs to the current unlocked epoch.
    pub(super) fn shown(&mut self, now: Instant) {
        if !self.redraw && self.deadline().is_some_and(|until| now < until) {
            self.display = Display::Shown;
        }
    }

    pub(super) fn late(&mut self) {
        self.late_streak = self.late_streak.saturating_add(1);
    }

    pub(super) fn timely(&mut self) {
        self.late_streak = 0;
    }

    pub fn expired(&self, now: Instant) -> Option<&'static str> {
        if self.late_streak >= 3 {
            return Some("late_copies");
        }
        match self.display {
            Display::Waiting(until) if now >= until => Some("first_shown"),
            Display::Locked(Duration::ZERO) => Some("first_shown"),
            _ => None,
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        match self.display {
            Display::Waiting(until) => Some(until),
            _ => None,
        }
    }

    /// Whether cover is pausing the first or next visible picture.
    pub fn locked(&self) -> bool {
        matches!(self.display, Display::Locked(_))
    }

    pub(super) fn needs_redraw(&self) -> bool {
        self.redraw
    }

    pub(super) fn request(&mut self) {
        if !self.locked() {
            self.redraw = true;
        }
    }

    pub(super) fn requested(&mut self) {
        self.redraw = false;
    }
}

#[cfg(test)]
#[path = "../../tests/support/panel_exchange_timing.rs"]
mod tests;
