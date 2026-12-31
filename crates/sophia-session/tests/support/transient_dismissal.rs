//! A press closes an open popout wherever it lands, through Session's routing.
use super::*;
use crate::live_session::*;
use sophia_protocol::{
    ContentAllocationId, ContentGrant, ContentLogicalRect, ContentOutputId, ContentPixelRect,
};

const WIDTH: i32 = 300;

fn projection(
    output: u64,
    content: Vec<sophia_engine::PresentedContentBinding>,
) -> sophia_backend_live::LivePresentedInputProjection {
    sophia_backend_live::LivePresentedInputProjection {
        policy_publication: None,
        frame_completed: false,
        policy_visible: false,
        presented_keyboard: Default::default(),
        output: OutputId::from_raw(output),
        epoch: 13,
        layers: vec![],
        chrome_targets: vec![],
        chrome_occlusion: None,
        descriptor_targets: vec![],
        descriptor_occlusion: None,
        content,
        descriptor_projection: None,
        tab_occlusions: vec![],
    }
}

/// A bar's popout covers 0..100 on both axes of the first output.
pub(super) fn popout() -> sophia_engine::PresentedContentBinding {
    let allocation = ContentAllocationId {
        id: 5,
        generation: 2,
    };
    sophia_engine::PresentedContentBinding {
        grant: ContentGrant {
            connection_epoch: 4,
            content_grant_epoch: 9,
        },
        output: ContentOutputId {
            id: 1,
            generation: 1,
        },
        candidate_generation: 11,
        presentation_epoch: 13,
        interaction_generation: 1,
        transform: sophia_engine::PresentedContentTransform {
            viewport: Rect {
                x: 0,
                y: 0,
                width: WIDTH,
                height: 100,
            },
            layout_generation: 1,
        },
        authority_current: true,
        targets: vec![],
        popouts: vec![sophia_engine::PresentedContentPopout {
            allocation,
            parent: ContentAllocationId {
                id: 4,
                generation: 1,
            },
            surface_index: 1,
        }],
        allocations: vec![(
            allocation,
            ContentLogicalRect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            ContentPixelRect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
        )],
    }
}

#[test]
fn an_outside_press_on_any_output_dismisses_the_popout() {
    let scenes = [projection(1, vec![popout()]), projection(2, vec![])];
    let outputs = scenes
        .each_ref()
        .map(|scene| sophia_engine::HeadlessOutput {
            id: scene.output,
            size: Size {
                width: WIDTH,
                height: 100,
            },
            scale: 1,
        });
    for (output, x) in [(1, 200.0), (2, 500.0)] {
        let mut pointer =
            sophia_engine::OutputUnionPointerState::with_raw_to_logical_offset(Point::default());
        pointer.set_output_bounds(
            [0, WIDTH]
                .map(|x| Rect {
                    x,
                    y: 0,
                    width: WIDTH,
                    height: 100,
                })
                .to_vec(),
        );
        let press = InputEventPacket {
            serial: 1,
            seat: SeatId::from_raw(1),
            device: DeviceId::from_raw(1),
            time_msec: 1,
            kind: InputEventKind::PointerButton {
                button: sophia_engine::CHROME_PRIMARY_BUTTON,
                pressed: true,
            },
            global_position: Some(Point { x, y: 50.0 }),
            target_surface: None,
            local_position: None,
        };
        let (sender, receiver) = sync_channel(8);
        let (mut repeat, keymap) = test_key_repeat_parts();
        let report = route_input_events_with_launcher(
            vec![press],
            &InputFocusState::new(),
            &[],
            &[],
            &Default::default(),
            &Default::default(),
            &sender,
            &mut FrontendKeyMapper::new(),
            &mut repeat,
            &keymap,
            &mut SessionClientKeyState::default(),
            &mut EmergencyChordState::awaiting_arm(),
            &mut VirtualTerminalChordState::default(),
            &mut PhysicalKeyboardCoverage::default(),
            None,
            &mut pointer,
            true,
            false,
            false,
            PhysicalInputRoutingMode::Full,
            &mut 1,
            10,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(&mut sophia_engine::ContentCaptureState::default()),
            None,
            Some(scenes[0].output),
            scenes[0].epoch,
            Some(&scenes),
            Some(&outputs),
            None,
            None,
            None,
            &mut sophia_engine::RoutedInputCoalescer::new(),
            true,
            &mut None,
            std::time::Duration::ZERO,
            None,
        )
        .unwrap();
        assert_eq!(pointer.output_index(), Some(output - 1));
        assert_eq!(receiver.try_iter().count(), 0, "no application sees it");
        assert_eq!(
            report.content_dismissals.len(),
            1,
            "a press on output {output}"
        );
        assert_eq!(report.content_dismissals[0].grant, popout().grant);
    }
}
