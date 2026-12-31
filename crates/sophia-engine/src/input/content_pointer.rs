//! Target observations, before Session applies grants, admission and pacing.

use super::{ContentPointerDisposition, PresentedContentTarget};
use sophia_protocol::ContentGrant;

/// Presented input policy. An empty policy preserves primary activation alone.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ContentPointerPolicy {
    pub hover: bool,
    pub press: bool,
    pub steps_vertical: bool,
    pub steps_horizontal: bool,
    pub drag_x: bool,
    pub drag_y: bool,
    pub drag_axis_steps: u16,
}

impl ContentPointerPolicy {
    pub fn is_drag(self) -> bool {
        self.drag_x || self.drag_y
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ContentDragValue {
    pub x: u16,
    pub y: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContentPointerCause {
    Left,
    Replaced,
    Transient,
    /// Session supplies the particular external cause.
    Interrupted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContentPressOutcome {
    Inside,
    Outside,
    Cancelled(ContentPointerCause),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ContentPointerEvent {
    /// Both the press and its initial drag value await one admission decision.
    Press {
        target: PresentedContentTarget,
        drag: Option<ContentDragValue>,
    },
    Drag(ContentDragValue),
    /// The original press target and the final value on its original axes.
    End {
        target: PresentedContentTarget,
        outcome: ContentPressOutcome,
        drag: Option<ContentDragValue>,
    },
    Steps {
        target: PresentedContentTarget,
        vertical: i16,
        horizontal: i16,
    },
    Secondary(PresentedContentTarget),
}

/// Neither field means unchanged. When both are present, clear first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContentHoverChange {
    pub clear: Option<(ContentGrant, ContentPointerCause)>,
    pub over: Option<PresentedContentTarget>,
}

/// One input or presentation boundary. No queue, coordinates or device identity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContentPointerInput {
    pub disposition: ContentPointerDisposition,
    pub event: Option<ContentPointerEvent>,
    /// Discard any unsent count before handling this input. An admitted drag
    /// also discards the count, but a tentative press alone never does.
    pub discard_steps: bool,
    pub hover: ContentHoverChange,
}
