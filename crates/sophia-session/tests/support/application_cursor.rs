//! The cursor over an application's surface: what a still pointer is over,
//! which answers are used, and what is installed.
use super::*;
use application_cursor::{
    ApplicationCursor, PresentedCursorTarget, PresentedPointerFacts, install_cursor,
    presented_cursor_target,
};
use sophia_protocol::{
    AuthorityCursorAppearance, AuthorityPointerCursor, AuthorityPointerCursorContext,
};

const SEAT: SeatId = SeatId::from_raw(1);

fn under(
    scene: &sophia_backend_live::LivePresentedInputProjection,
    layout: &PersistentLiveLayout,
    leases: &ApplicationRouteLeaseState,
    x: f64,
) -> Option<PresentedCursorTarget> {
    presented_cursor_target(&PresentedPointerFacts {
        seat: SEAT,
        device: sophia_protocol::DeviceId::from_raw(1),
        position: Point { x, y: 10.0 },
        layers: &scene.layers,
        chrome_targets: &scene.chrome_targets,
        chrome_occlusion: scene.chrome_occlusion,
        descriptor_targets: &scene.descriptor_targets,
        descriptor_occlusion: scene.descriptor_occlusion,
        content: &scene.content,
        client_routes: &layout.client_routes,
        leases,
    })
}

fn says(
    surface: SurfaceId,
    generation: u64,
    identity: u64,
    appearance: AuthorityCursorAppearance,
) -> AuthorityPointerCursor {
    AuthorityPointerCursor {
        context: AuthorityPointerCursorContext {
            seat: SEAT,
            surface,
            generation,
        },
        identity,
        appearance,
    }
}

fn themed(name: &'static str) -> Option<sophia_engine::CursorAsset> {
    sophia_renderer_live::resolve_application_cursor("x11-core", 24, name, 0)
}

/// The pointer does not move. The scene under it does: one application's
/// surface is replaced by another's, then covered by chrome, then uncovered.
/// Each time the surface now presented there is found, with nothing routed.
#[test]
fn a_still_pointer_is_over_whatever_application_is_now_presented_under_it() {
    let mut layout = PersistentLiveLayout::default();
    let (a, b) = (SurfaceId::new(101, 1), SurfaceId::new(102, 1));
    let first = add_surface(&mut layout, a, admission(1, 4), 0);
    let second = add_surface(&mut layout, b, admission(2, 4), 0);
    let leases = ApplicationRouteLeaseState::default();
    let base = sophia_engine::x11_core_left_ptr_cursor(0);
    let mut cursor = ApplicationCursor::default();

    let mut scene = projection(vec![first]);
    let over_a = under(&scene, &layout, &leases, 50.0).expect("A is under the pointer");
    assert_eq!(
        (over_a.surface, over_a.local),
        (a, Point { x: 50.0, y: 10.0 })
    );
    cursor.observe(Some(over_a));
    let (for_a, _) = cursor.untold(false).expect("A's authority is asked");
    cursor.told(for_a, over_a.local);
    assert!(cursor.answer(
        &says(a, for_a, 9, AuthorityCursorAppearance::Named("hand2")),
        themed
    ));
    assert_eq!(
        cursor.desired(&base),
        &sophia_engine::x11_core_hand2_cursor(0)
    );
    // The same scene again: the same target and point, and nothing to ask.
    cursor.observe(under(&scene, &layout, &leases, 50.0));
    assert_eq!(cursor.untold(false), None);
    assert_eq!(
        cursor.desired(&base),
        &sophia_engine::x11_core_hand2_cursor(0)
    );

    // A to B, with the pointer still.
    scene.layers = vec![second];
    let over_b = under(&scene, &layout, &leases, 50.0).expect("B is under the pointer now");
    assert_eq!(over_b.surface, b);
    cursor.observe(Some(over_b));
    assert_eq!(
        cursor.desired(&base),
        &base,
        "A's hand does not show over B"
    );
    let (for_b, asked) = cursor.untold(false).expect("B's authority is asked");
    assert_ne!(for_b, for_a);
    assert_eq!(asked.surface, b);
    cursor.told(for_b, over_b.local);
    // A's authority answers late, for the visit that is over.
    assert!(!cursor.answer(
        &says(a, for_a, 9, AuthorityCursorAppearance::Named("hand2")),
        themed
    ));
    assert_eq!(cursor.desired(&base), &base);

    // Chrome covers the point: no application's cursor.
    scene.chrome_occlusion = Some(Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    });
    assert_eq!(under(&scene, &layout, &leases, 50.0), None);
    cursor.observe(None);
    assert_eq!(cursor.untold(false), None);
    assert!(!cursor.answer(
        &says(b, for_b, 3, AuthorityCursorAppearance::Named("hand2")),
        themed
    ));
    // Chrome to B, still without motion: a fresh context.
    scene.chrome_occlusion = None;
    cursor.observe(under(&scene, &layout, &leases, 50.0));
    let (again, _) = cursor.untold(false).expect("B is asked afresh");
    assert_ne!(again, for_b);

    // A surface no admitted client owns is no application's.
    let mut stray = scene.layers[0].clone();
    stray.surface = SurfaceId::new(999, 1);
    scene.layers = vec![stray];
    assert_eq!(under(&scene, &layout, &leases, 50.0), None);
}

/// A grab the router would honour keeps its routed target for the cursor:
/// the surface under the pointer when it is the grabbing client's, the
/// grab's own surface otherwise. The lookup changes nothing about the lease,
/// and a lease that is not ready, not its owner's or out of scope gives no
/// application cursor.
#[test]
fn a_ready_grab_keeps_its_routed_target_and_a_doubtful_lease_gives_none() {
    let mut layout = PersistentLiveLayout::default();
    let (anchor, sibling, foreign) = (
        SurfaceId::new(101, 1),
        SurfaceId::new(102, 1),
        SurfaceId::new(103, 1),
    );
    let own = admission(1, 4);
    let scene = projection(vec![
        add_surface(&mut layout, anchor, own, 0),
        add_surface(&mut layout, sibling, admission(2, 4), 100),
        add_surface(&mut layout, foreign, admission(3, 5), 200),
    ]);
    let mut leases = ApplicationRouteLeaseState::default();
    let lease = bound_lease(&mut leases, anchor, own);
    assert_eq!(
        leases.routing_readiness(SEAT),
        Some(ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation)
    );
    // Inside the grabbing client's own surface.
    assert_eq!(
        under(&scene, &layout, &leases, 50.0).map(|t| t.surface),
        Some(anchor)
    );
    // Over another client in the same namespace: the grab's surface, with
    // the point in its coordinates.
    let outside = under(&scene, &layout, &leases, 150.0).expect("the grab routes to its anchor");
    assert_eq!((outside.surface, outside.local.x), (anchor, 150.0));
    // Over another namespace, outside the lease's scope.
    assert_eq!(under(&scene, &layout, &leases, 250.0), None);
    assert_eq!(
        leases.lease(SEAT),
        Some(lease),
        "the lookup left the lease as it was"
    );

    // Releasing: no application cursor, and no fresh selection either.
    leases.request_release(SEAT, 1).unwrap();
    assert_ne!(
        leases.routing_readiness(SEAT),
        Some(ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation)
    );
    assert_eq!(under(&scene, &layout, &leases, 50.0), None);
}

/// Answers are used only for the visit they were asked for. A to B and back
/// to A is a third visit; what A said on the first does not show on it.
#[test]
fn only_the_current_visits_answer_is_shown() {
    let base = sophia_engine::x11_core_left_ptr_cursor(0);
    let at = |surface, x: f64| PresentedCursorTarget {
        seat: SEAT,
        device: sophia_protocol::DeviceId::from_raw(1),
        surface,
        global: Point { x, y: 0.0 },
        local: Point { x, y: 0.0 },
    };
    let (a, b) = (SurfaceId::new(1, 1), SurfaceId::new(2, 1));
    let hand = || AuthorityCursorAppearance::Named("hand2");
    let mut cursor = ApplicationCursor::default();
    assert!(
        !cursor.answer(&says(a, 0, 1, hand()), themed),
        "nothing was asked"
    );

    cursor.observe(Some(at(a, 1.0)));
    let (first, _) = cursor.untold(true).unwrap();
    // The ingress refused the query: it is still owed, and still the latest.
    assert_eq!(
        cursor.untold(true).map(|(generation, _)| generation),
        Some(first)
    );
    cursor.told(first, Point { x: 1.0, y: 0.0 });
    assert_eq!(cursor.untold(true), None);
    cursor.observe(Some(at(b, 1.0)));
    let (second, _) = cursor.untold(true).unwrap();
    cursor.told(second, Point { x: 1.0, y: 0.0 });
    cursor.observe(Some(at(a, 1.0)));
    let (third, _) = cursor.untold(true).unwrap();
    assert!(first != second && second != third && first != third);
    cursor.told(first, Point { x: 1.0, y: 0.0 });
    assert!(
        cursor.untold(true).is_some(),
        "an old query's acceptance tells nothing current"
    );
    cursor.told(third, Point { x: 1.0, y: 0.0 });
    for stale in [
        says(a, first, 1, hand()),
        says(b, second, 1, hand()),
        says(b, third, 1, hand()),
    ] {
        assert!(!cursor.answer(&stale, themed));
        assert_eq!(cursor.desired(&base), &base);
    }
    let other_seat = AuthorityPointerCursor {
        context: AuthorityPointerCursorContext {
            seat: SeatId::from_raw(2),
            surface: a,
            generation: third,
        },
        identity: 1,
        appearance: hand(),
    };
    assert!(!cursor.answer(&other_seat, themed));
    assert!(cursor.answer(&says(a, third, 1, hand()), themed));
    assert_ne!(cursor.desired(&base), &base);
    // A cursor the authority cannot describe, a grab's own for one: the
    // configured cursor, not the hand that was showing.
    assert!(cursor.answer(
        &says(a, third, 0, AuthorityCursorAppearance::Unresolved),
        themed
    ));
    assert_eq!(cursor.desired(&base), &base);
    // A role the theme cannot draw: the configured cursor as well.
    assert!(cursor.answer(
        &says(a, third, 2, AuthorityCursorAppearance::Named("xterm")),
        themed
    ));
    assert_eq!(cursor.desired(&base), &base);

    // Motion inside the surface is the authority's to follow: nothing is
    // asked while it moves. At rest the point is repaired once, in the same
    // generation, because the last motion may have been coalesced away.
    cursor.observe(Some(at(a, 40.0)));
    assert_eq!(cursor.untold(true), None);
    let (repair, target) = cursor.untold(false).expect("the resting point is told");
    assert_eq!((repair, target.local.x), (third, 40.0));
    cursor.told(repair, target.local);
    assert_eq!(cursor.untold(false), None);

    // Protected state: everything is dropped, and coming back is a new
    // visit that an answer from before the lock cannot satisfy.
    assert!(cursor.answer(&says(a, third, 1, hand()), themed));
    cursor.clear();
    assert_eq!(cursor.desired(&base), &base);
    assert!(!cursor.answer(&says(a, third, 1, hand()), themed));
    cursor.observe(Some(at(a, 40.0)));
    let (restored, _) = cursor.untold(false).unwrap();
    assert_ne!(restored, third);
    assert_eq!(
        cursor.desired(&base),
        &base,
        "shown again only once answered again"
    );
    assert!(cursor.answer(&says(a, restored, 1, hand()), themed));
    assert_ne!(cursor.desired(&base), &base);
}

/// What is installed, by its pixels and hotspot: the hand over a link, the
/// arrow after it, an application's own image, and the configured cursor in
/// both the scene and the hardware when the hardware declines one.
#[test]
fn the_installed_asset_follows_the_application_and_a_refusal_restores_the_base() {
    let base = sophia_engine::x11_core_left_ptr_cursor(0);
    let surface = SurfaceId::new(1, 1);
    let mut scene = LiveProductionCpuScene::new(Size {
        width: 64,
        height: 64,
    });
    let mut hardware = Vec::new();
    let mut cursor = ApplicationCursor::default();
    cursor.observe(Some(PresentedCursorTarget {
        seat: SEAT,
        device: sophia_protocol::DeviceId::from_raw(1),
        surface,
        global: Point::default(),
        local: Point::default(),
    }));
    let (generation, _) = cursor.untold(false).unwrap();
    let install = |cursor: &ApplicationCursor,
                   scene: &mut LiveProductionCpuScene,
                   hardware: &mut Vec<sophia_engine::CursorAsset>,
                   declines: bool| {
        let mut native = |asset: sophia_engine::CursorAsset| {
            if declines && asset != base {
                return Err("the cursor plane is too small".into());
            }
            hardware.push(asset);
            Ok(())
        };
        install_cursor(scene, cursor.desired(&base), &base, Some(&mut native))
    };

    assert!(cursor.answer(
        &says(
            surface,
            generation,
            1,
            AuthorityCursorAppearance::Named("hand2")
        ),
        themed
    ));
    install(&cursor, &mut scene, &mut hardware, false).unwrap();
    let hand = scene.cursor_asset().clone();
    assert_eq!(
        ((hand.width(), hand.height()), hand.hotspot()),
        ((16, 16), (0, 1))
    );
    assert_eq!(
        &hand.pixels()[(16 + 1) * 4..][..4],
        [0, 0, 0, 0xff],
        "the hand's outline"
    );
    assert_eq!(hardware.last(), Some(&hand));

    assert!(cursor.answer(
        &says(
            surface,
            generation,
            2,
            AuthorityCursorAppearance::Named("left_ptr")
        ),
        themed
    ));
    install(&cursor, &mut scene, &mut hardware, false).unwrap();
    let arrow = scene.cursor_asset().clone();
    assert_eq!(
        ((arrow.width(), arrow.height()), arrow.hotspot()),
        ((10, 16), (1, 1))
    );
    assert_ne!(arrow.pixels(), hand.pixels());
    assert_eq!(hardware.last(), Some(&arrow));

    // An application's own image, premultiplied and with its hotspot.
    let image = std::sync::Arc::new(sophia_protocol::AuthorityCursorImage {
        width: 2,
        height: 1,
        hotspot_x: 1,
        hotspot_y: 0,
        premultiplied_bgra: vec![0x10, 0x20, 0x30, 0x80, 0, 0, 0, 0],
    });
    assert!(cursor.answer(
        &says(
            surface,
            generation,
            3,
            AuthorityCursorAppearance::Image(image)
        ),
        themed
    ));
    install(&cursor, &mut scene, &mut hardware, false).unwrap();
    assert_eq!(scene.cursor_asset().hotspot(), (1, 0));
    assert_eq!(
        scene.cursor_asset().pixels(),
        [0x10, 0x20, 0x30, 0x80, 0, 0, 0, 0]
    );

    // The hardware declines the hand: the configured cursor in both places.
    assert!(cursor.answer(
        &says(
            surface,
            generation,
            1,
            AuthorityCursorAppearance::Named("hand2")
        ),
        themed
    ));
    assert!(install(&cursor, &mut scene, &mut hardware, true).is_err());
    assert_eq!(scene.cursor_asset(), &base);
    assert_eq!(hardware.last(), Some(&base));
    // And it is not offered again, though the application still asks for it.
    cursor.refuse();
    assert_eq!(cursor.desired(&base), &base);
    assert!(cursor.answer(
        &says(
            surface,
            generation,
            2,
            AuthorityCursorAppearance::Named("left_ptr")
        ),
        themed
    ));
    assert_eq!(cursor.desired(&base), &arrow);
    assert!(cursor.answer(
        &says(
            surface,
            generation,
            1,
            AuthorityCursorAppearance::Named("hand2")
        ),
        themed
    ));
    assert_eq!(cursor.desired(&base), &base);
}

/// The router says where each pass's last motion went, from the routing it
/// did: the application surface and point it authorized, held back for the
/// frame or not, or no application at all. A pass with no motion says
/// nothing, and the still-pointer lookup is what answers then.
#[test]
fn the_router_reports_the_application_its_last_motion_was_routed_to() {
    let device = sophia_protocol::DeviceId::from_raw(1);
    let routed = |events| {
        let mut coalescer = sophia_engine::RoutedInputCoalescer::new();
        let (report, sent) = route_pointer_batch(events, &mut coalescer, false, &mut 1);
        (report.pointer_cursor_target, sent.len())
    };
    let motion = |serial, x| event(serial, InputEventKind::PointerMotion, x);
    let target = |cursor: Option<(_, Option<PresentedCursorTarget>)>| {
        let (from, target) = cursor.expect("motion was seen");
        assert_eq!(from, device);
        target.map(|target| (target.surface, target.local.x))
    };
    // Each motion is an offset from the middle of a 300-wide output, x = 150.
    // Held for the frame, so nothing was sent, and reported all the same.
    let (cursor, sent) = routed(vec![motion(1, -100.0)]);
    assert_eq!(
        (target(cursor), sent),
        (Some((SurfaceId::new(201, 1), 50.0)), 0)
    );
    // The last motion of the pass decides the point.
    let (cursor, _) = routed(vec![motion(1, -100.0), motion(2, -80.0)]);
    assert_eq!(target(cursor), Some((SurfaceId::new(201, 1), 70.0)));
    let (cursor, _) = routed(vec![motion(1, 10.0)]);
    assert_eq!(target(cursor), Some((SurfaceId::new(202, 1), 60.0)));
    // Over nothing: seen, and no application's.
    let (cursor, _) = routed(vec![motion(1, 100.0)]);
    assert_eq!(target(cursor), None);
    // No motion in the pass: nothing said.
    let press = InputEventKind::PointerButton {
        button: 272,
        pressed: true,
    };
    assert_eq!(routed(vec![event(1, press, 50.0)]).0, None);
}
