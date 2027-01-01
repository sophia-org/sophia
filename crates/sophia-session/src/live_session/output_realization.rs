//! Desired configuration, speculative hardware replacement, and published
//! realization have separate lifetimes. Waiting never erases committed policy.

use sophia_backend_live::LibdrmNativeOutputCapability;
use sophia_config::{DesktopOutputCandidate, DesktopOutputReconciliation};
use sophia_protocol::{
    OutputAuthoritySnapshot, OutputGroupMember, OutputHeadDescriptor, OutputHeadMapping, OutputId,
    Size,
};

mod layout;
pub(super) use layout::OutputPolicyLayout;
pub(super) use layout::matches_presented;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct OutputRealizationBinding {
    pub transition: u64,
    pub notice_sequence: u64,
    pub native_owner: u64,
}

pub(super) struct PendingOutputPublication {
    pub binding: OutputRealizationBinding,
    pub snapshot: OutputAuthoritySnapshot,
    pub capabilities: Vec<LibdrmNativeOutputCapability>,
    pub already_published: bool,
}

/// Keep the snapshot paired with the capabilities of the owner that published it.
pub(super) type PublishedOutputs<'a> = (
    &'a OutputAuthoritySnapshot,
    &'a [LibdrmNativeOutputCapability],
);

/// Each native owner numbers its own heads from one. Compare members by
/// card and connector across owners. A mirror can enumerate in either order.
fn member_pixels<'a>(
    members: &[OutputGroupMember],
    heads: &[OutputHeadDescriptor],
    capabilities: &'a [LibdrmNativeOutputCapability],
) -> Option<std::collections::BTreeMap<&'a str, (OutputHeadMapping, Size)>> {
    let mut pixels = std::collections::BTreeMap::new();
    for member in members {
        let key = capabilities
            .iter()
            .find(|cap| cap.head().is_some_and(|id| id.raw() == member.head.raw()))?
            .connector_key();
        let head = heads
            .iter()
            .find(|head| head.head == member.head && head.enabled)?;
        let mode = head.current_mode?;
        let size = head.modes.iter().find(|m| m.mode == mode)?.pixel_size;
        if pixels.insert(key, (member.mapping, size)).is_some() {
            return None;
        }
    }
    Some(pixels)
}

impl PendingOutputPublication {
    /// A new native owner starts its counters at one. The logical outputs
    /// outlive that owner. Moving a neighbour can change the desktop origin
    /// without changing a single pixel of a surviving output's allocation.
    pub(super) fn reconcile_group_generations(
        &mut self,
        (published, old_capabilities): PublishedOutputs<'_>,
    ) -> Result<(), &'static str> {
        for group in &mut self.snapshot.groups {
            let previous = published
                .groups
                .iter()
                .find(|old| old.output == group.output);
            let unchanged = previous.filter(|old| {
                if old.logical.width != group.logical.width
                    || old.logical.height != group.logical.height
                {
                    return false;
                }
                let before = member_pixels(&old.members, &published.heads, old_capabilities);
                let after = member_pixels(&group.members, &self.snapshot.heads, &self.capabilities);
                before.is_some() && before == after
            });
            // Groups start at one. A policy commit advances the epoch at
            // least as far as each generation. The next epoch is fresh even
            // for an output id absent from the last publication.
            group.generation = match unchanged {
                Some(old) => old.generation,
                None => self
                    .snapshot
                    .topology_epoch
                    .checked_add(1)
                    .ok_or("live topology epoch exhausted")?,
            };
        }
        Ok(())
    }

    /// A replacement that owes no public update still owes presentation and
    /// ledger settlement at exactly the epoch whose snapshot it matched.
    pub fn has_stale_epoch(&self, current: Option<u64>) -> bool {
        if self.already_published {
            current != Some(self.snapshot.topology_epoch)
        } else {
            current.is_some_and(|current| {
                super::hardware_output_snapshot_is_stale(self.snapshot.topology_epoch, current)
            })
        }
    }
}

struct PendingRealization {
    binding: OutputRealizationBinding,
    realization: DesktopOutputReconciliation,
}

#[derive(Default)]
pub(super) struct OutputRealizationLedger {
    committed: Option<DesktopOutputReconciliation>,
    pending: Option<PendingRealization>,
    policy: Option<(sophia_protocol::TransactionId, DesktopOutputReconciliation)>,
}

impl OutputRealizationLedger {
    pub fn prepare_policy(
        &mut self,
        transaction: sophia_protocol::TransactionId,
        realization: DesktopOutputReconciliation,
    ) {
        self.policy = Some((transaction, realization));
    }

    pub fn take_policy(
        &mut self,
        transaction: sophia_protocol::TransactionId,
        profile: &DesktopOutputCandidate,
    ) -> Option<DesktopOutputReconciliation> {
        if self
            .policy
            .as_ref()
            .is_none_or(|(pending, _)| *pending != transaction)
        {
            return None;
        }
        self.policy
            .take()
            .map(|(_, realization)| realization)
            .filter(|realization| {
                realization.generation == profile.generation && realization.digest == profile.digest
            })
    }

    pub fn committed(&self) -> Option<&DesktopOutputReconciliation> {
        self.committed.as_ref()
    }

    pub fn stage(
        &mut self,
        binding: OutputRealizationBinding,
        realization: DesktopOutputReconciliation,
    ) -> Result<(), &'static str> {
        if binding.native_owner == 0 {
            return Err("output realization has no native owner");
        }
        if let Some(pending) = &self.pending {
            if binding.transition < pending.binding.transition
                || binding.notice_sequence < pending.binding.notice_sequence
            {
                return Err("output realization is older than the pending replacement");
            }
            if binding == pending.binding && realization != pending.realization {
                return Err("one replacement cannot carry two output realizations");
            }
        }
        record_resolution("resolved", binding, &realization);
        self.pending = Some(PendingRealization {
            binding,
            realization,
        });
        Ok(())
    }

    pub fn pending(
        &self,
        binding: OutputRealizationBinding,
        profile: &DesktopOutputCandidate,
    ) -> Option<&DesktopOutputReconciliation> {
        self.pending
            .as_ref()
            .filter(|pending| {
                pending.binding == binding
                    && pending.realization.generation == profile.generation
                    && pending.realization.digest == profile.digest
            })
            .map(|pending| &pending.realization)
    }

    /// Call only at the existing presented-topology publication barrier. A late
    /// completion cannot consume a newer pending replacement, even if logical
    /// output numbers or the transition number were reused during quarantine.
    pub fn commit(
        &mut self,
        binding: OutputRealizationBinding,
        profile: &DesktopOutputCandidate,
    ) -> bool {
        if self.pending(binding, profile).is_none() {
            return false;
        }
        self.committed = self.pending.take().map(|pending| pending.realization);
        if let Some(realization) = &self.committed {
            record_resolution("committed", binding, realization);
        }
        true
    }

    pub fn abandon(&mut self) {
        self.pending = None;
        self.policy = None;
    }

    /// Focus is live WM state, not the saved focus-at-startup preference. Call
    /// while the committed owner's capability mapping is still available.
    pub fn observe_focus(
        &mut self,
        focused: OutputId,
        capabilities: &[LibdrmNativeOutputCapability],
    ) {
        let Some(committed) = &mut self.committed else {
            return;
        };
        if let Some(output) = committed.outputs.iter().find(|output| {
            output.enabled
                && output.mirror_of.is_none()
                && capabilities.iter().any(|capability| {
                    capability.output() == focused && capability.connector_key() == output.connector
                })
        }) {
            committed.focused_connector = Some(output.connector.clone());
        }
    }
}

fn record_resolution(
    status: &str,
    binding: OutputRealizationBinding,
    realization: &DesktopOutputReconciliation,
) {
    // Both rescan and policy admission increment the owner transition before
    // staging. Zero belongs only to the initial startup owner.
    let phase = if binding.transition == 0 {
        "startup"
    } else {
        "runtime"
    };
    tracing::info!(target: "sophia_scanout_evidence",
        "sophia_live_output_resolution schema=1 phase={phase} status={status} generation={} transition={} notice={} owner={} outputs={} adjustments={}",
        realization.generation.raw(), binding.transition, binding.notice_sequence, binding.native_owner,
        realization.outputs.iter().filter(|state| state.enabled && state.mirror_of.is_none()).count(), realization.adjustments.len());
    // One bounded batch per staged realization, never per frame or idle pass.
    if status == "resolved" {
        for adjustment in realization.adjustments.iter().take(128) {
            tracing::info!(target: "sophia_scanout_evidence",
                "sophia_live_output_adjustment schema=1 phase={phase} reason={:?}", adjustment.reason);
        }
    }
}

#[path = "../../tests/support/output_realization.rs"]
mod tests;
