//! The trial slider's trace and acks, fed with records and no Session. The same
//! script as the C trial's test.
#![cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-target-pointer"
))]
#![allow(dead_code)]
#[path = "../src/slider.rs"]
mod slider;
use slider::Slider;
use sophia_shell_client::{ContentLifecycle, PointerInput};
use sophia_shell_protocol::{shell_r20::pointer::*, *};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 7,
    content_grant_epoch: 8,
};

struct Run {
    slider: Slider,
    state: PointerState,
    events: u64,
    sequences: [u64; 3],
    lines: Vec<String>,
}

fn place() -> Place {
    Place {
        output: ContentOutputId {
            id: 8,
            generation: 3,
        },
        candidate_generation: 1,
        presentation_epoch: 21,
        interaction_generation: 1,
        allocation: ContentAllocationId {
            id: 1,
            generation: 1,
        },
        target_id: 1,
        target_generation: 1,
        action_id: 1,
    }
}

impl Run {
    fn hear(&mut self, value: PointerValue) {
        self.events += 1;
        let event = PointerEvent {
            journal_sequence: self.events,
            transaction: TransactionId::from_raw(3),
            grant: GRANT,
            event_id: self.events,
            value,
        };
        self.state.event(&event).unwrap();
        self.lines
            .push(self.slider.heard(&PointerInput::Event(event)).unwrap());
    }
    fn acks(&mut self) {
        while let Some(line) = self.slider.next_ack(&self.state) {
            self.state.ack(TransactionId::from_raw(9), 9).unwrap();
            self.lines.push(line);
        }
    }
    fn wheel(&mut self, vertical: i16) {
        self.sequences[0] += 1;
        self.hear(PointerValue::Steps {
            place: place(),
            vertical,
            horizontal: 0,
            sequence: self.sequences[0],
        });
        self.acks();
    }
    fn press(&mut self) {
        self.sequences[1] += 1;
        self.hear(PointerValue::Press {
            place: place(),
            press_id: self.sequences[1],
        });
    }
    fn drag(&mut self, x: u32, last: bool) {
        self.sequences[2] += 1;
        let press_id = self.sequences[1];
        self.hear(PointerValue::Drag {
            press_id,
            x,
            y: 0,
            last,
            sequence: self.sequences[2],
        });
        if last {
            self.hear(PointerValue::PressEnd {
                press_id,
                outcome: 1,
                reason: 0,
            });
        }
        self.acks();
    }
}

/// What Session offers: its target and popout ceilings are above revision 19.
fn limits() -> shell_r20::Limits {
    let mut base = ContentLimits::prototype(GRANT);
    base.max_candidate_targets = 128;
    base.max_popout_extent_px = 2048;
    shell_r20::Limits {
        base,
        hover_granted: false,
        press_granted: true,
        drag_granted: true,
        drag_axis_steps: 256,
        drag_max_rate_millihz: 60_000,
        max_overlays: 0,
        max_overlay_extent_px: 0,
        max_overlay_bytes: 0,
        overlay_lifetime_ms: 0,
    }
}

/// The first guest run ended here, before the panel asked for its bar.
#[test]
fn the_panel_starts_with_the_limits_of_revision_20() {
    let offered = limits();
    assert!(ContentLifecycle::new(offered.base.clone()).is_err());
    assert!(ContentLifecycle::with_pointer_limits(&offered).is_ok());
}

#[test]
fn wheel_and_drag_on_one_slider() {
    let mut run = Run {
        slider: Slider::default(),
        state: PointerState::new(&limits()),
        events: 0,
        sequences: [0; 3],
        lines: Vec::new(),
    };
    run.wheel(1);
    run.press();
    run.drag(0, false);
    run.drag(256, false);
    run.drag(0, false);
    run.drag(0, true);
    run.wheel(1);
    run.press();
    run.drag(0, false);
    run.drag(0, true);
    run.wheel(-1);
    let expected = "steps 1,0; ack 3 1; \
        press A; drag 0; ack 2 1; drag 256; ack 2 2; drag 0; ack 2 3; \
        drag 0 final; end 1; ack 2 4; \
        steps 1,0; \
        press A; drag 0; ack 2 5; ack 3 2; drag 0 final; end 1; ack 2 6; \
        steps -1,0; ack 3 3";
    assert_eq!(run.lines.join("; "), expected);
}
