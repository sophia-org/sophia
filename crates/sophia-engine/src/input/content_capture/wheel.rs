use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Wheel {
    pub(super) device: DeviceId,
    pub(super) invalidated: bool,
    target: PresentedContentTarget,
    vertical: i32,
    horizontal: i32,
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
            device,
            invalidated: false,
            target: target.clone(),
            vertical: 0,
            horizontal: 0,
        });
        if device != wheel.device {
            wheel.device = device;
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
            input.event = Some(ContentPointerEvent::Steps {
                target: target.clone(),
                vertical,
                horizontal,
            });
        }
    }
}
