use super::*;
use application_cursor::{CursorPass, PresentedPointerFacts, presented_cursor_target};
use sophia_x_authority::XServerFrontendDragTargets;
use x_frontend::portal::LiveDragTargets;

#[test]
fn xdnd_sees_only_the_presented_hit_at_the_actual_pointer() {
    let mut layout = PersistentLiveLayout::default();
    let first = SurfaceId::new(17, 1);
    let second = SurfaceId::new(19, 2);
    let a = add_surface(&mut layout, first, admission(1, 4), -50);
    let b = add_surface(&mut layout, second, admission(2, 6), -50);
    let targets = LiveDragTargets::default();
    let leases = ApplicationRouteLeaseState::default();
    let over = |layer, cover| {
        let s = projection(vec![layer]);
        let facts = CursorPass {
            protected: false,
            taken: false,
            scene: (Some(s.output), s.epoch, None, false),
            motion_held: false,
        };
        targets.observe(true, &facts, || {
            presented_cursor_target(&PresentedPointerFacts {
                seat: SeatId::from_raw(1),
                device: sophia_protocol::DeviceId::from_raw(1),
                position: Point { x: -0.1, y: 20.9 },
                output: Some(s.output),
                revision: s.epoch,
                layers: &s.layers,
                chrome_targets: &[],
                chrome_occlusion: cover,
                descriptor_targets: &[],
                descriptor_occlusion: None,
                content: &[],
                client_routes: &layout.client_routes,
                leases: &leases,
            })
        });
    };
    assert_eq!(targets.presented_surface_at(-1, 20), None);
    over(a, None);
    assert_eq!(targets.presented_surface_at(-1, 20), Some(first));
    assert_eq!(targets.presented_surface_at(0, 20), None);
    assert_eq!(targets.presented_surface_at(-1, 21), None);
    over(b.clone(), None);
    assert_eq!(targets.presented_surface_at(-1, 20), Some(second));
    over(b.clone(), Some(b.geometry));
    assert_eq!(targets.presented_surface_at(-1, 20), None);
    over(b, None);
    targets.clear();
    assert_eq!(targets.presented_surface_at(-1, 20), None);
}

#[test]
fn xdnd_withdraws_the_hit_during_a_grab_capture_or_input_barrier() {
    let targets = LiveDragTargets::default();
    let surface = SurfaceId::new(1, 1);
    let seat = SeatId::from_raw(1);
    let grab = bound_lease(
        &mut ApplicationRouteLeaseState::default(),
        surface,
        admission(1, 2),
    );
    let ready = || CursorPass {
        protected: false,
        taken: false,
        scene: (Some(OutputId::from_raw(1)), 1, None, false),
        motion_held: false,
    };
    for i in 0..7 {
        targets.observe(true, &ready(), || {
            Some(application_cursor::PresentedCursorTarget {
                seat,
                device: sophia_protocol::DeviceId::from_raw(1),
                surface,
                global: Point::default(),
                local: Point::default(),
            })
        });
        assert_eq!(targets.presented_surface_at(0, 0), Some(surface));
        let mut pass = ready();
        match i {
            0 => pass.protected = true,
            1 => pass.taken = true,
            2 => pass.motion_held = true,
            3 => pass.scene.0 = None,
            4 => pass.scene.1 = 0,
            5 => pass.scene.2 = Some(grab.identity),
            _ => {}
        }
        targets.observe(i != 6, &pass, || panic!("ineligible drag lookup {i}"));
        assert_eq!(targets.presented_surface_at(0, 0), None);
    }
}
