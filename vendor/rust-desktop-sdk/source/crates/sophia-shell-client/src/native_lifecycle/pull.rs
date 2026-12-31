//! The launcher over shared pixels, shell revision 19. The contract is
//! `spec/sophia-shell-pull-v1.md`, "Reopening a launcher".
use super::*;
use crate::{ExclusivePanel, OwnedRingSlotFill};
use std::time::Instant;

const INVALID: ShellClientError = ShellClientError::InvalidArgument("launcher source");

/// What [`NativeLauncherSession::pull_rebind`] did. Only `Started` sends
/// anything; the other two change nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PullRebind {
    /// Discovery was asked for. Wait for `pull_ready`.
    Started,
    /// The last loan or discovery is still open, or announced output facts are
    /// not installed yet. Try again after dispatch.
    LoanOpen,
    /// The output, its scale or its topology is not the one of the first bind.
    /// Exit: the source needs a fresh protected launch.
    PlaceChanged,
}

/// A refused bind. A local refusal sends nothing and gives the source back.
/// Without a source the session has ended.
pub struct PullBindError {
    pub error: ShellClientError,
    pub source: Option<ExclusivePanel>,
}
impl std::fmt::Debug for PullBindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PullBindError")
            .field("error", &self.error)
            .field("source", &self.source.is_some())
            .finish()
    }
}

/// Every local refusal is an error that sends nothing and changes nothing. A
/// malformed or unexpected loan record, status or discovery ends the session.
///
/// Pictures are settled and registered during `dispatch`. A registered picture
/// is presented and retired like any other.
impl NativeLauncherSession {
    fn pull_facts(&self) -> Option<u64> {
        let l = &self.lifecycle;
        (l.facts != 0 && l.facts == l.facts_announced).then_some(l.facts)
    }

    /// Once, with the first granted allocation. Opens `pixel-pull-v1` and
    /// waits for its discovery until `deadline`; any failure after that starts
    /// ends the session. The announced output facts must be installed.
    pub fn pull_bind(
        &mut self,
        source: ExclusivePanel,
        deadline: Instant,
    ) -> Result<(), PullBindError> {
        let refused = |error, source| {
            Err(PullBindError {
                error,
                source: Some(source),
            })
        };
        if let Err(error) = self.lifecycle.service(&self.connection) {
            return refused(error, source);
        }
        let wire = &mut self.connection.wire;
        if !wire.launcher_selected() || wire.launcher_bound() {
            return refused(INVALID, source);
        }
        let Some((allocation, facts)) = self.lifecycle.allocation().cloned().zip(self.pull_facts())
        else {
            return refused(INVALID, source);
        };
        let limits = &self.lifecycle.limits;
        let bound =
            self.connection
                .wire
                .launcher_bind(source, &allocation, facts, limits, deadline);
        bound.map_err(|error| {
            self.close();
            PullBindError {
                error,
                source: None,
            }
        })
    }

    /// For each later allocation: a new opening, or a new size in this one.
    /// Never waits. Refused while drawing (abort first) and for an allocation
    /// that is already bound. The open file, the source, the offer numbers and
    /// the picture generations continue.
    pub fn pull_rebind(&mut self) -> Result<PullRebind, ShellClientError> {
        self.lifecycle.service(&self.connection)?;
        let allocation = self.lifecycle.allocation().ok_or(INVALID)?;
        let facts = self.pull_facts();
        let wire = &mut self.connection.wire;
        let bound = wire.launcher_allocation().ok_or(INVALID)?;
        if wire.launcher_filling() || bound == allocation.allocation {
            return Err(INVALID);
        }
        let Some(facts) = facts else {
            return Ok(PullRebind::LoanOpen);
        };
        if !wire.launcher_same_place(allocation, facts) {
            return Ok(PullRebind::PlaceChanged);
        }
        if !wire.launcher_free() {
            return Ok(PullRebind::LoanOpen);
        }
        wire.launcher_rebind(allocation)?;
        Ok(PullRebind::Started)
    }

    /// The bound allocation is the one granted now.
    fn pull_current(&self) -> bool {
        self.lifecycle.state == NativeLifecycleState::Live
            && self.connection.io_interest().is_ok()
            && self
                .lifecycle
                .allocation()
                .is_some_and(|a| self.connection.wire.launcher_allocation() == Some(a.allocation))
    }

    /// True when the source is free to fill for the current allocation. An
    /// accepted picture can be presented from that moment. A cancelled one
    /// cannot and must be drawn again.
    pub fn pull_ready(&self) -> bool {
        self.pull_current() && self.connection.wire.launcher_free()
    }

    /// Lend the source for exactly one whole picture, premultiplied BGRA with
    /// no padding. It may move to a render worker. Return it with `pull_offer`
    /// or `pull_abort`: a dropped fill loses the source for this process.
    pub fn pull_fill(&mut self, bytes: usize) -> Result<OwnedRingSlotFill, ShellClientError> {
        if !self.pull_ready() {
            return Err(INVALID);
        }
        self.connection.wire.launcher_fill(bytes)
    }

    /// Give up a drawing. Spends no offer number, id or generation.
    pub fn pull_abort(&mut self, fill: &mut OwnedRingSlotFill) -> Result<(), ShellClientError> {
        self.connection.wire.launcher_abort(fill)
    }

    /// Hand the picture to Session. A new id is higher than every earlier one
    /// and starts at generation 1. Each reuse adds exactly 1, also after a
    /// cancel and in a later opening. An id is free again after
    /// ResourceReleased. A connection has at most 16 ids, or fewer if Session
    /// grants fewer. Refused once the opening has closed, or while too many
    /// requests wait for a reply, which passes after dispatch. After any
    /// refusal the drawing stays with the caller.
    pub fn pull_offer(
        &mut self,
        fill: &mut OwnedRingSlotFill,
        resource: ContentResourceId,
    ) -> Result<(), ShellClientError> {
        self.lifecycle.service(&self.connection)?;
        let facts = self.pull_facts().ok_or(INVALID)?;
        let allocation = self.lifecycle.allocation().ok_or(INVALID)?;
        if !self.pull_current()
            || !self.connection.wire.launcher_same_place(allocation, facts)
            // Settlement needs a free place, and only offers take one.
            || self.lifecycle.resources.iter().all(Option::is_some)
        {
            return Err(INVALID);
        }
        self.connection.wire.launcher_offer(fill, resource)
    }

    /// Register an accepted picture as soon as its loan is over.
    pub(super) fn pull_settle(&mut self) {
        if let Some((id, number)) = self.connection.wire.launcher_settle()
            && let Some(slot) = self.lifecycle.resources.iter_mut().find(|r| r.is_none())
        {
            *slot = Some(resources::Resource {
                id,
                state: NativeResourceState::Accepted,
                ticket: None,
                image_offer: number,
            });
        }
    }
}
