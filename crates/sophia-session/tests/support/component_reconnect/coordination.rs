//! Independent authenticated peers share the real Session and presented input.
use super::*;
use sophia_engine::{LauncherCapture, LauncherKeyboard};
use sophia_protocol::shell_files::ShellFileNativeCandidate;
use sophia_shell_client::NativeLauncherObservation;

fn tx(id: u64) -> TransactionId {
    TransactionId::from_raw(id)
}

fn launcher_frame(grant: ContentGrant) -> ShellFileNativeCandidate {
    ShellFileNativeCandidate {
        transaction: tx(82),
        candidate: NativeContentCandidate {
            opening: 1,
            catalog_generation: 1,
            state_revision: 1,
            selected: 1,
            rows: vec![1],
            candidate: ContentCandidate {
                grant,
                output: OUTPUT,
                candidate_generation: 1,
                facts_generation: 1,
                pacing_permit: 1,
                interaction_generation: 1,
                surfaces: vec![ContentSurface {
                    allocation: ALLOCATION,
                    scale_generation: 1,
                    role: 3,
                    edge: 1,
                    margins: ContentMargins::default(),
                    reservation_extent: 0,
                    parent_surface_index: u16::MAX,
                    anchor_parent_rect: ContentPixelRect::default(),
                }],
                placements: vec![ContentPlacement {
                    resource: RESOURCE,
                    surface_index: 0,
                    destination_x_px: 0,
                    destination_y_px: 0,
                }],
                targets: vec![ContentTarget {
                    surface_index: 0,
                    action_kind: 2,
                    target_id: 1,
                    target_generation: 1,
                    action_id: 1,
                    bounds_px: ContentPixelRect {
                        x: 0,
                        y: 0,
                        width: 1,
                        height: 1,
                    },
                }],
            },
        },
    }
}

pub(super) fn present_launcher(
    h: &mut Harness,
    heads: &[HeadlessOutput],
) -> (
    ComponentConnectionKey,
    ShellConnection,
    NativeLauncherBinding,
) {
    let (key, mut peer, _image) = h.connect(1);
    submit_launcher(h, heads, key, &mut peer, 1);
    let binding = h
        .owner
        .with_service(key, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!("expected launcher")
            };
            h.backend.simulate_completion(output().id);
            assert!(
                content
                    .observe_presentation(t, h.backend.runtime())
                    .unwrap()
            );
            assert!(content.service_focus(t, tx(84)).unwrap());
            wire::outcome(t, &mut peer, 1, 2);
            let focus = t.native_launcher_focus().unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                t.poll_io().unwrap();
                peer.poll_io().unwrap();
                if let Some(NativeLauncherObservation::Record(record)) =
                    peer.take_native_launcher_observation().unwrap()
                {
                    assert_eq!(record.record, ShellNativeLauncherRecord::Focus(focus));
                    break;
                }
                assert!(Instant::now() < deadline, "launcher focus not published");
            }
            focus
        })
        .unwrap();
    (key, peer, binding)
}

/// Submit a real launcher candidate but leave the flip outstanding.
pub(super) fn submit_launcher(
    h: &mut Harness,
    heads: &[HeadlessOutput],
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    generation: u64,
) {
    let catalog = ShellApplicationCatalog {
        connection_epoch: key.grant.connection_epoch,
        generation: 1,
        entries: vec![ShellApplicationDescriptor {
            slot: 1,
            available: true,
            label: "application".into(),
            keywords: String::new(),
        }],
    };
    h.owner
        .with_service(key, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!("expected launcher")
            };
            t.grant_content_permit(
                tx(81),
                OUTPUT,
                generation,
                generation,
                crate::shell_component_connections::content_now_msec(),
            )
            .unwrap();
            assert!(matches!(
                wire::read(t, peer).1,
                ShellContentRecord::FramePermit(_)
            ));
            let mut frame = launcher_frame(key.grant);
            let (opening, revision) = t.native_launcher_state().unwrap();
            frame.candidate.opening = opening.opening;
            frame.candidate.state_revision = revision;
            frame.candidate.candidate.candidate_generation = generation;
            frame.candidate.candidate.pacing_permit = generation;
            let ticket = peer.enqueue_native_candidate_tracked(&frame).unwrap();
            wire::flush(t, peer, ticket);
            content.prepare_fixture_submission(t, &mut h.backend, heads, &catalog);
            wire::outcome(t, peer, generation, 1);
            h.backend.simulate_submit(output().id);
            assert!(
                !content
                    .observe_presentation(t, h.backend.runtime())
                    .unwrap()
            );
            assert!(!content.service_focus(t, tx(83)).unwrap());
            if generation == 1 {
                assert!(t.native_launcher_focus().is_none());
            }
        })
        .unwrap();
}

fn saturate(h: &mut Harness, key: ComponentConnectionKey, binding: NativeLauncherBinding) {
    h.owner
        .with_service(key, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!("expected launcher")
            };
            for n in 0..32 {
                assert!(
                    content
                        .queue_input(
                            t,
                            binding,
                            tx(100 + n),
                            NativeLauncherInputKind::Text,
                            "λ",
                            1000
                        )
                        .unwrap()
                );
            }
            assert_eq!(content.service_inputs(t, 1001).unwrap(), 16);
            assert_eq!(content.service_inputs(t, 1002).unwrap(), 0);
            assert_eq!(content.pending_inputs(), 16);
        })
        .unwrap();
}

fn keyboard() -> LauncherKeyboard {
    LauncherKeyboard::new(
        "evdev",
        "pc105",
        "us",
        "",
        "",
        std::ffi::OsStr::new("C.UTF-8"),
    )
    .unwrap()
}

fn capture(h: &mut Harness, capture: &mut LauncherCapture, keyboard: &mut LauncherKeyboard) {
    component_service::synchronize_native_capture(
        &mut h.owner,
        &h.catalog,
        capture,
        keyboard,
        &mut sophia_engine::KeyRepeatState::new(
            sophia_engine::KeyRepeatConfig::new(400, 30).unwrap(),
        ),
    )
    .unwrap();
}

pub(super) fn retire(h: &mut Harness) -> ContentEpochAccounting {
    h.owner.request_shutdown().unwrap();
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    h.backend.teardown();
    let backend = std::mem::replace(
        &mut h.backend,
        SessionContentFixture::new(&[output()]).unwrap(),
    );
    h.owner
        .finish_after_backend_drop(backend)
        .unwrap_or_else(|_| panic!("backend still active"))
        .1
}

fn input(kind: InputEventKind) -> InputEventPacket {
    InputEventPacket {
        serial: 1,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(1),
        time_msec: 1,
        kind,
        global_position: Some(Point { x: 8., y: 26. }),
        target_surface: None,
        local_position: None,
    }
}

#[test]
fn retired_left_launcher_cannot_activate_on_the_surviving_scaled_panel() {
    use sophia_engine::{
        ContentCaptureState, ContentPointerDisposition as Pointer, resolve_content_pointer_stack,
    };
    let mut h = Harness::new();
    let mut heads = panel_heads();
    heads[1].scale = 2;
    let bounds = [
        (
            heads[0].id,
            Rect {
                x: -64,
                y: 0,
                width: 64,
                height: 32,
            },
        ),
        (
            heads[1].id,
            Rect {
                x: 0,
                y: 0,
                width: 32,
                height: 16,
            },
        ),
    ];
    h.backend = SessionContentFixture::new(&heads)
        .unwrap()
        .with_viewports(&bounds);
    let (bar, mut panel) = wire::connect(&mut h.owner, 0);
    let facts = scale::publish(&mut h, bar, &mut panel, &heads, None);
    let right = &facts.outputs[1];
    let request = ContentAllocationRequest {
        desired_width: right.local_width,
        ..wire::panel_request(bar.grant, right.output, 2)
    };
    let allocation = scale::allocate(&mut h, bar, &mut panel, &heads, &request);
    assert_eq!((allocation.pixel.width, allocation.pixel.height), (64, 4));
    let pixels = h.submit_panel(
        bar,
        &mut panel,
        &heads,
        right.output,
        1,
        facts.facts_generation,
    );
    h.backend.simulate_completion(heads[1].id);
    h.service_on(&heads);
    h.owner
        .with_service(bar, |_, t| wire::outcome(t, &mut panel, 1, 2))
        .unwrap();
    h.owner.reproject_work_area(
        &bounds,
        crate::live_session::wm_root_bounds(&bounds).unwrap(),
    );
    let bands = h.owner.work_area_bands();
    assert_eq!(bands.len(), 1);
    assert_eq!(bands[0].output, heads[1].id);
    assert_eq!(
        (
            bands[0].band.span.start,
            bands[0].band.span.end,
            bands[0].band.depth
        ),
        (0, 32, 2)
    );
    let (key, launcher, binding) = present_launcher(&mut h, &heads);
    let held = h
        .owner
        .with_service(key, |_, t| {
            t.lease_content_resource(key.grant, RESOURCE).unwrap()
        })
        .unwrap();
    let at = |h: &Harness, index: usize| {
        h.backend
            .runtime()
            .input_projections()
            .iter()
            .find(|p| p.output == heads[index].id)
            .unwrap()
            .content
            .clone()
    };
    let left = at(&h, 0);
    let scaled = at(&h, 1);
    assert_eq!(left[0].transform.viewport, bounds[0].1);
    assert_eq!(scaled[0].transform.viewport, bounds[1].1);
    assert_eq!(left[0].presentation_epoch, binding.presentation_epoch);
    let mut buttons = ContentCaptureState::default();
    let mut route = |pressed, x, bindings: &[sophia_engine::PresentedContentBinding]| {
        resolve_content_pointer_stack(
            &mut buttons,
            SeatId::from_raw(1),
            DeviceId::from_raw(1),
            InputEventKind::PointerButton {
                button: 272,
                pressed,
            },
            Some(Point { x, y: 0.25 }),
            bindings,
            None,
            false,
        )
    };
    assert_eq!(route(true, -63.75, &left), Pointer::Captured);
    assert_eq!(route(false, 0.25, &scaled), Pointer::Cancelled);
    assert_eq!(route(true, -63.75, &left), Pointer::Captured);
    let failure = h
        .owner
        .with_service(key, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                unreachable!()
            };
            content
                .publish_outputs(t, &heads[1..], &mut || Ok(tx(170)))
                .unwrap_err()
        })
        .unwrap();
    assert!(matches!(
        failure.downcast_ref::<ShellTransportError>(),
        Some(ShellTransportError::ContentAllocation(
            sophia_runtime::ContentAllocationError::AllocationLost
        ))
    ));
    h.owner.stop_after_failure(key).unwrap();
    drop(launcher);
    h.service_on(&heads[1..]);
    assert_eq!(h.owner.work_area_bands(), bands);
    assert_eq!(
        h.owner.phase(bar).unwrap(),
        ComponentConnectionPhase::Connected
    );
    assert_eq!(held.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
    let mut modal = LauncherCapture::default();
    modal.present_native(Some(binding));
    capture(&mut h, &mut modal, &mut keyboard());
    assert!(!modal.active());
    let old = left[0].targets[0].clone();
    assert_eq!(
        component_service::issue_component_activation(
            &mut h.owner,
            old,
            h.backend.runtime(),
            &mut h.catalog
        )
        .unwrap(),
        None
    );
    let current = at(&h, 1);
    assert_eq!(route(false, 0.25, &current), Pointer::Cancelled);
    assert_eq!(route(true, 0.25, &current), Pointer::Captured);
    let Pointer::Activated(target) = route(false, 0.25, &current) else {
        panic!("fresh press on surviving panel")
    };
    assert_eq!(target.grant, bar.grant);
    drop((pixels, panel));
    let accounting = retire(&mut h);
    assert_eq!(accounting.memory.backing, 4);
    drop(held);
    assert!(h.owner.collect().quiescent());
    assert!(h.owner.collect().quiescent());
}

#[test]
fn dismissal_or_lost_receipts_return_only_new_keys_to_the_live_application() {
    use crate::live_session::tests::launcher_input_routing::route_focused_overlay;
    use sophia_engine::{InputFocusDecision, InputFocusState};

    for cancel in [
        Some(InputEventKind::Key {
            keycode: 1,
            pressed: true,
        }),
        Some(InputEventKind::PointerButton {
            button: 272,
            pressed: true,
        }),
        None,
    ] {
        let mut h = Harness::new();
        let (bar, mut panel, image) = h.connect(0);
        h.candidate(bar, &mut panel, 1);
        h.backend.simulate_submit(output().id);
        h.complete(bar, &mut panel, 1);
        let seat = SeatId::from_raw(1);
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
            content: SurfaceContentSet::singleton(
                BufferSource::CpuBuffer { handle: 1 },
                output().size,
            ),
            damage: Region::empty(),
        }];
        let mut focus = InputFocusState::new();
        assert_eq!(
            focus.focus_surface(seat, surface, &app),
            InputFocusDecision::Focused
        );
        let (key, launcher, binding) = present_launcher(&mut h, &[output()]);
        let mut keyboard = keyboard();
        let mut modal = LauncherCapture::default();
        let mut pointer = Default::default();
        capture(&mut h, &mut modal, &mut keyboard);
        let key_a = |pressed| {
            input(InputEventKind::Key {
                keycode: 30,
                pressed,
            })
        };
        let (r, delivered) = route_focused_overlay(
            vec![key_a(true)],
            &mut modal,
            &mut keyboard,
            &mut pointer,
            &focus,
            &app,
        );
        assert!(delivered.is_empty());
        let [edit] = &r.launcher_events[..] else {
            panic!("launcher did not capture the key")
        };
        saturate(&mut h, key, binding);
        let mut resume = vec![key_a(false)];
        if let Some(press) = cancel {
            let (r, delivered) = route_focused_overlay(
                vec![input(press)],
                &mut modal,
                &mut keyboard,
                &mut pointer,
                &focus,
                &app,
            );
            assert!(delivered.is_empty());
            let [close] = &r.launcher_events[..] else {
                panic!("missing dismissal for {press:?}")
            };
            assert!(
                component_service::dispatch_native_input(&mut h.owner, &mut h.catalog, close)
                    .unwrap()
            );
            assert!(
                !component_service::dispatch_native_input(&mut h.owner, &mut h.catalog, close)
                    .unwrap()
            );
            let release = match press {
                InputEventKind::Key { keycode, .. } => InputEventKind::Key {
                    keycode,
                    pressed: false,
                },
                InputEventKind::PointerButton { button, .. } => InputEventKind::PointerButton {
                    button,
                    pressed: false,
                },
                _ => unreachable!(),
            };
            resume.push(input(release));
        } else {
            h.owner
                .with_service(key, |service, t| {
                    let ShellComponentService::Launcher { content, .. } = service else {
                        unreachable!()
                    };
                    let due =
                        1001 + u64::from(t.content_limits().unwrap().action_ack_timeout_ms) * 1000;
                    assert!(
                        !content
                            .service_input_deadlines(t, tx(150), due - 1)
                            .unwrap()
                    );
                    assert!(content.service_input_deadlines(t, tx(151), due).unwrap());
                })
                .unwrap();
        }
        capture(&mut h, &mut modal, &mut keyboard);
        assert_eq!(modal.native_binding(), None);
        assert!(
            !component_service::dispatch_native_input(&mut h.owner, &mut h.catalog, edit).unwrap()
        );
        resume.push(key_a(true));
        let (r, delivered) = route_focused_overlay(
            resume,
            &mut modal,
            &mut keyboard,
            &mut pointer,
            &focus,
            &app,
        );
        assert!(r.launcher_events.is_empty());
        assert_eq!(
            delivered,
            [(surface, key_a(true).kind)],
            "only the fresh key may reach the app after {cancel:?}"
        );
        let (_, stale) = route_focused_overlay(
            vec![key_a(true)],
            &mut modal,
            &mut keyboard,
            &mut pointer,
            &focus,
            &[],
        );
        assert!(stale.is_empty());
        assert_eq!(h.issue_current(bar, &mut panel).grant, bar.grant);
        drop((launcher, image, panel));
        let accounting = retire(&mut h);
        assert!(accounting.quiescent(), "{accounting:?}");
    }
}

#[test]
fn covered_panel_retires_its_own_frame_while_a_full_launcher_is_revoked() {
    let mut h = Harness::new();
    let (bar, mut panel, pixels) = h.connect(0);
    h.candidate(bar, &mut panel, 1);
    h.backend.simulate_submit(output().id);
    h.complete(bar, &mut panel, 1);
    let bands = h.owner.work_area_bands();
    assert_eq!(bands.len(), 1);
    let (key, launcher, binding) = present_launcher(&mut h, &[output()]);
    let mut input = LauncherCapture::default();
    let mut keyboard = keyboard();
    capture(&mut h, &mut input, &mut keyboard);
    assert_eq!(input.native_binding(), Some(binding));
    saturate(&mut h, key, binding);
    h.candidate(bar, &mut panel, 2);
    h.backend.simulate_submit(output().id);
    h.backend.queue_lock(Some(lock::lock_cover()));
    h.owner.revoke_pending_actions().unwrap();
    h.owner
        .with_service(bar, |_, t| {
            wire::pending_candidate_on(t, &mut panel, 3, OUTPUT, 1, RESOURCE)
        })
        .unwrap();
    h.service_in(&[output()], ComponentPresentation::Covered);
    h.owner
        .with_service(bar, |_, t| {
            let ShellContentRecord::CandidateOutcome(cancel) = wire::read(t, &mut panel).1 else {
                panic!("cancellation missing")
            };
            assert_eq!(
                (
                    cancel.grant,
                    cancel.candidate_generation,
                    cancel.kind,
                    cancel.reason
                ),
                (bar.grant, 3, 3, ContentReason::Cancelled as u16)
            );
        })
        .unwrap();
    h.owner.stop(key).unwrap();
    drop(launcher);
    h.service_in(&[output()], ComponentPresentation::Covered);
    assert!(h.owner.with_service(key, |_, _| ()).is_err());
    capture(&mut h, &mut input, &mut keyboard);
    assert!(!input.active());
    assert_eq!(h.owner.work_area_bands(), bands);
    h.complete(bar, &mut panel, 2);
    assert!(h.backend.retry().unwrap());
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    assert!(
        h.backend.runtime().input_projections()[0]
            .content
            .is_empty()
    );
    h.backend.queue_lock(None);
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    let action = h.issue_current(bar, &mut panel);
    assert_eq!((action.grant, action.candidate_generation), (bar.grant, 2));
    assert_eq!(h.owner.work_area_bands(), bands);
    drop((panel, pixels));
    let accounting = retire(&mut h);
    assert!(accounting.quiescent(), "{accounting:?}");
}
