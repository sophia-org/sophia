//! The cursor over an application's surface: what a still pointer is over,
//! which answers are used, and what is installed.
use super::*;
use application_cursor::{
    ApplicationCursor, CursorInstall, CursorPass, CursorService, PresentedCursorTarget,
    PresentedPointerFacts, install_cursor, presented_cursor_target,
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
    under_from(scene, layout, leases, x, 1, scene.output)
}

pub(super) fn under_from(
    scene: &sophia_backend_live::LivePresentedInputProjection,
    layout: &PersistentLiveLayout,
    leases: &ApplicationRouteLeaseState,
    x: f64,
    device: u64,
    output: OutputId,
) -> Option<PresentedCursorTarget> {
    presented_cursor_target(&PresentedPointerFacts {
        seat: SEAT,
        device: sophia_protocol::DeviceId::from_raw(device),
        position: Point { x, y: 10.0 },
        output: Some(output),
        revision: scene.epoch,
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
    cursor.observe(Some(over_a), false);
    let (for_a, _) = cursor.untold(false).expect("A's authority is asked");
    cursor.told(for_a, true);
    assert!(cursor.answer(
        &says(a, for_a, 9, AuthorityCursorAppearance::Named("hand2")),
        themed
    ));
    assert_eq!(
        cursor.desired(&base),
        &sophia_engine::x11_core_hand2_cursor(0)
    );
    // The same scene again: the same target and point, and nothing to ask.
    cursor.observe(under(&scene, &layout, &leases, 50.0), false);
    assert_eq!(cursor.untold(false), None);
    assert_eq!(
        cursor.desired(&base),
        &sophia_engine::x11_core_hand2_cursor(0)
    );

    // A to B, with the pointer still.
    scene.layers = vec![second];
    let over_b = under(&scene, &layout, &leases, 50.0).expect("B is under the pointer now");
    assert_eq!(over_b.surface, b);
    cursor.observe(Some(over_b), false);
    assert_eq!(
        cursor.desired(&base),
        &base,
        "A's hand does not show over B"
    );
    let (for_b, asked) = cursor.untold(false).expect("B's authority is asked");
    assert_ne!(for_b, for_a);
    assert_eq!(asked.surface, b);
    cursor.told(for_b, true);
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
    cursor.observe(None, false);
    assert_eq!(cursor.untold(false), None);
    assert!(!cursor.answer(
        &says(b, for_b, 3, AuthorityCursorAppearance::Named("hand2")),
        themed
    ));
    // Chrome to B, still without motion: a fresh context.
    scene.chrome_occlusion = None;
    cursor.observe(under(&scene, &layout, &leases, 50.0), false);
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

    cursor.observe(Some(at(a, 1.0)), true);
    let (first, _) = cursor.untold(false).unwrap();
    // The ingress refused the query: it is still owed, and still the latest.
    assert_eq!(
        cursor.untold(false).map(|(generation, _)| generation),
        Some(first)
    );
    cursor.told(first, false);
    assert_eq!(cursor.untold(false), None);
    cursor.observe(Some(at(b, 1.0)), true);
    let (second, _) = cursor.untold(false).unwrap();
    cursor.told(second, false);
    cursor.observe(Some(at(a, 1.0)), true);
    let (third, _) = cursor.untold(false).unwrap();
    assert!(first != second && second != third && first != third);
    cursor.told(first, true);
    assert!(
        cursor.untold(false).is_some(),
        "an old query's acceptance tells nothing current"
    );
    cursor.told(third, false);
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
    // asked while it moves or while motion is still held back.
    cursor.observe(Some(at(a, 40.0)), true);
    assert_eq!(cursor.untold(false), None);
    // The query was made at x = 1. Motion to 40 was delivered; the motion
    // back to 1 may have been dropped. The point is where the query left
    // it, and the authority may not be: it is told again all the same.
    cursor.observe(Some(at(a, 1.0)), true);
    assert_eq!(cursor.untold(false), None);
    let (repair, target) = cursor.untold(true).expect("the resting point is told");
    assert_eq!(
        (repair, target.local.x),
        (third, 1.0),
        "the same visit, the final point"
    );
    // Refused for lack of room: still owed.
    assert!(cursor.untold(true).is_some());
    cursor.told(repair, true);
    assert_eq!(cursor.untold(true), None, "once per rest");
    // A still pointer whose point in the surface changed under it.
    cursor.observe(Some(at(a, 7.0)), false);
    assert_eq!(
        cursor.untold(true).map(|(_, target)| target.local.x),
        Some(7.0)
    );
    cursor.told(third, true);

    // Protected state: everything is dropped, and coming back is a new
    // visit that an answer from before the lock cannot satisfy.
    assert!(cursor.answer(&says(a, third, 1, hand()), themed));
    cursor.clear();
    assert_eq!(cursor.desired(&base), &base);
    assert!(!cursor.answer(&says(a, third, 1, hand()), themed));
    cursor.observe(Some(at(a, 40.0)), false);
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
    cursor.observe(
        Some(PresentedCursorTarget {
            seat: SEAT,
            device: sophia_protocol::DeviceId::from_raw(1),
            surface,
            global: Point::default(),
            local: Point::default(),
        }),
        false,
    );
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
    assert!(matches!(
        install(&cursor, &mut scene, &mut hardware, false),
        CursorInstall::Installed
    ));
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
    assert!(matches!(
        install(&cursor, &mut scene, &mut hardware, false),
        CursorInstall::Installed
    ));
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
    assert!(matches!(
        install(&cursor, &mut scene, &mut hardware, false),
        CursorInstall::Installed
    ));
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
    assert!(matches!(
        install(&cursor, &mut scene, &mut hardware, true),
        CursorInstall::FellBack(_)
    ));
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
    // A to B inside one drain: 50 in A, then 160, which is 60 in B.
    let (cursor, _) = routed(vec![motion(1, -100.0), motion(2, 10.0)]);
    assert_eq!(target(cursor), Some((SurfaceId::new(202, 1), 60.0)));
    // Past both: B covers [100, 200) and this ends at 250.
    let (cursor, _) = routed(vec![motion(1, -100.0), motion(2, 100.0)]);
    assert_eq!(target(cursor), None);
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

/// A still grab is the router's to authorize. On the wrong output, from a
/// device that did not begin it, or with its anchor no longer presented, it
/// gives no application cursor, though a surface of the grabbing client's
/// namespace is under the pointer.
#[test]
fn a_still_grab_needs_its_output_its_device_and_its_presented_anchor() {
    let mut layout = PersistentLiveLayout::default();
    let (anchor, sibling) = (SurfaceId::new(101, 1), SurfaceId::new(102, 1));
    let own = admission(1, 4);
    let first = add_surface(&mut layout, anchor, own, 0);
    let second = add_surface(&mut layout, sibling, admission(2, 4), 100);
    let scene = projection(vec![first, second.clone()]);
    let mut leases = ApplicationRouteLeaseState::default();
    let lease = leases
        .begin_provisional(ApplicationRouteLeaseCandidate {
            seat: SEAT,
            origin: sophia_engine::ApplicationRouteLeaseOrigin::ExplicitPointer,
            target_surface: anchor,
            admission: own.client_id,
            scope: ApplicationRouteScope {
                profile: own.namespace.profile,
                authority: own.namespace.id,
            },
            authority_session_epoch: 1,
            binding: ApplicationRouteLeaseBinding::Bound {
                output: scene.output,
                revision: 1,
            },
            initiating_device: Some(sophia_protocol::DeviceId::from_raw(1)),
            initiating_button: None,
        })
        .unwrap();
    let lease = leases
        .confirm(lease.identity, anchor, own.client_id, 1)
        .unwrap();
    let over_sibling = 150.0;
    assert_eq!(
        under_from(&scene, &layout, &leases, over_sibling, 1, scene.output).map(|t| t.surface),
        Some(anchor),
        "the grab as the router would route it"
    );
    assert_eq!(
        under_from(&scene, &layout, &leases, over_sibling, 2, scene.output),
        None,
        "another device"
    );
    assert_eq!(
        under_from(
            &scene,
            &layout,
            &leases,
            over_sibling,
            1,
            OutputId::from_raw(2)
        ),
        None,
        "another output"
    );
    let without_anchor = projection(vec![second]);
    assert_eq!(
        under_from(
            &without_anchor,
            &layout,
            &leases,
            over_sibling,
            1,
            scene.output
        ),
        None,
        "the anchor is not presented"
    );
    assert_eq!(
        leases.lease(SEAT),
        Some(lease),
        "nothing was recorded against the lease"
    );
}

/// The owner pass, over scripted facts. Precedence is applied after the
/// whole drain; a still pointer is looked up only when its own output's
/// scene or the lease changes; a visit ends when its surface stops being
/// presented; and nothing from an ended visit is used.
#[test]
fn the_owner_pass_decides_after_the_whole_drain_and_only_on_its_own_scene() {
    let base = sophia_engine::x11_core_left_ptr_cursor(0);
    let device = sophia_protocol::DeviceId::from_raw(1);
    let (a, b) = (SurfaceId::new(1, 1), SurfaceId::new(2, 1));
    let at = |surface| PresentedCursorTarget {
        seat: SEAT,
        device,
        surface,
        global: Point::default(),
        local: Point::default(),
    };
    let head = |output, revision| (Some(OutputId::from_raw(output)), revision, None, false);
    let facts = |scene, taken, protected| CursorPass {
        protected,
        taken,
        scene,
        motion_held: false,
    };
    let hand = |service: &mut CursorService, surface| {
        let (generation, _) = service.application.untold(true).expect("a visit");
        service.application.told(generation, true);
        service.application.answer(
            &says(
                surface,
                generation,
                1,
                AuthorityCursorAppearance::Named("hand2"),
            ),
            themed,
        )
    };
    let mut service = CursorService::default();
    let looked = std::cell::Cell::new(0);
    let count = &looked;
    let still = |target| {
        move || {
            count.set(count.get() + 1);
            target
        }
    };

    // Motion over A, and in the same drain something takes the pointer: a
    // press that starts a capture, say. The pass sees both and A's cursor
    // does not show, now or when A answers.
    service.routed(Some((device, Some(at(a)))));
    let (visit, _) = service.application.untold(false).unwrap();
    assert!(!service.pass(facts(head(1, 5), true, false), |_| true, still(None)));
    assert_eq!(service.application.surface(), None);
    assert!(!service.application.answer(
        &says(a, visit, 1, AuthorityCursorAppearance::Named("hand2")),
        themed
    ));
    assert_eq!(service.application.desired(&base), &base);
    assert_eq!(
        looked.get(),
        0,
        "nothing is looked up while the pointer is taken"
    );
    // The capture ends with the pointer still: A is found by the lookup.
    assert!(service.pass(
        facts(head(1, 5), false, false),
        |_| true,
        still(Some(at(a)))
    ));
    assert_eq!((service.application.surface(), looked.get()), (Some(a), 1));
    assert!(hand(&mut service, a));
    assert_ne!(service.application.desired(&base), &base);

    // Nothing changed on the pointer's output: no lookup. The revision the
    // pass is given is that output's own, so a change on another head does
    // not arrive here at all.
    assert!(service.pass(facts(head(1, 5), false, false), |_| true, still(None)));
    assert_eq!((service.application.surface(), looked.get()), (Some(a), 1));
    // The pointer's own output changed: looked up again, and B is there.
    assert!(service.pass(
        facts(head(1, 6), false, false),
        |_| true,
        still(Some(at(b)))
    ));
    assert_eq!((service.application.surface(), looked.get()), (Some(b), 2));
    assert_eq!(
        service.application.desired(&base),
        &base,
        "A's hand is not B's"
    );
    assert!(hand(&mut service, b));
    // The pointer moved to another head with the same revision number.
    assert!(service.pass(facts(head(2, 6), false, false), |_| true, still(None)));
    assert_eq!((service.application.surface(), looked.get()), (None, 3));

    // B again, then hidden or destroyed with no revision seen to change:
    // the visit ends, what is there now is looked up, and B's late answer
    // is not used.
    assert!(service.pass(
        facts(head(1, 7), false, false),
        |_| true,
        still(Some(at(b)))
    ));
    assert!(hand(&mut service, b));
    let (ended, _) = (service.application.untold(false), ());
    assert_eq!(ended, None);
    assert!(service.pass(
        facts(head(1, 7), false, false),
        |surface| surface != b,
        still(None)
    ));
    assert_eq!((service.application.surface(), looked.get()), (None, 5));
    assert_eq!(service.application.desired(&base), &base);

    // Lock, a lost seat or a routing mode that gives applications nothing.
    assert!(service.pass(
        facts(head(1, 8), false, false),
        |_| true,
        still(Some(at(a)))
    ));
    assert!(hand(&mut service, a));
    service.pass(facts(head(1, 8), false, true), |_| true, still(Some(at(a))));
    assert_eq!(service.application.desired(&base), &base);
    assert_eq!(looked.get(), 6, "nothing is looked up while protected");
    // Restored: a new visit, shown only once it is answered again.
    service.pass(
        facts(head(1, 8), false, false),
        |_| true,
        still(Some(at(a))),
    );
    assert_eq!((service.application.surface(), looked.get()), (Some(a), 7));
    assert_eq!(service.application.desired(&base), &base);

    // Motion this pass, or motion still held for the frame, is not rest.
    service.routed(Some((device, Some(at(a)))));
    assert!(!service.pass(facts(head(1, 8), false, false), |_| true, still(None)));
    let mut held = facts(head(1, 8), false, false);
    held.motion_held = true;
    assert!(!service.pass(held, |_| true, still(None)));
    assert_eq!(looked.get(), 7);
}

/// A theme change draws the showing role again at once, even when the
/// arrow did not change; an application's own image is not the theme's.
#[test]
fn a_new_theme_redraws_the_role_that_is_showing() {
    let base = sophia_engine::x11_core_left_ptr_cursor(0);
    let surface = SurfaceId::new(1, 1);
    let mut cursor = ApplicationCursor::default();
    cursor.observe(
        Some(PresentedCursorTarget {
            seat: SEAT,
            device: sophia_protocol::DeviceId::from_raw(1),
            surface,
            global: Point::default(),
            local: Point::default(),
        }),
        false,
    );
    let (generation, _) = cursor.untold(false).unwrap();
    let other_hand = sophia_engine::CursorAsset::new(1, 1, 0, 0, 0, vec![0xff; 4]).unwrap();
    assert!(cursor.answer(
        &says(
            surface,
            generation,
            1,
            AuthorityCursorAppearance::Named("hand2")
        ),
        themed
    ));
    assert_eq!(
        cursor.desired(&base),
        &sophia_engine::x11_core_hand2_cursor(0)
    );
    cursor.retheme(|name| (name == "hand2").then(|| other_hand.clone()));
    assert_eq!(
        cursor.desired(&base),
        &other_hand,
        "without waiting for another answer"
    );
    // The new theme cannot draw the role: the configured cursor.
    cursor.retheme(|_| None);
    assert_eq!(cursor.desired(&base), &base);

    let image = std::sync::Arc::new(sophia_protocol::AuthorityCursorImage {
        width: 1,
        height: 1,
        hotspot_x: 0,
        hotspot_y: 0,
        premultiplied_bgra: vec![1, 2, 3, 0xff],
    });
    assert!(cursor.answer(
        &says(
            surface,
            generation,
            2,
            AuthorityCursorAppearance::Image(image)
        ),
        themed
    ));
    let own = cursor.desired(&base).clone();
    cursor.retheme(|_| panic!("an image is not a role"));
    assert_eq!(cursor.desired(&base), &own);
}

/// What the service records of an install. A declined asset is preflighted
/// by size where the hardware can say, is not retried pass after pass, and
/// is offered again only when the hardware is reconfigured. A refusal the
/// configured asset could not be restored after is kept apart: what the
/// hardware shows is then unknown.
#[test]
fn a_declined_asset_is_not_retried_until_the_hardware_is_reconfigured() {
    let base = sophia_engine::x11_core_left_ptr_cursor(0);
    let hand = sophia_engine::x11_core_hand2_cursor(0);
    let surface = SurfaceId::new(1, 1);
    let mut service = CursorService::default();
    let mut scene = LiveProductionCpuScene::new(Size {
        width: 64,
        height: 64,
    });
    let visit = |service: &mut CursorService| {
        service.pass(
            CursorPass {
                protected: false,
                taken: false,
                scene: (None, 1, None, false),
                motion_held: false,
            },
            |_| true,
            || {
                Some(PresentedCursorTarget {
                    seat: SEAT,
                    device: sophia_protocol::DeviceId::from_raw(1),
                    surface,
                    global: Point::default(),
                    local: Point::default(),
                })
            },
        );
        let (generation, _) = service.application.untold(true).unwrap();
        assert!(service.application.answer(
            &says(
                surface,
                generation,
                1,
                AuthorityCursorAppearance::Named("hand2")
            ),
            themed
        ));
    };
    let any = |_: &sophia_engine::CursorAsset| true;

    assert_eq!(
        service.wanted(&base, None, any),
        Some(base.clone()),
        "nothing installed yet"
    );
    let installed = install_cursor(&mut scene, &base, &base, None);
    assert_eq!(service.installed(base.clone(), &base, installed), None);
    assert_eq!(service.wanted(&base, None, any), None);
    visit(&mut service);

    // The hardware says beforehand that the hand is too large: untried.
    assert_eq!(
        service.wanted(&base, None, |asset| asset.width() <= 10),
        None
    );
    assert_eq!(
        service.wanted(&base, None, any),
        None,
        "and not offered after"
    );
    service.reconfigured();
    assert_eq!(service.wanted(&base, None, any), Some(hand.clone()));

    // Declined on upload, the configured asset restored on every head.
    let mut calls = Vec::new();
    let mut declines_hand = |asset: sophia_engine::CursorAsset| {
        calls.push(asset.clone());
        if asset == hand {
            Err("no room".into())
        } else {
            Ok(())
        }
    };
    let outcome = install_cursor(&mut scene, &hand, &base, Some(&mut declines_hand));
    assert!(matches!(outcome, CursorInstall::FellBack(_)));
    assert_eq!(scene.cursor_asset(), &base);
    assert_eq!(calls, [hand.clone(), base.clone()]);
    let report = service.installed(hand.clone(), &base, outcome).unwrap();
    assert!(
        report.starts_with("status=declined detail=no room"),
        "{report}"
    );
    assert!(!service.hardware_unknown);
    assert_eq!(
        service.wanted(&base, None, any),
        None,
        "not asked again every pass"
    );

    // A replacement native owner: its refusals are its own.
    service.reconfigured();
    assert_eq!(service.wanted(&base, None, any), Some(hand.clone()));
    // Declined, and the configured asset cannot be put back either: some
    // heads may show the hand. Both errors are kept and the state is
    // called unknown, not restored.
    let mut declines_all = |_: sophia_engine::CursorAsset| Err("head 2 gone".into());
    let outcome = install_cursor(&mut scene, &hand, &base, Some(&mut declines_all));
    assert!(matches!(
        outcome,
        CursorInstall::Unknown {
            restore: Some(_),
            ..
        }
    ));
    assert_eq!(
        scene.cursor_asset(),
        &base,
        "the scene at least is the configured one"
    );
    let report = service.installed(hand.clone(), &base, outcome).unwrap();
    assert_eq!(
        report,
        "status=hardware_unknown detail=head 2 gone restore=head 2 gone"
    );
    assert!(service.hardware_unknown);
    assert_eq!(
        service.wanted(&base, None, any),
        None,
        "no retry on the same hardware"
    );
    service.reconfigured();
    assert!(!service.hardware_unknown);
    assert_eq!(service.wanted(&base, None, any), Some(hand.clone()));
    // The configured asset itself declined: nothing to fall back to.
    let outcome = install_cursor(&mut scene, &base, &base, Some(&mut declines_all));
    assert!(matches!(
        outcome,
        CursorInstall::Unknown { restore: None, .. }
    ));

    // The enlarged shake asset goes the same way and is said once.
    let mut shaken = CursorService::default();
    shaken.shake_enlarged = true;
    assert_eq!(shaken.wanted(&base, Some(&hand), any), Some(hand.clone()));
    let report = shaken.installed(
        hand.clone(),
        &base,
        CursorInstall::FellBack("too big".into()),
    );
    assert!(report.is_some() && shaken.shake_refused);
    assert_eq!(shaken.wanted(&base, Some(&hand), any), None);
    shaken.reconfigured();
    assert_eq!(shaken.wanted(&base, Some(&hand), any), Some(hand));
}

/// The revision a still pointer is looked up against is its own output's.
/// A change on another head leaves it as it was.
#[test]
fn the_scene_revision_is_the_pointed_outputs_own() {
    let output = |id| sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(id),
        size: Size {
            width: 100,
            height: 100,
        },
        scale: 1,
    };
    let outputs = [output(1), output(2)];
    let mut heads = [projection(Vec::new()), projection(Vec::new())];
    heads[1].output = OutputId::from_raw(2);
    heads[1].epoch = 9;
    let pointed = |heads: &[sophia_backend_live::LivePresentedInputProjection], index| {
        let found = input_projection_for_pointer(
            Some(heads),
            Some(&outputs),
            Some(index),
            &[],
            Some(OutputId::from_raw(1)),
            heads[0].epoch,
        );
        (found.6, found.7)
    };
    assert_eq!(pointed(&heads, 1), (Some(OutputId::from_raw(2)), 9));
    // The first head presents again; the pointer is on the second.
    heads[0].epoch += 1;
    assert_eq!(pointed(&heads, 1), (Some(OutputId::from_raw(2)), 9));
    assert_eq!(pointed(&heads, 0), (Some(OutputId::from_raw(1)), 6));
}

/// A surface is hidden while its route and the old projection survive. The
/// visit ends at that boundary: a reply still on its way is refused, the
/// lookup may not choose the hidden surface again, and a remap of the same
/// identity before the next pass is a new visit that the old reply cannot
/// satisfy. A seat reset does the same for whatever was showing, and the
/// pass after it looks again though nothing it depends on changed.
#[test]
fn a_hidden_surface_or_a_seat_reset_ends_the_visit_and_forces_a_fresh_lookup() {
    let base = sophia_engine::x11_core_left_ptr_cursor(0);
    let device = sophia_protocol::DeviceId::from_raw(1);
    let (a, b) = (SurfaceId::new(1, 1), SurfaceId::new(2, 1));
    let at = |surface| PresentedCursorTarget {
        seat: SEAT,
        device,
        surface,
        global: Point::default(),
        local: Point::default(),
    };
    let scene = || CursorPass {
        protected: false,
        taken: false,
        scene: (Some(OutputId::from_raw(1)), 5, None, false),
        motion_held: false,
    };
    let hand = |surface, generation| {
        says(
            surface,
            generation,
            1,
            AuthorityCursorAppearance::Named("hand2"),
        )
    };
    let looked = std::cell::Cell::new(0);
    let count = &looked;
    let still = |target| {
        move || {
            count.set(count.get() + 1);
            target
        }
    };
    let mut service = CursorService::default();
    service.pass(scene(), |_| true, still(Some(at(a))));
    let (first, _) = service.application.untold(true).unwrap();
    service.application.told(first, true);
    assert!(service.application.answer(&hand(a, first), themed));

    // Another surface is hidden: this visit is not its concern.
    service.surface_ineligible(b);
    assert_ne!(service.application.desired(&base), &base);
    // A is hidden. Its route and its layers are still there.
    service.surface_ineligible(a);
    assert_eq!(service.application.desired(&base), &base);
    assert!(
        !service.application.answer(&hand(a, first), themed),
        "the late reply"
    );
    // The lookup still finds A in the old projection; A is not eligible.
    service.pass(scene(), |surface| surface != a, still(Some(at(a))));
    assert_eq!((service.application.surface(), looked.get()), (None, 2));

    // Hidden and mapped again with the same identity before any pass: the
    // unchanged scene is looked up all the same, as a new visit.
    service.pass(scene(), |_| true, still(Some(at(a))));
    assert_eq!(looked.get(), 2, "nothing changed since the last lookup");
    service.invalidate();
    service.pass(scene(), |_| true, still(Some(at(a))));
    let (second, _) = service.application.untold(true).unwrap();
    service.application.told(second, true);
    assert!(service.application.answer(&hand(a, second), themed));
    service.surface_ineligible(a);
    service.pass(scene(), |_| true, still(Some(at(a))));
    assert_eq!((service.application.surface(), looked.get()), (Some(a), 4));
    let (third, _) = service.application.untold(true).unwrap();
    assert!(first != second && second != third);
    assert!(
        !service.application.answer(&hand(a, second), themed),
        "the old visit's reply"
    );
    assert_eq!(service.application.desired(&base), &base);
    assert!(service.application.answer(&hand(a, third), themed));

    // The seat is lost and taken back, a terminal switch for one. Same
    // scene, no lease, no motion: the pass looks again and the visit is new.
    service.invalidate();
    assert_eq!(service.application.desired(&base), &base);
    assert!(!service.application.answer(&hand(a, third), themed));
    service.pass(scene(), |_| true, still(Some(at(a))));
    assert_eq!((service.application.surface(), looked.get()), (Some(a), 5));
    let (fourth, _) = service.application.untold(true).unwrap();
    assert_ne!(fourth, third);
    // A protected pass resets the same way.
    let mut locked = scene();
    locked.protected = true;
    service.pass(locked, |_| true, still(Some(at(a))));
    assert_eq!((service.application.surface(), looked.get()), (None, 5));
    service.pass(scene(), |_| true, still(Some(at(a))));
    assert_eq!((service.application.surface(), looked.get()), (Some(a), 6));
}
