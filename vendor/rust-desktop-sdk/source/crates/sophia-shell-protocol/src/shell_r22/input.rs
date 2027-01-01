//! What revision 22 adds to the input rules of [`PointerState`]: a place has to
//! be one that this connection was granted and has committed. An allocation may
//! have ended, because its input can cross the end.
use super::client::Client;
use crate::shell_files::ShellFilePayloadError;
use crate::shell_r20::pointer::{PointerEvent, PointerState, PointerValue};
use crate::{ContentAction, ContentAllocationId, ContentOutputId};

type Checked = Result<(), ShellFilePayloadError>;

fn check(
    client: &Client,
    last_candidate: u64,
    candidate: u64,
    output: ContentOutputId,
    allocation: ContentAllocationId,
) -> Checked {
    // No decoded record has a zero here.
    let known = candidate <= last_candidate && allocation.id <= client.highest_allocation();
    let held = client
        .held()
        .iter()
        .find(|h| h.allocation.id == allocation.id);
    (known
        && held
            .is_none_or(|h| h.output == output && allocation.generation <= h.allocation.generation))
    .then_some(())
    .ok_or(ShellFilePayloadError::Identity)
}

/// Call this before [`PointerState::action`]. `last_candidate` is the last
/// generation that was sent.
pub fn check_action(client: &Client, last_candidate: u64, action: &ContentAction) -> Checked {
    let (candidate, output) = (action.candidate_generation, action.output);
    check(client, last_candidate, candidate, output, action.allocation)
}

/// Call this before [`PointerState::event`].
pub fn check_event(
    client: &Client,
    last_candidate: u64,
    state: &PointerState,
    event: &PointerEvent,
) -> Checked {
    let place = match event.value {
        PointerValue::Hover { over, .. } => over,
        PointerValue::Press { place, .. } | PointerValue::Steps { place, .. } => Some(place),
        _ => None,
    };
    let Some(place) = place else { return Ok(()) };
    // Hover ends on one output before it begins on another.
    let hover = matches!(event.value, PointerValue::Hover { .. });
    if hover && state.hover().is_some_and(|old| old.output != place.output) {
        return Err(ShellFilePayloadError::Identity);
    }
    let candidate = place.candidate_generation;
    check(
        client,
        last_candidate,
        candidate,
        place.output,
        place.allocation,
    )
}
