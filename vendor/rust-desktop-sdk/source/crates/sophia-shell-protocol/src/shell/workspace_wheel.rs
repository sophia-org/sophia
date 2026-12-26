//! Wire-neutral workspace wheel records of a revision 10 bar.
use crate::{ContentActionAck, ContentAllocationId, ContentGrant, ContentOutputId};

pub const SOPHIA_SHELL_CAPABILITY_WORKSPACE_WHEEL: u64 = 1 << 21;
pub const SOPHIA_SHELL_MAX_WHEEL_STEPS: i16 = 16;

/// Whole vertical wheel steps over one presented target. Positive means next.
/// Every event needs one acknowledgement, whatever its count.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellWheelSteps {
    pub grant: ContentGrant,
    pub output: ContentOutputId,
    pub candidate_generation: u64,
    pub presentation_epoch: u64,
    pub interaction_generation: u64,
    pub allocation: ContentAllocationId,
    pub target_id: u64,
    pub target_generation: u64,
    pub action_id: u64,
    pub event_id: u64,
    pub steps: i16,
}

impl ShellWheelSteps {
    /// The acknowledgement of this event: disposition 1 Consumed or 2 Stale.
    pub fn acknowledge(&self, disposition: u16) -> ContentActionAck {
        ContentActionAck {
            grant: self.grant,
            output: self.output,
            candidate_generation: self.candidate_generation,
            presentation_epoch: self.presentation_epoch,
            interaction_generation: self.interaction_generation,
            allocation: self.allocation,
            target_id: self.target_id,
            target_generation: self.target_generation,
            action_id: self.action_id,
            event_id: self.event_id,
            disposition,
        }
    }
}

/// Asks for the one step a [`ShellWheelSteps`] event allows. Session takes the
/// indicator, action and direction from the event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellIndicatorStep {
    pub grant: ContentGrant,
    pub event_id: u64,
    pub snapshot_generation: u64,
}
