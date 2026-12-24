use sophia_protocol::{DeviceId, Point};

/// How far, in logical pixels, a contact may move from where it landed and
/// still be a tap. Strictly more starts a drag.
pub const TOUCH_DRAG_THRESHOLD: f64 = 8.0;

/// What one contact event asks of the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TouchPointerStep {
    /// Nothing: another contact, an untracked one, or a tap still deciding.
    None,
    /// Put the pointer here. No button.
    Place(Point),
    /// Press where the contact landed, then move to `to`.
    BeginDrag { from: Point, to: Point },
    /// Move the drag in progress.
    Drag(Point),
    /// Press and release where the contact landed.
    Tap(Point),
    /// Release the drag here.
    EndDrag(Point),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Primary {
    device: DeviceId,
    contact: u32,
    down: Point,
    last: Point,
    dragging: bool,
}

/// One seat's single touch contact, read as a pointer (t122).
///
/// The press is withheld until the contact proves what it is, as Windows does
/// for an application that only understands a mouse: lifting without leaving
/// the threshold is a tap, leaving it is a drag from where the contact
/// landed. A contact cancelled before either was never a press, so nothing is
/// sent and nothing is held. A drag that is cancelled ends as an ordinary
/// release where it was.
///
/// Only the first contact counts. Others are ignored for as long as they
/// last, and one still down when the first lifts is not promoted.
// shortcut: one contact per seat, no multi-touch and no press-and-hold action; widen when a second gesture is wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchPointer {
    primary: Option<Primary>,
}

impl TouchPointer {
    /// A contact landed at this logical point.
    pub fn down(&mut self, device: DeviceId, contact: u32, at: Point) -> TouchPointerStep {
        if self.primary.is_some() {
            return TouchPointerStep::None;
        }
        self.primary = Some(Primary {
            device,
            contact,
            down: at,
            last: at,
            dragging: false,
        });
        TouchPointerStep::Place(at)
    }

    pub fn motion(&mut self, device: DeviceId, contact: u32, at: Point) -> TouchPointerStep {
        let Some(primary) = self.tracked(device, contact) else {
            return TouchPointerStep::None;
        };
        primary.last = at;
        if primary.dragging {
            return TouchPointerStep::Drag(at);
        }
        let (dx, dy) = (at.x - primary.down.x, at.y - primary.down.y);
        if dx.hypot(dy) <= TOUCH_DRAG_THRESHOLD {
            return TouchPointerStep::None;
        }
        primary.dragging = true;
        TouchPointerStep::BeginDrag {
            from: primary.down,
            to: at,
        }
    }

    pub fn up(&mut self, device: DeviceId, contact: u32) -> TouchPointerStep {
        match self.take(device, contact) {
            Some(primary) if primary.dragging => TouchPointerStep::EndDrag(primary.last),
            Some(primary) => TouchPointerStep::Tap(primary.down),
            None => TouchPointerStep::None,
        }
    }

    /// The contact was never a touch, or the device withdrew it.
    pub fn cancel(&mut self, device: DeviceId, contact: u32) -> TouchPointerStep {
        match self.take(device, contact) {
            Some(primary) if primary.dragging => TouchPointerStep::EndDrag(primary.last),
            _ => TouchPointerStep::None,
        }
    }

    /// Stop tracking without sending anything: the device left, or what the
    /// contact was aimed at is gone. Whoever calls this owns any release owed
    /// for a drag; the return says whether one was in progress.
    pub fn forget(&mut self, device: Option<DeviceId>) -> bool {
        match self.primary {
            Some(primary) if device.is_none_or(|device| device == primary.device) => {
                self.primary = None;
                primary.dragging
            }
            _ => false,
        }
    }

    fn tracked(&mut self, device: DeviceId, contact: u32) -> Option<&mut Primary> {
        self.primary
            .as_mut()
            .filter(|primary| primary.device == device && primary.contact == contact)
    }

    fn take(&mut self, device: DeviceId, contact: u32) -> Option<Primary> {
        self.tracked(device, contact)?;
        self.primary.take()
    }
}
