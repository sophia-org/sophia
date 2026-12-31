//! Type into a real application route while the picker has no focus lease.
use super::*;
use crate::live_session::tests::launcher_input_routing::route_focused_overlay;
use sophia_engine::{InputFocusState, LauncherCapture};

fn key(device: u64, keycode: u32, pressed: bool) -> InputEventPacket {
    InputEventPacket {
        device: DeviceId::from_raw(device),
        ..coordination::input(InputEventKind::Key { keycode, pressed })
    }
}

#[test]
fn an_accepted_opening_withholds_the_first_letter() {
    let mut h = picker();
    let mut keyboard = coordination::keyboard();
    let mut capture = LauncherCapture::default();
    let surface = SurfaceId::new(13, 1);
    let app = [CommittedSurfaceState {
        surface,
        committed_generation: 1,
        geometry: Rect {
            x: 0,
            y: 0,
            width: 64,
            height: 32,
        },
        content: SurfaceContentSet::singleton(BufferSource::CpuBuffer { handle: 1 }, output().size),
        damage: Region::empty(),
    }];
    let mut focus = InputFocusState::new();
    let letter = key(1, 30, true);
    focus.focus_surface(letter.seat, surface, &app);
    assert!(h.catalog.queue_open(output().id));
    coordination::capture(&mut h, &mut capture, &mut keyboard);
    let (report, delivered) = route_focused_overlay(
        vec![letter],
        &mut capture,
        &mut keyboard,
        &mut Default::default(),
        &focus,
        &app,
    );
    assert!(report.launcher_events.is_empty());
    assert!(delivered.is_empty(), "early letter reached {delivered:?}");
}
