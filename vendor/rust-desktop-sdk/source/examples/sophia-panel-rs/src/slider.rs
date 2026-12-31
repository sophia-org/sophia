//! One slider across the middle of the bar, for a disposable desktop whose
//! Session offers `TARGET_POINTER`. It takes vertical wheel steps and a
//! horizontal drag. Every second `PointerSteps` is acknowledged only when the
//! next drag has begun, so its ack crosses the capture. The popout never opens,
//! because a drag target gets no `Action`.
use sophia_shell_client::PointerInput;
use sophia_shell_protocol::{
    ContentAllocationResult, ContentPixelRect, ContentTarget, TransactionId,
    shell_r20::{Limits, pointer::*},
};

#[derive(Default)]
pub struct Slider {
    hold_steps: bool,
}

/// The slider's row, or an error if Session did not grant what it needs.
pub fn row(
    limits: &Limits,
    target: ContentTarget,
    bar: &ContentAllocationResult,
) -> Result<(ContentTarget, u32), String> {
    if !limits.press_granted || !limits.drag_granted {
        return Err("Session did not grant press and drag".into());
    }
    let bounds_px = ContentPixelRect {
        x: (bar.pixel.width / 4) as i32,
        y: 0,
        width: bar.pixel.width / 2,
        height: bar.pixel.height,
    };
    eprintln!(
        "r20 slider at {} width {} of bar, axis {}",
        bounds_px.x, bounds_px.width, limits.drag_axis_steps
    );
    let target = ContentTarget {
        bounds_px,
        ..target
    };
    Ok((target, PRESS | DRAG_X | STEPS_VERTICAL))
}

impl Slider {
    /// One line for each record.
    pub fn heard(&mut self, input: &PointerInput) -> Result<String, String> {
        let PointerInput::Event(event) = input else {
            return Err(format!("a slider gets no action: {input:?}"));
        };
        Ok(match &event.value {
            PointerValue::Press { .. } => "press A".into(),
            PointerValue::PressEnd {
                outcome, reason: 0, ..
            } => format!("end {outcome}"),
            PointerValue::PressEnd {
                outcome, reason, ..
            } => format!("end {outcome}:{reason}"),
            PointerValue::Drag { x, last, .. } => {
                self.hold_steps = false;
                format!("drag {x}{}", if *last { " final" } else { "" })
            }
            PointerValue::Steps {
                vertical,
                horizontal,
                sequence,
                ..
            } => {
                self.hold_steps = sequence % 2 == 0;
                format!("steps {vertical},{horizontal}")
            }
            // The slider has no HOVER flag.
            PointerValue::Hover { .. } => "unexpected hover".into(),
        })
    }

    /// The ack to send now, if one is owed and not held back.
    pub fn next_ack(&self, state: &PointerState) -> Option<String> {
        // The ids are not sent: this only looks at which ack comes next.
        let ack = state.clone().ack(TransactionId::from_raw(1), 1)?;
        let kind = match ack.kind {
            AckKind::Hover => 1,
            AckKind::Drag => 2,
            AckKind::Steps if self.hold_steps => return None,
            AckKind::Steps => 3,
        };
        Some(format!("ack {kind} {}", ack.sequence))
    }
}
