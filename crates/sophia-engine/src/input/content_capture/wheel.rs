use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Wheel {
    // A fraction from another device cannot take ownership of the whole
    // steps that may still be waiting in Session.
    pub(super) steps_from: Option<DeviceId>,
    fraction_from: DeviceId,
    pub(super) invalidated: bool,
    target: PresentedContentTarget,
    vertical: i32,
    horizontal: i32,
}

impl Wheel {
    pub(super) fn remove_device(&mut self, device: DeviceId) -> bool {
        if self.steps_from == Some(device) {
            self.steps_from = None;
        }
        if self.fraction_from == device {
            self.vertical = 0;
            self.horizontal = 0;
        }
        self.steps_from.is_some() || self.vertical != 0 || self.horizontal != 0
    }
}

fn steps(remainder: &mut i32, delta: i32) -> i16 {
    let total = i64::from(*remainder) + i64::from(delta);
    *remainder = (total % 120) as i32;
    (total / 120).clamp(-16, 16) as i16
}

impl ContentCaptureState {
    pub(super) fn wheel(
        &mut self,
        seat: SeatId,
        target: Option<&PresentedContentTarget>,
        packet: Option<(DeviceId, InputEventKind)>,
        input: &mut ContentPointerInput,
    ) {
        if let Some(previous) = self.wheels.get(&seat)
            && (previous.invalidated
                || target.is_none_or(|t| !content_target_continues(t, &previous.target)))
        {
            self.wheels.remove(&seat);
            input.discard_steps = true;
        }
        let Some((
            device,
            InputEventKind::PointerAxis {
                vertical_v120,
                horizontal_v120,
            },
        )) = packet
        else {
            return;
        };
        let Some(target) = target else { return };
        if input.event.is_some()
            || (!self.wheels.contains_key(&seat) && self.wheels.len() >= MAX_CONTENT_CAPTURE_SEATS)
        {
            return;
        }
        let wheel = self.wheels.entry(seat).or_insert_with(|| Wheel {
            steps_from: None,
            fraction_from: device,
            invalidated: false,
            target: target.clone(),
            vertical: 0,
            horizontal: 0,
        });
        if device != wheel.fraction_from {
            wheel.fraction_from = device;
            wheel.vertical = 0;
            wheel.horizontal = 0;
        }
        let vertical = if target.pointer.steps_vertical {
            steps(&mut wheel.vertical, vertical_v120)
        } else {
            0
        };
        let horizontal = if target.pointer.steps_horizontal {
            steps(&mut wheel.horizontal, horizontal_v120)
        } else {
            0
        };
        if vertical != 0 || horizontal != 0 {
            // Session has one unsent count. Never combine whole steps
            // from devices whose removal has to settle them separately.
            input.discard_steps |= wheel.steps_from.is_some_and(|old| old != device);
            wheel.steps_from = Some(device);
            input.event = Some(ContentPointerEvent::Steps {
                target: target.clone(),
                vertical,
                horizontal,
            });
        }
    }
}
