//! What each row of `SP2D` is to a client, from the objects it has read and the
//! grants it holds. The files are read at different times, so a row that is
//! only older or newer is no contradiction. This names the two apart and
//! decides nothing: a row is never a grant, and `record` says what may be used.
use super::discovery::{Discovery, Target, TargetRole};
use super::{BindingState, OutputBinding, OutputBindings};
use crate::{ContentAllocationId, ContentGrant, ContentOutputFacts, ContentOutputId};

/// An allocation granted by an `AllocationResult` and not ended since.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Held {
    pub allocation: ContentAllocationId,
    pub output: ContentOutputId,
    pub width: u32,
    pub height: u32,
    pub binding_generation: u64,
    pub role: TargetRole,
}

/// What the client knows. Both objects are of its own connection and grant.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    pub outputs: &'a ContentOutputFacts,
    /// The one with the highest revision.
    pub bindings: &'a OutputBindings,
    pub held: &'a [Held],
    /// The highest binding generation in any `OutputBindings` read so far.
    pub highest_binding: u64,
    /// The highest allocation id granted so far.
    pub highest_allocation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Row {
    /// The grant that the client holds, on a Bound binding.
    Held,
    /// The `AllocationResult` is not read yet.
    Ungranted,
    /// The `OutputBindings` with this binding is not read yet.
    Newer,
    /// The binding or the allocation has ended, or has changed since.
    Stale,
    Retiring,
    /// Contradicts a held grant or a listed binding. No later read explains it.
    Mismatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pair {
    Same,
    /// Of different facts: the other object is still to be read.
    Differs,
    Mismatch,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Matching {
    pub pair: Pair,
    /// One for each target, in its order.
    pub rows: Vec<Row>,
    /// Held allocation ids that no row names, in the order held. The record may
    /// be older than the grant.
    pub absent: Vec<u64>,
    /// Bound binding generations without a bar row, in the order of the object.
    /// No bar is granted there yet, or its grant is absent.
    pub without_bar: Vec<u64>,
}

/// `None` if the record is of another `grant` or `channel`.
pub fn match_discovery(
    discovery: &Discovery,
    grant: ContentGrant,
    channel: u64,
    known: &Known<'_>,
) -> Option<Matching> {
    if (discovery.grant, discovery.channel) != (grant, channel) {
        return None;
    }
    let targets = &discovery.targets;
    Some(Matching {
        pair: pair(known.outputs, known.bindings),
        rows: targets.iter().map(|t| known.row(t)).collect(),
        absent: known
            .held
            .iter()
            .filter(|h| !targets.iter().any(|t| t.allocation.id == h.allocation.id))
            .map(|h| h.allocation.id)
            .collect(),
        without_bar: known
            .bindings
            .rows
            .iter()
            .filter_map(|b| match b.state {
                BindingState::Bound { generation, .. } => Some(generation),
                _ => None,
            })
            // A child row always comes with the row of its bar.
            .filter(|generation| !targets.iter().any(|t| t.binding_generation == *generation))
            .collect(),
    })
}

pub(super) fn pair(outputs: &ContentOutputFacts, bindings: &OutputBindings) -> Pair {
    if outputs.facts_generation != bindings.facts_generation {
        return Pair::Differs;
    }
    // A Retiring row keeps the generation that is ending, and may outlive its output.
    let listed = |b: &OutputBinding| {
        matches!(b.state, BindingState::Retiring { .. })
            || outputs.outputs.iter().any(|o| o.output == b.output)
    };
    let complete = outputs
        .outputs
        .iter()
        .all(|o| bindings.rows.iter().any(|b| b.output.id == o.output.id));
    if complete && bindings.rows.iter().all(listed) {
        Pair::Same
    } else {
        Pair::Mismatch
    }
}

impl Known<'_> {
    fn row(&self, t: &Target) -> Row {
        let held = self
            .held
            .iter()
            .find(|h| h.allocation.id == t.allocation.id);
        // An allocation keeps its role, output and binding. A change gives it
        // another size with its next generation.
        if let Some(h) = held {
            let resized = (u64::from(h.width), u64::from(h.height)) != (t.width, t.height);
            if (h.role, h.output, h.binding_generation) != (t.role, t.output, t.binding_generation)
                || h.allocation == t.allocation && resized
            {
                return Row::Mismatch;
            }
        }
        let binding = self.bindings.rows.iter().find(|b| {
            b.state
                .held()
                .is_some_and(|(generation, _)| generation == t.binding_generation)
        });
        let Some(binding) = binding else {
            return if t.binding_generation > self.highest_binding {
                Row::Newer
            } else {
                Row::Stale
            };
        };
        if (binding.output, binding.state.held())
            != (t.output, Some((t.binding_generation, t.source)))
        {
            return Row::Mismatch;
        }
        if matches!(binding.state, BindingState::Retiring { .. }) {
            return Row::Retiring;
        }
        let newer = match held {
            Some(h) if h.allocation == t.allocation => return Row::Held,
            Some(h) => t.allocation.generation > h.allocation.generation,
            None => t.allocation.id > self.highest_allocation,
        };
        if newer { Row::Ungranted } else { Row::Stale }
    }
}
