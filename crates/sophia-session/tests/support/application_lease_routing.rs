use crate::live_session::*;
use sophia_engine::{ApplicationRouteLeaseBinding, ApplicationRouteLeaseReadiness};
use sophia_protocol::{
    AuthorityExplicitPointerGrabAnchor as Anchor,
    AuthorityExplicitPointerGrabRequestKind as Control,
    AuthorityExplicitPointerGrabResponse as Response,
};
use sophia_protocol::{
    ClientAdmissionContext, InputEventKind, InputEventPacket, NamespaceCapabilities,
    NamespaceProfile, OutputId, Point,
};
use std::sync::mpsc::SyncSender;

#[path = "native_text.rs"]
mod native_text;
#[path = "window_driver.rs"]
mod window_driver;
#[cfg(all(feature = "operator-trial", feature = "remote-login"))]
pub(in crate::live_session) use window_driver::registered_view;
#[cfg(feature = "operator-trial")]
pub(super) use window_driver::remote_peers;

fn admission(client: u64, namespace: u64) -> ClientAdmissionContext {
    ClientAdmissionContext::new(
        sophia_protocol::ClientAdmissionId::from_raw(client),
        sophia_protocol::NamespaceContext::new(
            sophia_protocol::NamespaceId::from_raw(namespace),
            NamespaceProfile::Confined,
            NamespaceCapabilities::NONE,
        )
        .unwrap(),
        sophia_protocol::ClientAuthProvenance::new(
            sophia_protocol::ClientAuthenticationMethod::PeerCredentials,
            1,
        )
        .unwrap(),
    )
    .unwrap()
}

fn add_surface(
    layout: &mut PersistentLiveLayout,
    surface: SurfaceId,
    admission: ClientAdmissionContext,
    x: i32,
) -> LayerSnapshot {
    let client = sophia_protocol::AuthorityClientId::from_raw(admission.client_id.raw());
    let geometry = Rect {
        x,
        y: 0,
        width: 100,
        height: 100,
    };
    let mut batch = wm_update_coordinator_batch(TransactionId::from_raw(7));
    batch.client = Some(client);
    batch.admission = Some(admission);
    batch
        .surface_routes
        .push(sophia_protocol::AuthoritySurfaceRouteObservation {
            surface,
            client,
            admission: Some(admission),
        });
    batch
        .surface_presentations
        .push(sophia_protocol::AuthoritySurfacePresentationObservation {
            surface,
            role: sophia_protocol::SurfacePresentationRole::ClientPositioned,
            kind: sophia_protocol::LayoutNodeKind::Toplevel,
            placement_preference: sophia_protocol::SurfacePlacementPreference::Default,
            owner: None,
            stack_rank: 0,
            mapped: true,
            geometry,
            constraints: sophia_protocol::SurfaceConstraints {
                min_size: None,
                max_size: None,
            },
            generation: 1,
        });
    assert!(!layout.observe_authority_batch(&batch).client_route_invalid);
    LayerSnapshot {
        surface,
        authority_local_id: None,
        namespace: Some(admission.namespace.id),
        stack_rank: surface.index(),
        geometry,
        source_size: Size {
            width: 100,
            height: 100,
        },
        source: BufferSource::CpuBuffer { handle: 1 },
        damage: Region::empty(),
        opacity: 1.0,
        crop: None,
        transform: Transform::IDENTITY,
        generation: 1,
        resize_sync: ResizeSyncCapability::ImplicitOnly,
        input_region: None,
        translation: None,
        output: None,
    }
}

fn event(serial: u64, kind: InputEventKind, x: f64) -> InputEventPacket {
    InputEventPacket {
        serial,
        seat: SeatId::from_raw(1),
        device: sophia_protocol::DeviceId::from_raw(1),
        time_msec: serial,
        kind,
        global_position: Some(Point { x, y: 10.0 }),
        target_surface: None,
        local_position: None,
    }
}

fn projection(layers: Vec<LayerSnapshot>) -> sophia_backend_live::LivePresentedInputProjection {
    sophia_backend_live::LivePresentedInputProjection {
        policy_publication: None,
        frame_completed: false,
        policy_visible: false,
        presented_keyboard: Default::default(),
        output: OutputId::from_raw(1),
        epoch: 5,
        layers,
        chrome_targets: Vec::new(),
        chrome_occlusion: None,
        descriptor_targets: Vec::new(),
        descriptor_occlusion: None,
        content: Vec::new(),
        descriptor_projection: None,
        tab_occlusions: Vec::new(),
    }
}

fn bound_lease(
    state: &mut ApplicationRouteLeaseState,
    surface: SurfaceId,
    admission: ClientAdmissionContext,
) -> sophia_engine::ApplicationRouteLease {
    let lease = state
        .begin_provisional(ApplicationRouteLeaseCandidate {
            seat: SeatId::from_raw(1),
            origin: sophia_engine::ApplicationRouteLeaseOrigin::ExplicitPointer,
            target_surface: surface,
            admission: admission.client_id,
            scope: ApplicationRouteScope {
                profile: admission.namespace.profile,
                authority: admission.namespace.id,
            },
            authority_session_epoch: 1,
            binding: ApplicationRouteLeaseBinding::Bound {
                output: OutputId::from_raw(1),
                revision: 1,
            },
            initiating_device: None,
            initiating_button: None,
        })
        .unwrap();
    state
        .confirm(lease.identity, surface, admission.client_id, 1)
        .unwrap()
}

#[test]
fn retained_scope_includes_compositor_occlusion_and_foreign_apps() {
    let mut layout = PersistentLiveLayout::default();
    let surface = SurfaceId::new(101, 1);
    let own = admission(1, 4);
    let first = add_surface(&mut layout, surface, own, 0);
    let same = add_surface(&mut layout, SurfaceId::new(102, 1), admission(2, 4), 100);
    let foreign = add_surface(&mut layout, SurfaceId::new(103, 1), admission(3, 5), 200);
    let mut scene = projection(vec![first, same, foreign]);
    let mut state = ApplicationRouteLeaseState::default();
    let lease = bound_lease(&mut state, surface, own);
    let motion = event(1, InputEventKind::PointerMotion, 110.0);
    let scope = |scene: &sophia_backend_live::LivePresentedInputProjection,
                 event: &InputEventPacket| {
        presented_application_scope(
            event,
            &scene.layers,
            &scene.chrome_targets,
            scene.chrome_occlusion,
            &scene.descriptor_targets,
            scene.descriptor_occlusion,
            &scene.tab_occlusions,
            &layout.client_routes,
        )
    };
    // Another application in the same namespace, outside the original target.
    let same_scope = scope(&scene, &motion).unwrap();
    authorize_presented_lease(
        &mut state,
        lease,
        &motion,
        &layout.client_routes,
        same_scope,
        scene.output,
        9,
        &scene.layers,
    )
    .unwrap();
    assert_eq!(
        state.lease(lease.identity.seat).unwrap().binding(),
        ApplicationRouteLeaseBinding::Bound {
            output: scene.output,
            revision: 9
        }
    );
    let foreign_motion = event(2, InputEventKind::PointerMotion, 210.0);
    assert_eq!(
        authorize_presented_lease(
            &mut state,
            lease,
            &foreign_motion,
            &layout.client_routes,
            scope(&scene, &foreign_motion).unwrap(),
            scene.output,
            9,
            &scene.layers
        ),
        Err(sophia_engine::ApplicationRouteLeaseError::OutsideScope)
    );
    let occlusion = Rect {
        x: 100,
        y: 0,
        width: 100,
        height: 100,
    };
    scene.chrome_occlusion = Some(occlusion);
    assert!(
        scope(&scene, &motion).is_none(),
        "chrome blocks the underlying application"
    );
    scene.chrome_occlusion = None;
    scene.descriptor_occlusion = Some(occlusion);
    assert!(
        scope(&scene, &motion).is_none(),
        "descriptor modal/panel blocks the underlying application"
    );
    scene.descriptor_occlusion = None;
    scene.tab_occlusions.push(occlusion);
    assert_eq!(
        scope(&scene, &motion),
        Some(same_scope),
        "application pixels are composed above tab chrome"
    );
    scene.layers[1].input_region = Some(Region::empty());
    assert!(
        scope(&scene, &motion).is_none(),
        "an exposed tab through an input hole is not application scope"
    );
}

#[test]
fn held_events_keep_button_order_and_revalidate_current_scope() {
    let mut layout = PersistentLiveLayout::default();
    let surface = SurfaceId::new(104, 1);
    let own = admission(1, 4);
    let layer = add_surface(&mut layout, surface, own, 0);
    let mut scene = projection(vec![layer]);
    let mut state = ApplicationRouteLeaseState::default();
    let lease = bound_lease(&mut state, surface, own);
    let mut held = PendingLeaseInput::default();
    for (serial, kind) in [
        (
            1,
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: true,
            },
        ),
        (2, InputEventKind::PointerMotion),
        (3, InputEventKind::PointerMotion),
        (
            4,
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: false,
            },
        ),
    ] {
        held.defer(lease, scene.output, 10, event(serial, kind, 10.0))
            .unwrap();
    }
    let (sender, receiver) = std::sync::mpsc::sync_channel(8);
    let (release_sender, _release_receiver) = std::sync::mpsc::sync_channel(8);
    let mut report = PhysicalInputRouteReport::default();
    let mut next = 1;
    flush_held_lease_input(
        &mut held,
        &mut state,
        &layout.client_routes,
        &[scene.clone()],
        &sender,
        &release_sender,
        &mut next,
        11,
        &mut report,
    )
    .unwrap();
    let serials: Vec<_> = receiver
        .try_iter()
        .map(|r: AuthorityRoutedInput| r.request.serial)
        .collect();
    assert_eq!(serials, [1, 3, 4]);
    assert_eq!(report.pointer_buttons_routed, 2);
    held.defer(
        lease,
        scene.output,
        12,
        event(
            5,
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: true,
            },
            10.0,
        ),
    )
    .unwrap();
    scene.descriptor_occlusion = Some(Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    });
    flush_held_lease_input(
        &mut held,
        &mut state,
        &layout.client_routes,
        &[scene],
        &sender,
        &release_sender,
        &mut next,
        13,
        &mut report,
    )
    .unwrap();
    assert!(receiver.try_recv().is_err());
    assert_eq!(
        state.routing_readiness(lease.identity.seat),
        Some(ApplicationRouteLeaseReadiness::Releasing)
    );
    assert!(held.expired(u64::MAX).is_none());
}

#[test]
fn held_events_cannot_outlive_the_binding_or_survive_cancellation() {
    let own = admission(1, 4);
    let mut state = ApplicationRouteLeaseState::default();
    let mut candidate = ApplicationRouteLeaseCandidate {
        seat: SeatId::from_raw(1),
        origin: sophia_engine::ApplicationRouteLeaseOrigin::ExplicitPointer,
        target_surface: SurfaceId::new(105, 1),
        admission: own.client_id,
        scope: ApplicationRouteScope {
            profile: own.namespace.profile,
            authority: own.namespace.id,
        },
        authority_session_epoch: 1,
        binding: ApplicationRouteLeaseBinding::AwaitingPresentation {
            pinned_output: None,
            deadline_msec: 4000,
        },
        initiating_device: None,
        initiating_button: None,
    };
    let lease = state.begin_provisional(candidate).unwrap();
    let mut held = PendingLeaseInput::default();
    held.defer(
        lease,
        OutputId::from_raw(1),
        3000,
        event(1, InputEventKind::PointerMotion, 10.0),
    )
    .unwrap();
    assert_eq!(held.expired(3999), None);
    assert_eq!(held.expired(4000), Some(lease.identity));
    held.cancel(lease.identity);
    assert_eq!(held.expired(u64::MAX), None);
    state.reject(lease.identity).unwrap();
    candidate.binding = ApplicationRouteLeaseBinding::Bound {
        output: OutputId::from_raw(1),
        revision: 1,
    };
    let replacement = state.begin_provisional(candidate).unwrap();
    held.defer(
        replacement,
        OutputId::from_raw(1),
        10,
        event(2, InputEventKind::PointerMotion, 10.0),
    )
    .unwrap();
    held.cancel(lease.identity);
    assert_eq!(
        held.expired(4010),
        Some(replacement.identity),
        "late cancellation names only its own identity"
    );
    for serial in 3..=258 {
        let outcome = held.defer(
            replacement,
            OutputId::from_raw(1),
            10,
            event(
                serial,
                InputEventKind::PointerButton {
                    button: 0x110,
                    pressed: serial % 2 == 0,
                },
                10.0,
            ),
        );
        if serial == 258 {
            assert!(outcome.is_err());
        } else {
            assert!(outcome.is_ok());
        }
    }
    assert_eq!(
        held.expired(u64::MAX),
        None,
        "capacity failure drops the whole sequence"
    );
}

struct GrabFixture {
    layout: PersistentLiveLayout,
    state: ApplicationRouteLeaseState,
    pending: ExplicitPointerGrabQueue,
    held: PendingLeaseInput,
    client: sophia_x_authority::XAuthorityExplicitPointerGrabClient,
    owner: crate::live_session::x_frontend::pointer_grab::FrontendPointerGrabs,
    release_sender: SyncSender<AuthorityRouteLeaseRelease>,
    _releases: Receiver<AuthorityRouteLeaseRelease>,
    admission: ClientAdmissionContext,
    surface: SurfaceId,
}

impl GrabFixture {
    fn new() -> Self {
        let mut layout = PersistentLiveLayout::default();
        let admission = admission(1, 4);
        let surface = SurfaceId::new(110, 1);
        let _ = add_surface(&mut layout, surface, admission, 0);
        let (client, owner) = sophia_x_authority::x_authority_explicit_pointer_grab_bridge(
            std::num::NonZeroUsize::new(4).unwrap(),
        );
        let owner = crate::live_session::x_frontend::pointer_grab::FrontendPointerGrabs::new(owner);
        let (release_sender, releases) = std::sync::mpsc::sync_channel(8);
        Self {
            layout,
            state: ApplicationRouteLeaseState::default(),
            pending: ExplicitPointerGrabQueue::default(),
            held: PendingLeaseInput::default(),
            client,
            owner,
            release_sender,
            _releases: releases,
            admission,
            surface,
        }
    }
    fn prepare(&self, after_observation: Option<TransactionId>) -> Control {
        Control::Prepare {
            anchor: Anchor::Surface(self.surface),
            replaces: None,
            after_observation,
            control_epoch: self.state.control_epoch(),
        }
    }
    fn start(&self, kind: Control) -> std::thread::JoinHandle<Response> {
        let client = self.client.clone();
        let admission = self.admission;
        let thread = std::thread::spawn(move || client.request(admission, kind).unwrap());
        let deadline = Instant::now() + Duration::from_millis(400);
        while self.owner.pending() == 0 {
            assert!(Instant::now() < deadline, "request was not queued");
            std::thread::yield_now();
        }
        thread
    }
    fn service(&mut self) -> ExplicitPointerGrabControlReport {
        drain_explicit_pointer_grab_controls(
            &self.owner,
            &mut self.state,
            &mut self.pending,
            &self.layout,
            &mut self.held,
            &self.release_sender,
            false,
            &InputFocusState::new(),
            SeatId::from_raw(1),
            10,
        )
        .unwrap()
    }
    fn issue(&mut self, kind: Control) -> Response {
        let response = self.start(kind);
        self.service();
        response.join().unwrap()
    }
}

#[test]
fn mapped_popup_can_reserve_before_any_pixels_or_future_client_traffic() {
    let mut fixture = GrabFixture::new();
    assert!(fixture.layout.layers.is_empty(), "the client has not drawn");
    assert!(fixture.layout.input_eligible(fixture.surface));
    let Response::Prepared(identity) = fixture.issue(fixture.prepare(None)) else {
        panic!("mapped popup was refused")
    };
    assert_eq!(
        fixture.issue(Control::Activate { identity }),
        Response::Activated
    );
    assert_eq!(
        fixture.state.routing_readiness(identity.seat),
        Some(ApplicationRouteLeaseReadiness::WaitForPresentation)
    );
}

#[test]
fn prepare_waits_for_accounted_receipt_and_synthetic_ticks_cannot_satisfy_it() {
    let mut fixture = GrabFixture::new();
    let response = fixture.start(fixture.prepare(Some(TransactionId::from_raw(7))));
    assert_eq!(fixture.service().deferred, 1);
    assert!(fixture.state.lease(SeatId::from_raw(1)).is_none());
    fixture
        .pending
        .account(&wm_update_coordinator_batch(TransactionId::from_raw(999)));
    assert_eq!(fixture.service().deferred, 1);
    let mut observed = wm_update_coordinator_batch(TransactionId::from_raw(6));
    observed.client = Some(sophia_protocol::AuthorityClientId::from_raw(1));
    fixture.pending.account(&observed);
    assert_eq!(fixture.service().deferred, 1);
    observed.transaction = TransactionId::from_raw(7);
    fixture.pending.account(&observed);
    assert_eq!(fixture.service().prepared, 1);
    assert!(matches!(response.join().unwrap(), Response::Prepared(_)));
}

#[test]
fn queued_prepare_cannot_cross_a_control_epoch_change() {
    let mut fixture = GrabFixture::new();
    let response = fixture.start(fixture.prepare(Some(TransactionId::from_raw(7))));
    fixture.state.security_transition().unwrap();
    assert_eq!(fixture.service().rejected, 1);
    assert!(matches!(response.join().unwrap(), Response::Rejected(_)));
    let mut observed = wm_update_coordinator_batch(TransactionId::from_raw(7));
    observed.client = Some(sophia_protocol::AuthorityClientId::from_raw(1));
    fixture.pending.account(&observed);
    fixture.service();
    assert!(fixture.state.lease(SeatId::from_raw(1)).is_none());
}

#[test]
fn abort_after_activation_releases_ownership_and_all_held_input() {
    let mut fixture = GrabFixture::new();
    let Response::Prepared(identity) = fixture.issue(fixture.prepare(None)) else {
        panic!("mapped popup was refused")
    };
    assert_eq!(
        fixture.issue(Control::Activate { identity }),
        Response::Activated
    );
    let lease = fixture.state.lease(identity.seat).unwrap();
    fixture
        .held
        .defer(
            lease,
            OutputId::from_raw(1),
            10,
            event(1, InputEventKind::PointerMotion, 10.0),
        )
        .unwrap();
    assert_eq!(
        fixture.issue(Control::Abort { identity }),
        Response::Aborted
    );
    assert_eq!(
        fixture.state.routing_readiness(identity.seat),
        Some(ApplicationRouteLeaseReadiness::Releasing)
    );
    assert!(fixture.held.expired(u64::MAX).is_none());
    assert!(matches!(
        fixture.issue(Control::Activate { identity }),
        Response::Rejected(_)
    ));
    assert_eq!(
        fixture.issue(Control::FinishRelease { identity }),
        Response::Released
    );
    assert!(fixture.state.lease(identity.seat).is_none());
}

#[test]
fn a_bound_grab_routes_physical_motion_and_release_after_a_scene_change() {
    let mut layout = PersistentLiveLayout::default();
    let target = SurfaceId::new(201, 1);
    let own = admission(1, 4);
    let layer = add_surface(&mut layout, target, own, 0);
    let unrelated = add_surface(&mut layout, SurfaceId::new(202, 1), admission(2, 4), 100);
    layout.presentation_roles.insert(
        target,
        sophia_protocol::SurfacePresentationRole::PolicyManaged,
    );
    let mut scene = projection(vec![layer, unrelated]);
    let mut policy = sophia_engine::PresentedPolicyState::default();
    let bounds = Rect {
        x: 0,
        y: 0,
        width: 200,
        height: 100,
    };
    policy
        .admit(
            1,
            sophia_protocol::PolicyPresentation {
                generation: 1,
                keyboard_output: Some(scene.output),
                outputs: vec![sophia_protocol::PolicyPresentationOutput {
                    output: scene.output,
                    generation: 1,
                    coverage: bounds,
                    mode: sophia_protocol::PolicyPresentationMode::Overlay,
                }],
                instances: vec![],
                bindings: vec![],
                regions: vec![sophia_protocol::PolicyPresentationRegion {
                    id: 1,
                    generation: 1,
                    output: scene.output,
                    geometry: bounds,
                    clip: bounds,
                    z_index: 1,
                    role: sophia_protocol::PolicyPresentationRegionRole::Backdrop,
                    action: Some(WmActionId::from_raw(77)),
                }],
            },
        )
        .unwrap();
    policy
        .complete(sophia_engine::PolicyPresentationCompletion {
            owner_epoch: 1,
            publication_generation: 1,
            output: scene.output,
            output_generation: 1,
        })
        .unwrap();
    scene.frame_completed = true;
    scene.policy_visible = true;
    scene.policy_publication = Some(sophia_backend_live::LivePresentedPolicyPublication {
        owner_epoch: 1,
        generation: 1,
        output: scene.output,
        output_generation: 1,
        instances: vec![],
        regions: vec![(1, 1)],
    });
    let mut policy_capture = sophia_engine::PolicyInputCapture::default();
    let mut state = ApplicationRouteLeaseState::default();
    let lease = bound_lease(&mut state, target, own);
    let (sender, receiver) = sync_channel(8);
    let (release_sender, _release_receiver) = sync_channel(8);
    let (mut repeat, keymap) = super::test_key_repeat_parts();
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut held = PendingLeaseInput::default();
    let report = route_input_events_with_launcher(
        vec![
            event(1, InputEventKind::PointerMotion, 1.0),
            event(
                2,
                InputEventKind::PointerButton {
                    button: 272,
                    pressed: false,
                },
                0.0,
            ),
        ],
        &InputFocusState::new(),
        &[],
        &scene.layers,
        &layout.presentation_roles,
        &layout.client_routes,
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
        Some(target),
        None,
        Some(&mut state),
        None,
        None,
        None,
        Some(&release_sender),
        Some(scene.output),
        scene.epoch,
        Some(std::slice::from_ref(&scene)),
        None,
        None,
        None,
        Some(&mut held),
        &mut sophia_engine::RoutedInputCoalescer::new(),
        true,
        &mut None,
        std::time::Duration::ZERO,
        Some(PolicyPresentedInputRouting {
            state: &policy,
            capture: &mut policy_capture,
            protected_actions: vec![],
        }),
    )
    .unwrap();
    assert!(
        report.policy_inputs.is_empty(),
        "a presented managed window under a grab must not request hover focus"
    );
    assert_eq!(report.pointer_lease_rejections, 0);
    assert_eq!(report.pointer_routed, 2);
    assert_eq!(report.pointer_buttons_routed, 1);
    assert_eq!(receiver.try_iter().count(), 2);
    let current = state.lease(lease.identity.seat).unwrap();
    assert_eq!(current.identity, lease.identity);
    assert_eq!(
        current.binding(),
        ApplicationRouteLeaseBinding::Bound {
            output: scene.output,
            revision: scene.epoch,
        }
    );
}

/// Routes `events` for a seat whose lease `state` holds, on a scene with the
/// leased surface at the origin, and returns what reached the authority.
fn route_with_lease(
    events: Vec<InputEventPacket>,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
    next_delivery: &mut u64,
) -> Vec<AuthorityRoutedInput> {
    let mut layout = PersistentLiveLayout::default();
    let target = SurfaceId::new(201, 1);
    let layer = add_surface(&mut layout, target, admission(1, 4), 0);
    layout.presentation_roles.insert(
        target,
        sophia_protocol::SurfacePresentationRole::PolicyManaged,
    );
    let scene = projection(vec![layer]);
    let (sender, receiver) = sync_channel(8);
    let (release_sender, _release_receiver) = sync_channel(8);
    let (mut repeat, keymap) = super::test_key_repeat_parts();
    route_input_events_with_launcher(
        events,
        &InputFocusState::new(),
        &[],
        &scene.layers,
        &layout.presentation_roles,
        &layout.client_routes,
        &sender,
        &mut FrontendKeyMapper::new(),
        &mut repeat,
        &keymap,
        &mut SessionClientKeyState::default(),
        &mut EmergencyChordState::awaiting_arm(),
        &mut VirtualTerminalChordState::default(),
        &mut PhysicalKeyboardCoverage::default(),
        None,
        pointer,
        true,
        false,
        false,
        PhysicalInputRoutingMode::Full,
        next_delivery,
        10,
        None,
        None,
        None,
        Some(target),
        None,
        Some(state),
        None,
        None,
        None,
        Some(&release_sender),
        Some(scene.output),
        scene.epoch,
        None,
        None,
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
    receiver.try_iter().collect()
}

/// A mouse unplugged with its button down: the client that took the press
/// is sent the release it is owed, once, inside the lease, on the lease's
/// own surface at the pointer's last position (t390). Another device
/// leaving owes nothing, and neither does a device whose button already
/// came up.
#[test]
fn a_departed_pointer_releases_the_button_its_lease_still_holds() {
    let target = SurfaceId::new(201, 1);
    let own = admission(1, 4);
    let presser = sophia_protocol::DeviceId::from_raw(1);
    let removed = |serial, device| InputEventPacket {
        device,
        global_position: None,
        ..event(serial, InputEventKind::DeviceRemoved, 0.0)
    };
    let held_press = |state: &mut ApplicationRouteLeaseState| {
        let lease = state
            .begin_provisional(ApplicationRouteLeaseCandidate {
                seat: SeatId::from_raw(1),
                origin: sophia_engine::ApplicationRouteLeaseOrigin::PointerBoundary,
                target_surface: target,
                admission: own.client_id,
                scope: ApplicationRouteScope {
                    profile: own.namespace.profile,
                    authority: own.namespace.id,
                },
                authority_session_epoch: 1,
                binding: ApplicationRouteLeaseBinding::Bound {
                    output: OutputId::from_raw(1),
                    revision: 1,
                },
                initiating_device: Some(presser),
                initiating_button: Some(272),
            })
            .unwrap();
        state
            .confirm(lease.identity, target, own.client_id, 1)
            .unwrap()
    };
    let release = InputEventKind::PointerButton {
        button: 272,
        pressed: false,
    };
    let mut pointer = SessionPointerPlacement::default();
    let at = pointer.center_on_primary_output(Size {
        width: 100,
        height: 100,
    });
    let mut next_delivery = 1;

    let mut state = ApplicationRouteLeaseState::default();
    let lease = held_press(&mut state);
    let other = sophia_protocol::DeviceId::from_raw(2);
    assert!(
        route_with_lease(
            vec![removed(1, other)],
            &mut state,
            &mut pointer,
            &mut next_delivery
        )
        .is_empty(),
        "a device that did not press owes no release"
    );
    let sent = route_with_lease(
        vec![removed(2, presser)],
        &mut state,
        &mut pointer,
        &mut next_delivery,
    );
    assert_eq!(sent.len(), 1, "exactly the owed release");
    assert_eq!(sent[0].request.kind, release);
    assert_eq!(sent[0].request.device, presser);
    assert_eq!(sent[0].request.target_surface, target, "never retargeted");
    assert_eq!(sent[0].request.global_position, at);
    assert_eq!(
        sent[0].route_lease,
        Some(lease.identity),
        "inside the lease"
    );
    assert!(
        route_with_lease(
            vec![removed(3, presser)],
            &mut state,
            &mut pointer,
            &mut next_delivery
        )
        .is_empty(),
        "the debt is paid once"
    );

    // The button came up before the device left: its own release, no second.
    let mut state = ApplicationRouteLeaseState::default();
    held_press(&mut state);
    let sent = route_with_lease(
        vec![event(4, release, 50.0), removed(5, presser)],
        &mut state,
        &mut pointer,
        &mut next_delivery,
    );
    assert_eq!(
        sent.iter()
            .filter(|input| input.request.kind == release)
            .count(),
        1,
        "a physical release is not followed by a synthetic one"
    );
}

#[test]
fn client_ungrab_joins_an_engine_release_without_extending_it() {
    let mut fixture = GrabFixture::new();
    let Response::Prepared(identity) = fixture.issue(fixture.prepare(None)) else {
        panic!("mapped popup was refused")
    };
    assert_eq!(
        fixture.issue(Control::Activate { identity }),
        Response::Activated
    );
    cancel_application_lease(
        &mut fixture.state,
        &fixture.layout.client_routes,
        &fixture.release_sender,
        &mut fixture.held,
        identity,
        1,
    )
    .unwrap();
    let releasing = fixture.state.lease(identity.seat).unwrap();
    assert_eq!(
        fixture.issue(Control::BeginRelease { identity }),
        Response::ReleaseReady
    );
    assert_eq!(fixture.state.lease(identity.seat), Some(releasing));
    assert_eq!(
        fixture.state.request_exact_release(
            identity,
            sophia_protocol::ClientAdmissionId::from_raw(999),
            20
        ),
        Err(sophia_engine::ApplicationRouteLeaseError::IdentityMismatch)
    );
    assert_eq!(
        fixture.issue(Control::FinishRelease { identity }),
        Response::Released
    );
    assert!(fixture.state.lease(identity.seat).is_none());
}

/// Routes one batch through the live physical path with a caller-owned
/// coalescer, so a test can decide where the frame boundary falls.
///
/// Two surfaces sit side by side, the first spanning x 0..100 and the second
/// x 100..200, and the pointer opens centred on a 300-wide output -- inside the
/// second. An event's x is an offset from that centre, so an event carrying
/// -100 lands in the first surface and one carrying 0 lands in the second.
fn route_pointer_batch(
    events: Vec<InputEventPacket>,
    coalescer: &mut sophia_engine::RoutedInputCoalescer,
    repaint_due: bool,
    next_delivery: &mut u64,
) -> (
    PhysicalInputRouteReport,
    Vec<sophia_protocol::RoutedInputRequest>,
) {
    // A frame long enough that only `repaint_due` can release the motion.
    let mut held_since = None;
    route_pointer_batch_paced(
        events,
        coalescer,
        repaint_due,
        &mut held_since,
        std::time::Duration::from_secs(3_600),
        next_delivery,
    )
}

/// As above, but with the hold clock the live path uses, so a test can release
/// motion the way a session composing from client submissions does.
fn route_pointer_batch_paced(
    events: Vec<InputEventPacket>,
    coalescer: &mut sophia_engine::RoutedInputCoalescer,
    repaint_due: bool,
    held_since: &mut Option<std::time::Instant>,
    frame_interval: std::time::Duration,
    next_delivery: &mut u64,
) -> (
    PhysicalInputRouteReport,
    Vec<sophia_protocol::RoutedInputRequest>,
) {
    let mut layout = PersistentLiveLayout::default();
    let first = SurfaceId::new(201, 1);
    let second = SurfaceId::new(202, 1);
    let near = add_surface(&mut layout, first, admission(1, 4), 0);
    let far = add_surface(&mut layout, second, admission(2, 4), 100);
    for surface in [first, second] {
        layout.presentation_roles.insert(
            surface,
            sophia_protocol::SurfacePresentationRole::PolicyManaged,
        );
    }
    let scene = projection(vec![near, far]);
    let (sender, receiver) = sync_channel(32);
    let (release_sender, _release_receiver) = sync_channel(8);
    let (mut repeat, keymap) = super::test_key_repeat_parts();
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(Size {
        width: 300,
        height: 100,
    });
    let report = route_input_events_with_launcher(
        events,
        &InputFocusState::new(),
        &[],
        &scene.layers,
        &layout.presentation_roles,
        &layout.client_routes,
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
        next_delivery,
        10,
        None,
        None,
        None,
        Some(second),
        None,
        None,
        None,
        None,
        None,
        Some(&release_sender),
        Some(scene.output),
        scene.epoch,
        None,
        None,
        None,
        None,
        None,
        coalescer,
        repaint_due,
        held_since,
        frame_interval,
        None,
    )
    .unwrap();
    let delivered = receiver
        .try_iter()
        .map(|routed: AuthorityRoutedInput| routed.request)
        .collect::<Vec<_>>();
    (report, delivered)
}

#[test]
fn motion_reaches_the_frontend_once_per_frame_rather_than_once_per_event() {
    // The repair this pins. Each of these used to mint its own delivery, route
    // lease and ordered acknowledgement, which is what kept authority work
    // continuously available and held composition below its cadence.
    let mut coalescer = sophia_engine::RoutedInputCoalescer::new();
    let mut next_delivery = 1;
    let (report, delivered) = route_pointer_batch(
        vec![
            event(1, InputEventKind::PointerMotion, 1.0),
            event(2, InputEventKind::PointerMotion, 2.0),
            event(3, InputEventKind::PointerMotion, 3.0),
        ],
        &mut coalescer,
        true,
        &mut next_delivery,
    );

    assert_eq!(report.pointer_routed, 1, "three motions, one delivery");
    assert_eq!(delivered.len(), 1);
    assert_eq!(
        delivered[0].global_position.x, 153.0,
        "the frontend must see where the pointer ended, not where it started"
    );
}

#[test]
fn motion_observed_away_from_a_frame_boundary_waits_for_the_next_one() {
    let mut coalescer = sophia_engine::RoutedInputCoalescer::new();
    let mut next_delivery = 1;

    let (held, nothing) = route_pointer_batch(
        vec![
            event(1, InputEventKind::PointerMotion, 1.0),
            event(2, InputEventKind::PointerMotion, 2.0),
        ],
        &mut coalescer,
        false,
        &mut next_delivery,
    );
    assert_eq!(held.pointer_routed, 0, "no frame boundary, no delivery");
    assert!(nothing.is_empty());
    assert!(
        coalescer.has_pending_motion(),
        "the motion must survive the pass that could not deliver it"
    );

    let (released, delivered) = route_pointer_batch(
        vec![event(3, InputEventKind::PointerMotion, 4.0)],
        &mut coalescer,
        true,
        &mut next_delivery,
    );
    assert_eq!(released.pointer_routed, 1);
    assert_eq!(delivered.len(), 1);
    assert_eq!(
        delivered[0].global_position.x, 154.0,
        "what arrives is the latest position, not a replay of the ones it replaced"
    );
    assert!(!coalescer.has_pending_motion());
}

#[test]
fn a_button_lands_after_the_motion_that_positioned_the_pointer() {
    let mut coalescer = sophia_engine::RoutedInputCoalescer::new();
    let mut next_delivery = 1;
    let (report, delivered) = route_pointer_batch(
        vec![
            event(1, InputEventKind::PointerMotion, 5.0),
            event(
                2,
                InputEventKind::PointerButton {
                    button: 272,
                    pressed: true,
                },
                0.0,
            ),
        ],
        &mut coalescer,
        true,
        &mut next_delivery,
    );

    assert_eq!(report.pointer_routed, 2);
    assert_eq!(report.pointer_buttons_routed, 1);
    assert_eq!(delivered.len(), 2);
    assert_eq!(
        delivered[0].kind,
        InputEventKind::PointerMotion,
        "a click must not overtake the motion that placed the pointer under it"
    );
    assert!(matches!(
        delivered[1].kind,
        InputEventKind::PointerButton { .. }
    ));
}

#[test]
fn motion_that_crosses_to_another_surface_delivers_both_in_order() {
    // Latest-wins is per target surface: coalescing across a crossing would
    // drop the last position the client being left ever saw.
    let mut coalescer = sophia_engine::RoutedInputCoalescer::new();
    let mut next_delivery = 1;
    let (report, delivered) = route_pointer_batch(
        vec![
            event(1, InputEventKind::PointerMotion, -100.0),
            event(2, InputEventKind::PointerMotion, 0.0),
        ],
        &mut coalescer,
        true,
        &mut next_delivery,
    );

    assert_eq!(report.pointer_routed, 2);
    assert_eq!(delivered.len(), 2);
    assert_eq!(delivered[0].global_position.x, 50.0);
    assert_eq!(delivered[1].global_position.x, 150.0);
    assert_ne!(
        delivered[0].target_surface, delivered[1].target_surface,
        "the crossing must be what separated them"
    );
}

#[test]
fn motion_is_released_on_the_clock_when_no_repaint_is_requested() {
    // The regression this pins. Release used to wait only on the frame pacer,
    // which reports a repaint due only when one was *requested* -- and a
    // session composing from client Present submissions requests almost none:
    // one measured run composed 870 frames and asked for two. Motion was
    // buffered, coalesced away by the next packet, and the client received no
    // pointer input at all while the pointer moved over it.
    let mut coalescer = sophia_engine::RoutedInputCoalescer::new();
    let mut held_since = None;
    let mut next_delivery = 1;
    let (report, delivered) = route_pointer_batch_paced(
        vec![
            event(1, InputEventKind::PointerMotion, 1.0),
            event(2, InputEventKind::PointerMotion, 3.0),
        ],
        &mut coalescer,
        false,
        &mut held_since,
        std::time::Duration::ZERO,
        &mut next_delivery,
    );

    assert_eq!(
        report.pointer_routed, 1,
        "a frame's wait must release motion even with no repaint requested"
    );
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].global_position.x, 153.0);
    assert!(!coalescer.has_pending_motion());
    assert!(
        held_since.is_none(),
        "releasing the motion must clear the wait it was holding"
    );
}

/// The owner's wait is capped by the hold timestamp (t389), so a timestamp
/// with nothing buffered behind it must end at the ordinary due flush.
#[test]
fn a_stale_motion_hold_is_cleared_by_the_due_flush() {
    let mut coalescer = sophia_engine::RoutedInputCoalescer::new();
    let mut held_since = Some(std::time::Instant::now());
    let (report, delivered) = route_pointer_batch_paced(
        Vec::new(),
        &mut coalescer,
        false,
        &mut held_since,
        std::time::Duration::ZERO,
        &mut 1,
    );
    assert_eq!(report.pointer_routed, 0);
    assert!(delivered.is_empty());
    assert!(held_since.is_none());
}

/// An XTEST pointer event resolves to the surface under it, not to the focus.
/// The authority's plan targets the focused window; left there, a synthetic
/// pointer could only ever land in that window -- with no window manager, the
/// first window and no other (t156). A physical pointer is hit-tested against
/// the Engine's layers, and the session now resolves a synthetic one the same
/// way, against the owner loop's last publication.
#[test]
fn a_synthetic_pointer_resolves_to_the_surface_under_it_not_the_focus() {
    let mut layout = PersistentLiveLayout::default();
    let first = SurfaceId::new(201, 1);
    let second = SurfaceId::new(202, 1);
    let layers = vec![
        add_surface(&mut layout, first, admission(1, 4), 0),
        add_surface(&mut layout, second, admission(2, 4), 100),
    ];
    let seat = sophia_protocol::SeatId::from_raw(1);
    let device = sophia_protocol::DeviceId::from_raw(9);
    // The plan names the focused surface, `first`, with a position relative to
    // it. The point is over `second`.
    let planned_local = Point { x: 150.0, y: 10.0 };
    let (target, local) = crate::live_session::x_frontend::xtest::resolve_pointer_target(
        &layers,
        seat,
        device,
        first,
        Point { x: 150.0, y: 10.0 },
        planned_local,
    );
    assert_eq!(
        target, second,
        "the surface under the pointer, not the focus"
    );
    assert_eq!(
        local,
        Point { x: 50.0, y: 10.0 },
        "relative to that surface"
    );

    // Over nothing the plan stands: the bare root, or a scene not yet published.
    let (target, local) = crate::live_session::x_frontend::xtest::resolve_pointer_target(
        &layers,
        seat,
        device,
        first,
        Point { x: 250.0, y: 10.0 },
        planned_local,
    );
    assert_eq!((target, local), (first, planned_local));
    let (target, _) = crate::live_session::x_frontend::xtest::resolve_pointer_target(
        &[],
        seat,
        device,
        first,
        Point { x: 150.0, y: 10.0 },
        planned_local,
    );
    assert_eq!(target, first, "an unpublished scene leaves the plan alone");
}

/// A synthetic drag keeps its window until the last button comes up, as the
/// core protocol's implicit grab does. Under Hagia a drag across xterm A ran
/// on into B, B received the release, and A never claimed PRIMARY (t124).
#[test]
fn a_synthetic_drag_stays_on_the_pressed_surface_until_release() {
    let mut layout = PersistentLiveLayout::default();
    let first = SurfaceId::new(201, 1);
    let second = SurfaceId::new(202, 1);
    let layers = vec![
        add_surface(&mut layout, first, admission(1, 4), 0),
        add_surface(&mut layout, second, admission(2, 4), 100),
    ];
    let seat = sophia_protocol::SeatId::from_raw(1);
    let device = sophia_protocol::DeviceId::from_raw(9);
    let scene = crate::live_session::x_frontend::xtest::LiveXTestPointerScene::default();
    scene.publish(1, &layers);
    let at = |x| Point { x, y: 10.0 };

    assert_eq!(
        scene.route_button(seat, device, second, 1, true, at(50.0), at(50.0)),
        (first, at(50.0)),
        "the press lands on the surface under it"
    );
    assert_eq!(
        scene.route_motion(seat, device, second, at(150.0), at(50.0)),
        (first, at(150.0)),
        "motion over another surface stays with the press, in its coordinates"
    );
    // A second button during the grab neither moves it nor ends it.
    assert_eq!(
        scene.route_button(seat, device, second, 2, true, at(160.0), at(60.0)),
        (first, at(160.0))
    );
    assert_eq!(
        scene.route_button(seat, device, second, 2, false, at(160.0), at(60.0)),
        (first, at(160.0))
    );
    assert_eq!(
        scene.route_button(seat, device, second, 1, false, at(170.0), at(70.0)),
        (first, at(170.0)),
        "the release goes where the press went"
    );
    assert_eq!(
        scene.route_motion(seat, device, first, at(150.0), at(150.0)),
        (second, at(50.0)),
        "after the last release the surface under the pointer takes it again"
    );
}

#[path = "application_cursor.rs"]
mod application_cursor_tests;

#[path = "application_drag_targets.rs"]
mod application_drag_targets;

/// What one child test logs at `level`, run alone in its own process: tracing
/// caches each call site's interest process-wide, so a capture that shares a
/// process with other tests is not reliable. Debug is what `--verbose`
/// selects; info is the normal session.
fn child_log(test: &str, level: &str) -> String {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            test,
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SOPHIA_TEST_LOG_LEVEL", level)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

fn log_child_to_stderr() {
    let filter = match std::env::var("SOPHIA_TEST_LOG_LEVEL").as_deref() {
        Ok("debug") => "off,verbose_pointer_route=debug",
        _ => "info",
    };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .init();
}

#[test]
#[ignore = "parent runs this child alone to capture its log"]
fn synthetic_pointer_route_log_child() {
    log_child_to_stderr();
    let mut layout = PersistentLiveLayout::default();
    let first = SurfaceId::new(201, 1);
    let layers = vec![add_surface(&mut layout, first, admission(1, 4), 0)];
    for x in [50.0, 250.0] {
        crate::live_session::x_frontend::xtest::resolve_pointer_target(
            &layers,
            sophia_protocol::SeatId::from_raw(1),
            sophia_protocol::DeviceId::from_raw(9),
            first,
            Point { x, y: 10.0 },
            Point { x: 7.0, y: 8.0 },
        );
    }
}

#[test]
fn a_synthetic_pointer_route_is_logged_only_under_verbose() {
    let child = "live_session::tests::application_lease_routing::synthetic_pointer_route_log_child";
    let verbose = child_log(child, "debug");
    assert!(
        verbose.contains(
            "verbose_pointer_route origin=synthetic choice=hit global=50.0,10.0 surface=201 local=50.0,10.0"
        ),
        "{verbose}"
    );
    assert!(verbose.contains(
        "verbose_pointer_route origin=synthetic choice=miss_planned_fallback global=250.0,10.0 surface=201 local=7.0,8.0"
    ));
    assert!(!child_log(child, "info").contains("verbose_"));
}

#[test]
#[ignore = "parent runs this child alone to capture its log"]
fn physical_pointer_route_log_child() {
    log_child_to_stderr();
    // The fixture's pointer opens at x 150 over the second surface (100..200);
    // +100 is past both surfaces.
    route_pointer_batch(
        vec![
            event(1, InputEventKind::PointerMotion, 1.0),
            event(2, InputEventKind::PointerMotion, 100.0),
        ],
        &mut sophia_engine::RoutedInputCoalescer::new(),
        true,
        &mut 1,
    );
}

#[test]
fn a_physical_pointer_route_is_logged_only_under_verbose() {
    let child = "live_session::tests::application_lease_routing::physical_pointer_route_log_child";
    let verbose = child_log(child, "debug");
    let line = |serial: u32| {
        let marker = format!("verbose_pointer_route origin=physical serial={serial} ");
        verbose
            .lines()
            .find(|line| line.contains(&marker))
            .unwrap_or_else(|| panic!("{verbose}"))
            .to_owned()
    };
    let hit = line(1);
    assert!(
        hit.contains("choice=hit outcome=Routed global=151.0,"),
        "{hit}"
    );
    assert!(hit.contains(" surface=202 local=51.0,"), "{hit}");
    let miss = line(2);
    assert!(miss.contains("choice=hit outcome=NoTarget "), "{miss}");
    assert!(miss.ends_with("surface=- local=-"), "{miss}");
    assert!(!child_log(child, "info").contains("verbose_"));
}
