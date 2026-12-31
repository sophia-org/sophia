//! The physical hover can change while Session is waiting to report an over.
//! Keep only the current target and a pending interruption, never a motion log.
use super::*;
use crate::{ContentHoverChange, content_hover_continues};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Hover {
    pub(super) device: Option<DeviceId>,
    pub(super) target: PresentedContentTarget,
    pub(super) invalidated: Option<ContentPointerCause>,
}

/// The release and withdrawal can occur in either order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Dismissal {
    pub(super) device: DeviceId,
    pub(super) button: u32,
    pub(super) grant: ContentGrant,
    pub(super) allocation: ContentAllocationId,
}

impl ContentCaptureState {
    /// The latest presented identity, including a silent repaint.
    pub fn content_hover(&self, seat: SeatId) -> Option<&PresentedContentTarget> {
        self.hovered
            .get(&seat)
            .filter(|h| h.invalidated.is_none())
            .map(|h| &h.target)
    }

    pub(super) fn hover(
        &mut self,
        seat: SeatId,
        target: Option<&PresentedContentTarget>,
        bindings: &[PresentedContentBinding],
        transient: Option<(ContentGrant, ContentAllocationId)>,
        dismissing: bool,
    ) -> ContentHoverChange {
        let mut change = ContentHoverChange::default();
        if let Some(previous) = self.hovered.get_mut(&seat) {
            let old = &previous.target;
            if let Some(current) = target
                && previous.invalidated.is_none()
                && content_hover_continues(old, current)
            {
                // Deferred feedback must name the current presentation.
                previous.target = current.clone();
                return change;
            }
            let why = previous.invalidated.or_else(|| {
                if dismissing || transient.is_some_and(|(owner, _)| owner != old.grant) {
                    return Some(ContentPointerCause::Transient);
                }
                let present = bindings.iter().any(|b| {
                    b.authority_current
                        && b.grant == old.grant
                        && b.output == old.output
                        && b.targets.iter().any(|t| content_hover_continues(old, t))
                });
                if !present {
                    return Some(ContentPointerCause::Replaced);
                }
                if transient.is_some_and(|(_, allocation)| allocation != old.allocation) {
                    return Some(ContentPointerCause::Transient);
                }
                // An ordinary sweep from A to B within a component replaces
                // its one pending over directly. There is no intervening none.
                target
                    .is_none_or(|t| t.grant != old.grant)
                    .then_some(ContentPointerCause::Left)
            });
            change.clear = why.map(|reason| (old.grant, reason));
        }
        if let Some(current) = target {
            if self.hovered.len() < MAX_CONTENT_CAPTURE_SEATS || self.hovered.contains_key(&seat) {
                self.hovered.insert(
                    seat,
                    Hover {
                        device: None,
                        target: current.clone(),
                        invalidated: None,
                    },
                );
                change.over = Some(current.clone());
            }
        } else {
            self.hovered.remove(&seat);
        }
        change
    }
}
