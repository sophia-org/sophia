//! Which window has the keyboard after a session lock.
//!
//! The window manager goes on choosing a focus while the session is locked. A
//! window that was not shown when the lock began does not get the keyboard
//! from that choice: the window that had it keeps it, and otherwise nobody has
//! it until the person acts. The window manager is asked to follow, but the
//! rule does not need its answer.

use super::{LiveWmProposalSource, PresentedPointerFocus};
use sophia_protocol::SurfaceId;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// How long an unlock waits for the window manager to follow.
const RETURN_LIMIT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Phase {
    /// The window manager decides alone.
    #[default]
    Idle,
    Locked,
    /// Unlocked, and the person has pressed nothing yet.
    Open,
    /// The person has pressed a key or a button. Windows from now on are
    /// theirs, but those of the lock still wait to be chosen.
    Used,
}

#[derive(Debug, Default)]
pub(super) struct LockFocus {
    phase: Phase,
    /// The window that has the keyboard when the lock ends.
    kept: Option<SurfaceId>,
    /// Windows not shown when the lock began, or that asked to be shown since.
    new: BTreeSet<SurfaceId>,
    /// The new window that is the window manager's present choice, if it is.
    withheld: Option<SurfaceId>,
    /// The window manager's last choice, new or not.
    at: Option<SurfaceId>,
    return_by: Option<Instant>,
    /// Where the pointer rested at the unlock.
    rests: Option<PresentedPointerFocus>,
}

impl LockFocus {
    /// A lock begins. One that follows before the person acted keeps what the
    /// earlier one knew.
    pub(super) fn lock(
        &mut self,
        focused: Option<SurfaceId>,
        hidden: impl IntoIterator<Item = SurfaceId>,
    ) {
        if self.phase != Phase::Locked && self.withheld.is_none() {
            self.kept = focused;
            self.at = focused;
        }
        self.phase = Phase::Locked;
        self.new.extend(hidden);
        self.return_by = None;
        self.rests = None;
    }

    /// A window asked to be shown, or went away from the screen.
    pub(super) fn shown_anew(&mut self, surface: SurfaceId) {
        if matches!(self.phase, Phase::Locked | Phase::Open) {
            self.new.insert(surface);
        }
    }

    pub(super) fn removed(&mut self, surface: SurfaceId) {
        self.new.remove(&surface);
        self.kept = self.kept.filter(|kept| *kept != surface);
        self.withheld = self.withheld.filter(|held| *held != surface);
    }

    /// The window manager's answer to `source` focuses `surface`.
    pub(super) fn committed(&mut self, source: Option<LiveWmProposalSource>, surface: SurfaceId) {
        let by_person = matches!(
            source,
            Some(
                LiveWmProposalSource::Action(_)
                    | LiveWmProposalSource::Chord(_)
                    | LiveWmProposalSource::Focus(_)
                    | LiveWmProposalSource::PointerFocus
                    | LiveWmProposalSource::PointerGesture { .. }
            )
        );
        let moved = self.at.replace(surface) != Some(surface);
        // A click ends the rule itself; after the unlock this is the late
        // answer to what Session asked for.
        let asked = matches!(source, Some(LiveWmProposalSource::Focus(_)));
        match self.phase {
            // The person did this before the lock.
            Phase::Locked if by_person && !self.new.contains(&surface) => {
                self.kept = Some(surface);
            }
            Phase::Used if by_person && !asked && moved => self.end(),
            _ => {}
        }
    }

    pub(super) fn withholds(&self, surface: SurfaceId) -> bool {
        self.phase != Phase::Idle && self.new.contains(&surface)
    }

    /// Whether a client could still pass a key on to a window of the lock.
    pub(super) fn keeps_keys(&self) -> bool {
        matches!(self.phase, Phase::Open | Phase::Used) && !self.new.is_empty()
    }

    /// Whether the window manager's choice must not get the keyboard.
    pub(super) fn withhold(&mut self, surface: SurfaceId) -> bool {
        self.withheld = self.withholds(surface).then_some(surface);
        self.withheld.is_some()
    }

    /// The window the window manager is to focus before the lock ends, if it
    /// has another. `None` when there is nothing to ask for.
    pub(super) fn wanted(&self, focused: Option<SurfaceId>) -> Option<SurfaceId> {
        self.kept.filter(|kept| {
            !self.new.contains(kept) && (self.withheld.is_some() || focused != Some(*kept))
        })
    }

    pub(super) fn asked(&mut self, now: Instant) {
        self.return_by = Some(now + RETURN_LIMIT);
    }

    /// How long the owner may sleep before the unlock goes on without an answer.
    pub(super) fn wait(&self, now: Instant) -> Option<Duration> {
        self.return_by.map(|by| by.saturating_duration_since(now))
    }

    /// Whether the unlock has nothing more to wait for. The limit counts once:
    /// left in place it would wake the owner on every turn.
    pub(super) fn settled(&mut self, applied: Option<SurfaceId>, now: Instant) -> bool {
        let answered = self.withheld.is_none() && applied == self.kept;
        self.return_by = self.return_by.filter(|by| now < *by && !answered);
        self.return_by.is_none()
    }

    /// The lock has ended. Whether nobody is to have the keyboard.
    pub(super) fn unlocked(&mut self) -> bool {
        self.phase = Phase::Open;
        self.return_by = None;
        self.withheld.is_some()
    }

    /// The person pressed a key or a button on the unlocked desktop.
    pub(super) fn pressed(&mut self) {
        if self.phase == Phase::Open {
            self.phase = Phase::Used;
            if self.new.is_empty() {
                self.end();
            }
        }
    }

    /// Whether the pointer's place may ask for a focus. A pointer that stays
    /// where it rested may not; one that comes somewhere else has chosen.
    pub(super) fn hover(&mut self, place: PresentedPointerFocus) -> bool {
        if !matches!(self.phase, Phase::Open | Phase::Used) {
            return true;
        }
        let moved = self.rests.is_some_and(|rests| rests != place);
        if moved {
            self.end();
        } else {
            self.rests = Some(place);
        }
        moved
    }

    /// The person chose a window.
    pub(super) fn end(&mut self) {
        *self = Self::default();
    }
}
