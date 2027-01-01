//! What a client asks Session for, and which request each result answers. A
//! result names no role and repeats what was asked, so it is judged against the
//! request first and against the grants after that.
use super::super::allocation::{self, BoundRecord};
use super::super::discovery::TargetRole;
use super::super::{OutputBinding, matching::Held};
use super::{Client, Ended};
use crate::shell_files::{ShellFilePayloadError, ShellFileTransactionRecord};
use crate::{
    ContentAllocationId, ContentAllocationRequest, ContentAllocationResult, ContentMargins,
    ContentPixelRect, ShellContentRecord, TransactionId,
};

/// One allocation, by the one name that the caller has for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Want {
    /// A bar on this binding generation.
    Bar(u64),
    /// A popout of the bar with this allocation id.
    Popout(u64),
    /// Another size or place for this allocation id.
    Change(u64),
    /// The end of this allocation id. Only `transaction` counts of the rest of
    /// [`Ask`].
    Release(u64),
}

/// The part of a request that the caller decides. Everything else comes from
/// what the connection was told.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ask {
    pub transaction: TransactionId,
    pub want: Want,
    pub edge: u16,
    pub margins: ContentMargins,
    /// Logical.
    pub width: u32,
    pub height: u32,
    /// Where a popout opens, in pixels of its bar, and the presentation of that
    /// bar. Zero for a bar.
    pub anchor: ContentPixelRect,
    pub parent_presentation_epoch: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NotAsked {
    /// It names nothing that allows it, or a file, an answer or a child is in
    /// the way.
    NotNow,
    /// No state makes these values valid.
    Malformed(ShellFilePayloadError),
}

/// A request without a result yet.
#[derive(Debug)]
pub(super) struct Asked {
    transaction: TransactionId,
    request: ContentAllocationRequest,
    binding_generation: u64,
}

impl Client {
    /// Whether a bar may be asked for, as [`Client::may_ask`], and is not asked
    /// for already.
    pub fn may_ask_for_bar(&self, binding_generation: u64) -> bool {
        let same = |asked: &Asked| {
            (asked.request.operation, asked.request.role) == (1, 1)
                && asked.binding_generation == binding_generation
        };
        self.may_ask(binding_generation) && !self.asked.iter().any(same)
    }

    /// The request for `ask`, with the next id. Nothing is noted until
    /// [`Client::asked`]. A release waits for no file, only for the children and
    /// for an answer that is owed.
    ///
    /// # Errors
    /// [`NotAsked`]
    pub fn draft(&self, ask: &Ask) -> Result<BoundRecord, NotAsked> {
        let first = |operation, role, output, binding_generation, parent| Asked {
            transaction: ask.transaction,
            binding_generation,
            request: ContentAllocationRequest {
                grant: self.connection.grant,
                output,
                allocation_request_id: self.last_request.saturating_add(1),
                operation,
                role,
                edge: ask.edge,
                prior: ContentAllocationId::default(),
                parent,
                parent_presentation_epoch: ask.parent_presentation_epoch,
                anchor_parent_rect: ask.anchor,
                desired_width: ask.width,
                desired_height: ask.height,
                margins: ask.margins,
            },
        };
        // The same for an allocation that is held.
        let next = |held: &Held, parent| {
            // shortcut: no request here is for an overlay. Add it with its record.
            let role = match held.role {
                TargetRole::Bar => 1,
                TargetRole::Popout => 2,
                TargetRole::Overlay => return None,
            };
            let mut asked = first(2, role, held.output, held.binding_generation, parent);
            asked.request.prior = held.allocation;
            Some(asked)
        };
        let none = ContentAllocationId::default();
        let (asked, free) = match ask.want {
            Want::Bar(generation) => {
                let listed = |row: &&OutputBinding| {
                    row.state.held().is_some_and(|(held, _)| held == generation)
                };
                let row = self.bindings.rows.iter().find(listed);
                let output = row.ok_or(NotAsked::NotNow)?.output;
                let free = self.may_ask_for_bar(generation);
                (Some(first(1, 1, output, generation, none)), free)
            }
            Want::Popout(id) => {
                let bar = self.held_as(id).filter(|held| held.role == TargetRole::Bar);
                let bar = bar.ok_or(NotAsked::NotNow)?;
                let free = self.may_change(id)
                    && !self.awaits(bar)
                    && self.no_popout()
                    && self.limits.max_popouts_per_output != 0;
                let binding = bar.binding_generation;
                let asked = first(1, 2, bar.output, binding, bar.allocation);
                (Some(asked), free)
            }
            Want::Change(id) => {
                let held = self.held_as(id).ok_or(NotAsked::NotNow)?;
                // The one bar of its binding, for a child.
                let mut bars = self.held.iter().filter(|bar| bar.role == TargetRole::Bar);
                let bar = bars.find(|bar| bar.binding_generation == held.binding_generation);
                let bar = bar.ok_or(NotAsked::NotNow)?;
                let child = held.role != TargetRole::Bar;
                let parent = if child { bar.allocation } else { none };
                let free = self.may_change(id) && self.is_idle(held);
                (next(held, parent), free)
            }
            Want::Release(id) => {
                let held = self.held_as(id).ok_or(NotAsked::NotNow)?;
                let mut asked = next(held, none).ok_or(NotAsked::NotNow)?;
                let request = &mut asked.request;
                // Every size and place is zero. It has to name an edge.
                (request.operation, request.edge) = (3, 1);
                (request.desired_width, request.desired_height) = (0, 0);
                request.parent_presentation_epoch = 0;
                request.anchor_parent_rect = ContentPixelRect::default();
                request.margins = ContentMargins::default();
                (Some(asked), self.is_idle(held))
            }
        };
        let asked = asked.ok_or(NotAsked::NotNow)?;
        let m = &asked.request.margins;
        let widest = self.limits.max_margin_logical;
        let margins = [m.top, m.right, m.bottom, m.left];
        if margins.iter().any(|v| u32::from(v.unsigned_abs()) > widest) {
            return Err(NotAsked::Malformed(ShellFilePayloadError::Value));
        }
        let record = ShellContentRecord::AllocationRequest(asked.request);
        let draft = BoundRecord {
            value: ShellFileTransactionRecord {
                transaction: asked.transaction,
                record,
            },
            binding_generation: asked.binding_generation,
        };
        allocation::check_request(&draft).map_err(NotAsked::Malformed)?;
        let room = self.asked.len() < self.limits.max_pending_allocation_requests as usize;
        if self.ended.is_some() || !free || !room || self.last_request == u64::MAX {
            return Err(NotAsked::NotNow);
        }
        Ok(draft)
    }

    /// The draft is on its way, so one result is owed for it.
    pub fn asked(&mut self, draft: &BoundRecord) {
        if let ShellContentRecord::AllocationRequest(request) = &draft.value.record {
            self.last_request = request.allocation_request_id;
            self.asked.push(Asked {
                transaction: draft.value.transaction,
                request: request.clone(),
                binding_generation: draft.binding_generation,
            });
        }
    }

    /// Session did not take the request, so no result is owed. Its id is spent.
    pub fn refused(&mut self, allocation_request_id: u64) {
        self.asked
            .retain(|asked| asked.request.allocation_request_id != allocation_request_id);
    }

    /// One whole `AllocationResult` event. Gives the result, and its role.
    ///
    /// # Errors
    /// [`Ended`]
    pub fn answered(
        &mut self,
        event: &[u8],
    ) -> Result<(ContentAllocationResult, TargetRole), Ended> {
        let mut found = None;
        self.input(|client| {
            found = Some(client.question(event)?);
            Ok(())
        })?;
        let (result, role) = found.ok_or(Ended::Contradicts)?;
        self.allocated(event, role)?;
        Ok((result, role))
    }

    /// Takes the request that the result answers, if it owes one.
    fn question(&mut self, event: &[u8]) -> Result<(ContentAllocationResult, TargetRole), Ended> {
        let bound = allocation::decode_result(event).map_err(Ended::Malformed)?;
        self.epoch(event)?;
        let ShellContentRecord::AllocationResult(result) = bound.value.record else {
            return Err(Ended::Contradicts);
        };
        self.of_this_grant(result.grant)?;
        let held = self.held.iter().find(|h| h.allocation == result.allocation);
        if result.status == 4 {
            let role = held.ok_or(Ended::Contradicts)?.role;
            return Ok((result, role));
        }
        let at = self
            .asked
            .iter()
            .position(|a| a.request.allocation_request_id == result.allocation_request_id)
            .ok_or(Ended::Contradicts)?;
        let Asked {
            transaction,
            request,
            binding_generation,
        } = &self.asked[at];
        let same = (*transaction, *binding_generation, request.output)
            == (
                bound.value.transaction,
                bound.binding_generation,
                result.output,
            );
        let fits = match result.status {
            1 => self.as_asked(request, &result),
            2 => result.reason != 0,
            _ => {
                request.operation == 3
                    && result.allocation == request.prior
                    && result.reason == 0
                    && held.is_some()
            }
        };
        if !same || !fits {
            return Err(Ended::Contradicts);
        }
        let role = if request.role == 1 {
            TargetRole::Bar
        } else {
            TargetRole::Popout
        };
        self.asked.remove(at);
        Ok((result, role))
    }

    /// A grant gives what was asked for, in pixels that the Limits allow.
    fn as_asked(&self, asked: &ContentAllocationRequest, got: &ContentAllocationResult) -> bool {
        let limits = &self.limits;
        let id = match asked.operation {
            // The id itself has to be new, which is judged with the grants.
            1 => got.allocation.generation == 1,
            2 => {
                let next = asked.prior.generation.checked_add(1);
                (Some(got.allocation.generation), got.allocation.id) == (next, asked.prior.id)
            }
            _ => false,
        };
        let (width, height) = (got.pixel.width, got.pixel.height);
        let longest = if asked.role == 1 {
            u32::MAX
        } else {
            limits.max_popout_extent_px
        };
        // Session ends no allocation that an unanswered request names.
        let parent = asked.role == 1 || self.held.iter().any(|h| h.allocation == asked.parent);
        id && parent
            && (got.parent, got.margins) == (asked.parent, asked.margins)
            && got.acknowledged_anchor == asked.anchor_parent_rect
            && (got.logical.width, got.logical.height)
                == (asked.desired_width, asked.desired_height)
            && width <= limits.max_width_px.min(longest)
            && height <= limits.max_height_px.min(longest)
            && u64::from(width) * u64::from(height) <= limits.max_resource_bytes / 4
    }

    fn held_as(&self, id: u64) -> Option<&Held> {
        self.held.iter().find(|held| held.allocation.id == id)
    }

    /// A change or an end of it was asked for.
    fn awaits(&self, held: &Held) -> bool {
        let mut asked = self.asked.iter();
        asked.any(|asked| asked.request.prior == held.allocation)
    }

    /// It has no child, and nobody asked for one or for anything else of it.
    fn is_idle(&self, held: &Held) -> bool {
        let child = |other: &Held| {
            other.role != TargetRole::Bar && other.binding_generation == held.binding_generation
        };
        let asked =
            |asked: &Asked| asked.request.operation == 1 && asked.request.parent == held.allocation;
        !self.awaits(held)
            && (held.role != TargetRole::Bar
                || !self.held.iter().any(child) && !self.asked.iter().any(asked))
    }

    /// There is one popout on the connection. Session frees its pair later than
    /// the grant ends, and refuses a request before that.
    fn no_popout(&self) -> bool {
        let asked = |a: &Asked| (a.request.operation, a.request.role) == (1, 2);
        !self.held.iter().any(|h| h.role == TargetRole::Popout) && !self.asked.iter().any(asked)
    }
}
