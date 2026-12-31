{
                if !control_plane_applied {
                    report.keys_observed = report.keys_observed.saturating_add(1);
                    if !report.devices_keyed.contains(&event.device) {
                        report.devices_keyed.push(event.device);
                    }
                    keyboard_coverage.observe_key_at_device(event.device, keycode, pressed);
                    // Before this key, which the X frontend applies itself.
                    seat_layout = launcher.as_ref().map(|(_, keyboard)| keyboard.locked_layout());
                    // A repeated down belongs to its original press. It must
                    // neither compose into a new lease nor steal an application's release.
                    let swallowed = launcher.as_ref().is_some_and(|(capture, _)|
                        capture.owns_key(event.seat, event.device, keycode));
                    if pressed && (swallowed || (launcher.as_ref().is_some_and(|(c, _)| c.blocks_application_keys())
                        && focus.focused_surface(event.seat).is_some_and(|surface|
                            client_keys.is_pressed(SessionClientPressedKey {
                                surface, seat: event.seat, device: event.device, keycode,
                            }))))
                    {
                        continue;
                    }
                    let launcher_text=launcher.as_mut().map(|(capture,keyboard)|keyboard.observe(event.device,keycode,pressed,capture.active()));
                    if let Some((_, keyboard)) = launcher.as_ref() {
                        input_sender.keyboard(event.serial, keyboard.snapshot());
                    }

                    match virtual_terminal_chord.observe_at_device(
                        event.device,
                        keycode,
                        pressed,
                        event.time_msec,
                    ) {
                    VirtualTerminalChordAction::Pass => {}
                    VirtualTerminalChordAction::Consume => continue,
                    VirtualTerminalChordAction::Activate(terminal) => {
                        report.virtual_terminal_trigger_keycode = Some(keycode);
                        report.virtual_terminal_modifier_keycodes =
                            virtual_terminal_chord
                                .pressed_modifier_keycodes_for(event.device);
                        keyboard_coverage.observe_virtual_terminal(terminal);
                        // The switch ends the seat's chords cancelled, before the
                        // synthetic releases below could end them released.
                        if let Some(shortcuts) = shortcuts.as_deref_mut() {
                            shortcuts.cancel_seat_chords(event.seat);
                        }
                        for modifier_keycode in virtual_terminal_chord
                            .pressed_modifier_keycodes_for(event.device)
                            .into_iter()
                            .flatten()
                        {
                            // A synthetic release is never a tap's release:
                            // whatever it would claim is declined.
                            if let Some(shortcuts) = shortcuts.as_deref_mut() {
                                // Declining returns the switch's cancelled
                                // terminals first, then anything the release
                                // itself caused.
                                let outputs = shortcuts
                                    .key_event(event.seat, event.device, modifier_keycode, false, now_msec)
                                    .decline();
                                push_shortcut_outputs(outputs, &mut report);
                            }
                            let _ = modifiers.map_evdev_key(modifier_keycode, false);
                            if let Some((_, keyboard)) = launcher.as_mut() {
                                // Releases may occur on the destination VT;
                                // release every local keyboard view before leaving.
                                let _ = keyboard.observe(event.device, modifier_keycode, false, false);
                            }
                            if routing_mode != PhysicalInputRoutingMode::Full {
                                discard_preempted_policy_release(&mut policy_presentation, event.seat, event.device, event.kind); continue;
                            }
                            let mut release = event.clone();
                            release.kind = sophia_protocol::InputEventKind::Key {
                                keycode: modifier_keycode,
                                pressed: false,
                            };
                            let release = match focus
                                .route_keyboard_event(release, committed_surfaces)
                            {
                                FocusedInputRoute::Routed(release) => release,
                                FocusedInputRoute::NoFocus(_)
                                | FocusedInputRoute::StaleFocus(_)
                                | FocusedInputRoute::UnsupportedEvent(_) => continue,
                            };
                            let Some(target_surface) = release.target_surface else {
                                discard_preempted_policy_release(&mut policy_presentation, event.seat, event.device, event.kind); continue;
                            };
                            let delivery =
                                AuthorityInputDeliveryId::from_raw(*next_input_delivery);
                            *next_input_delivery =
                                next_input_delivery.checked_add(1).ok_or(
                                    "live-session input delivery ID exhausted",
                                )?;
                            // A release the client never sees is a modifier
                            // held down forever, so leave the key recorded as
                            // pressed and let the epoch close be the barrier.
                            if !route_bounded_input(
                                input_sender,
                                AuthorityRoutedInput {
                                    request: sophia_protocol::RoutedInputRequest {
                                        serial: release.serial,
                                        seat: release.seat,
                                        device: release.device,
                                        time_msec: release.time_msec,
                                        target_surface,
                                        global_position: Point::default(),
                                        local_position: Point::default(),
                                        kind: release.kind,
                                    },
                                    route_lease: None,
                                    delivery: Some(delivery),
                                    mode: AuthorityRoutedInputMode::Deliver,
                                    origin: sophia_protocol::AuthorityRoutedInputOrigin::Physical,
                                    seat_layout: None,
                                },
                                sophia_protocol::CapacityClass::TerminatingBoundary,
                                &mut report.ingress_saturation,
                            )? {
                                discard_preempted_policy_release(&mut policy_presentation, event.seat, event.device, event.kind); continue;
                            }
                            client_keys.record_routed(
                                SessionClientPressedKey {
                                    surface: target_surface,
                                    seat: release.seat,
                                    device: release.device,
                                    keycode: modifier_keycode,
                                },
                                false,
                            );
                            report.keys_routed = report.keys_routed.saturating_add(1);
                            report.key_targets.push(target_surface);
                            report.virtual_terminal_modifier_releases = report
                                .virtual_terminal_modifier_releases
                                .saturating_add(1);
                            report.deliveries.push(delivery);
                        }
                        report.virtual_terminal = Some(terminal);
                        take_shortcut_outputs(shortcuts.as_deref_mut(), &mut report);
                        discard_preempted_policy_release(&mut policy_presentation, event.seat, event.device, event.kind); continue;
                    }
                    }
                    if emergency_chord.observe_at_device(event.device, keycode, pressed)
                        == EmergencyChordAction::Triggered
                    {
                        report.emergency_exit = true;
                        discard_preempted_policy_release(&mut policy_presentation, event.seat, event.device, event.kind); continue;
                    }
                    // CursorOnly matches nothing but still records every key, so
                    // the record is true when matching resumes. Its chords already
                    // ended cancelled on the mode transition. Otherwise the router's
                    // claim on this event is a proposal until the captures below
                    // have decided. It is resolved first, then everything the router
                    // produced is taken in order: work that came due before the
                    // event, then the event's own.
                    let mut key_event = match shortcuts.as_deref_mut() {
                        Some(router) if routing_mode == PhysicalInputRoutingMode::CursorOnly => {
                            Some(router.observe_key_event(event.seat, event.device, keycode, pressed, now_msec))
                        }
                        Some(router) => Some(router.key_event(event.seat, event.device, keycode, pressed, now_msec)),
                        None => None,
                    };
                    // What came due, and the terminals a release caused, keep the
                    // old place at the event boundary, ahead of any capture.
                    if let Some(key_event) = key_event.as_mut() {
                        push_shortcut_outputs(key_event.take_outputs(), &mut report);
                    }
                    let consumed = key_event.as_ref().is_some_and(|key_event| key_event.consumed());
                    if pressed && key_event.as_ref().is_some_and(|key_event| key_event.router().seat_uncertain(event.seat)) {
                        report.shortcut_uncertain_presses = report.shortcut_uncertain_presses.saturating_add(1);
                    }
                    let proposal = key_event.as_ref().and_then(|key_event| key_event.proposal().cloned());
                    let possible = |accept: &dyn Fn(WmActionId) -> bool| {
                        proposal.as_ref().is_some_and(|proposal| {
                            proposal.possible_actions.iter().any(|action| accept(*action))
                        })
                    };
                    // A consumed press that claims nothing (a repeat, or an opener
                    // refused for lack of credit) is the router's: no capture may
                    // read it as an activation of its own.
                    if pressed && consumed && proposal.is_none() {
                        if let Some(key_event) = key_event.take() {
                            push_shortcut_outputs(key_event.decline(), &mut report);
                        }
                        if key_repeat_map.evdev_key_repeats(keycode) { key_repeat.cancel_seat(event.seat); }
                        continue;
                    }
                    // The shell capture exceptions follow an action this event
                    // selects: an immediate chord's, or a modifier tap's at its
                    // release. A press that only may lead to one (an undecided
                    // hold, any sequence step, an arming modifier) keeps the
                    // launcher's and reference sheet's precedence. Every possible
                    // action counts only toward policy protection below.
                    let selected = proposal
                        .as_ref()
                        .filter(|proposal| matches!(proposal.kind, sophia_engine::WmPressKind::Immediate | sophia_engine::WmPressKind::FireModifierTap))
                        .and_then(|proposal| proposal.possible_actions.first().copied())
                        .map(physical_action_route);
                    let bypass_shell_capture = matches!(selected, Some(PhysicalActionRoute::Switcher | PhysicalActionRoute::Lock));
                    let help = selected == Some(PhysicalActionRoute::Help);
                    // A capture that takes the event declines the proposal; the
                    // outputs are taken before the capture continues.
                    let mut captured = false;
                    if !bypass_shell_capture && !help && let Some((capture,keyboard))=launcher.as_mut() {
                        let (text,clear)=launcher_text.as_ref().map_or((None,false),|(text,clear)|(text.as_deref(),*clear));
                        let(consumed,input)=capture.route(&event,text,pointer.position(),clear,keyboard.command_modifier_active());
                        if input.as_ref().is_some_and(|event| matches!(event.input, sophia_engine::LauncherInput::CaptureCapacityExceeded)) {
                            return Err("native launcher capture capacity exhausted".into());
                        }
                        report.launcher_events.extend(input);
                        captured = consumed;
                    }
                    if !captured && !bypass_shell_capture && let Some(capture)=reference_capture.as_deref_mut() {
                        let (consumed,operation)=capture.route(&event);
                        report.reference_operations.extend(operation);
                        captured = consumed;
                    }
                    if captured {
                        if let Some(key_event) = key_event.take() {
                            push_shortcut_outputs(key_event.decline(), &mut report);
                        }
                        if let Some(policy) = policy_presentation.as_mut() { policy.capture.revoke(); }
                        // A late release or duplicate may belong to a previous opening.
                        // It cannot cancel another keyboard's new repeat.
                        if !swallowed { key_repeat.cancel_seat(event.seat); }
                        discard_preempted_policy_release(&mut policy_presentation, event.seat, event.device, event.kind);
                        continue;
                    }
                    if let Some(policy) = policy_presentation.as_mut() {
                        // An event that may lead to a chord the WM follows is
                        // protected too: its Held and Ended only mean anything if the
                        // capture leaves its Actions alone. The router decides that
                        // from frozen eligibility, so a join stays protected after its
                        // declaration is removed. Every action the event may still
                        // lead to counts.
                        let protected = proposal.as_ref().is_some_and(|proposal| proposal.follows_chord)
                            || possible(&|action| is_reserved_session_action(action) || policy.protected_actions.contains(&action));
                        if !protected {
                            // With the seat's modifiers unknown nothing may match: the
                            // capture swallows presses as it does when shielding, and
                            // still settles the releases it owes.
                            let router = key_event.as_ref().map(|key_event| key_event.router());
                            let uncertain = router.is_some_and(|router| router.seat_uncertain(event.seat));
                            let mask = router.map_or(sophia_protocol::WmModifierMask { bits: 0 }, |router| router.modifier_mask(event.seat));
                            // A held capture leaves modifiers to their owner, so only a
                            // held non-modifier application key makes it wait. While
                            // shielding, the rule is that of the pixels on screen, kept
                            // until their withdrawal completes; otherwise every stamp
                            // is current or none is presented yet, and the admitted
                            // publication's rule applies.
                            let shielded = uncertain || policy.keyboard_needs_shield(input_projections);
                            let held_capture = if shielded {
                                PolicyPresentedInputRouting::presented_keyboard(input_projections)
                                    == sophia_engine::PresentedKeyboardScope::Held
                            } else {
                                policy.state.held_capture()
                            };
                            let held_client_keys = if held_capture { client_keys.pending_non_modifier_len() } else { client_keys.pending_len() };
                            let application_active = held_client_keys != 0
                                || application_route_leases.as_deref().is_some_and(|leases| leases.leases().next().is_some())
                                || pointer_focus_handoff.as_deref().and_then(PointerFocusHandoffState::target).is_some();
                            let disposition = if shielded {
                                policy.capture.block_key(event.seat, event.device, keycode, pressed, application_active, held_capture)
                            } else {
                                policy.capture.key(policy.state, event.seat, event.device, keycode, pressed, mask, application_active)
                            };
                            if record_policy_input(disposition, &mut report) {
                                if let Some(key_event) = key_event.take() {
                                    push_shortcut_outputs(key_event.decline(), &mut report);
                                }
                                key_repeat.cancel_seat(event.seat);
                                continue;
                            }
                        }
                    }
                    if let Some(key_event) = key_event.take() {
                        push_shortcut_outputs(key_event.accept(), &mut report);
                    }
                    if consumed {
                        if pressed && key_repeat_map.evdev_key_repeats(keycode) {key_repeat.cancel_seat(event.seat);}
                        continue;
                    }
                }
                // A replayed focus handoff predates acceptance. Never put
                // a new press for an opening into that queue.
                if !control_plane_applied && pressed
                    && let Some((capture, _)) = launcher.as_mut()
                    && capture.withhold_key_before_focus(event.seat, event.device, keycode)?
                {
                    continue;
                }
                if !control_plane_applied
                    && !matches!(
                        routing_mode,
                        PhysicalInputRoutingMode::Full | PhysicalInputRoutingMode::ControlPlaneOnly
                    )
                {
                    report.typing_withheld |= pressed && key_repeat_map.evdev_key_repeats(keycode);
                    continue;
                }
                if crate::input_proof::pointer_proof_suppresses_return(
                    pointer_proof_required,
                    keycode,
                    physical_text_proof
                        .as_deref()
                        .is_some_and(PhysicalTextProof::is_complete),
                ) {
                    report.return_suppressed = true;
                    continue;
                }
                let event = if control_plane_applied {
                    let Some(target) = event.target_surface else {
                        continue;
                    };
                    if focus.focused_surface(event.seat) != Some(target)
                        || !committed_surfaces
                            .iter()
                            .any(|committed| committed.surface == target)
                    {
                        continue;
                    }
                    event
                } else {
                    match focus.route_keyboard_event(event, committed_surfaces) {
                        FocusedInputRoute::Routed(event) => event,
                        FocusedInputRoute::NoFocus(_) => {
                            report.keys_suppressed_no_focus =
                                report.keys_suppressed_no_focus.saturating_add(1);
                            continue;
                        }
                        FocusedInputRoute::StaleFocus(_) => {
                            report.keys_suppressed_stale_focus =
                                report.keys_suppressed_stale_focus.saturating_add(1);
                            continue;
                        }
                        FocusedInputRoute::UnsupportedEvent(_) => continue,
                    }
                };
                let Some(target_surface) = event.target_surface else {
                    continue;
                };
                if !control_plane_applied
                    && routing_mode == PhysicalInputRoutingMode::ControlPlaneOnly
                {
                    if let Some(handoff) = keyboard_focus_handoff.as_deref_mut() {
                        let changed_target = handoff
                            .target()
                            .is_some_and(|held| held != target_surface);
                        let deferred_press =
                            pressed.then_some((event.serial, event.time_msec));
                        if handoff.defer(target_surface, now_msec, event, seat_layout).is_err() {
                            if changed_target {
                                report.keyboard_focus_handoff_stale_drops = report
                                    .keyboard_focus_handoff_stale_drops
                                    .saturating_add(1);
                            } else {
                                report.keyboard_focus_handoff_capacity_drops = report
                                    .keyboard_focus_handoff_capacity_drops
                                    .saturating_add(1);
                            }
                        } else if let Some(deferred_press) = deferred_press {
                            report.deferred_key_presses.push(deferred_press);
                        }
                    }
                    continue;
                }
                let key = SessionClientPressedKey {
                    surface: target_surface,
                    seat: event.seat,
                    device: event.device,
                    keycode,
                };
                if !pressed && !client_keys.release_is_routable(key) {
                    client_keys.record_routed(key, false);
                    continue;
                }
                let evdev_keycode = keycode;
                if !pressed {
                    let _ = key_repeat.release(event.seat, event.device, evdev_keycode);
                }
                let Some((keycode, state)) = modifiers.map_evdev_key(keycode, pressed) else {
                    continue;
                };
                if !crate::input_proof::physical_text_proof_ignores_evdev_key(evdev_keycode)
                    && let Some(proof) = physical_text_proof.as_deref_mut()
                    && !proof.is_complete() {
                        let observed = PhysicalTextProofEvent {
                            keycode,
                            pressed,
                            state,
                        };
                        if let Err(mismatch) = proof.observe(observed) {
                            return Err(format!(
                            "physical text proof sequence mismatch at event {}: expected keycode={} pressed={} state={} observed keycode={} pressed={} state={}",
                            mismatch.event_index,
                            mismatch.expected.keycode,
                            mismatch.expected.pressed,
                            mismatch.expected.state,
                            mismatch.observed.keycode,
                            mismatch.observed.pressed,
                            mismatch.observed.state,
                        )
                        .into());
                        }
                    }
                let delivery = AuthorityInputDeliveryId::from_raw(*next_input_delivery);
                *next_input_delivery = next_input_delivery
                    .checked_add(1)
                    .ok_or("live-session input delivery ID exhausted")?;
                if !route_bounded_input(
                    input_sender,
                    AuthorityRoutedInput {
                        request: sophia_protocol::RoutedInputRequest {
                            serial: event.serial,
                            seat: event.seat,
                            device: event.device,
                            time_msec: event.time_msec,
                            target_surface,
                            global_position: Point::default(),
                            local_position: Point::default(),
                            kind: event.kind,
                        },
                        route_lease: None,
                        delivery: Some(delivery),
                        mode: AuthorityRoutedInputMode::Deliver,
                        origin: sophia_protocol::AuthorityRoutedInputOrigin::Physical, seat_layout,
                    },
                    if pressed {
                        sophia_protocol::CapacityClass::Ordered
                    } else {
                        sophia_protocol::CapacityClass::TerminatingBoundary
                    },
                    &mut report.ingress_saturation,
                )? {
                    continue;
                }
                if client_keys.record_routed(key, pressed).is_saturated() {
                    report.ingress_saturation.ledger_discarded =
                        report.ingress_saturation.ledger_discarded.saturating_add(1);
                    continue;
                }
                if pressed && !launcher.as_ref().is_some_and(|(capture, _)| capture.blocks_application_keys()) {
                    match key_repeat.arm(
                        KeyRepeatTarget {
                            surface: target_surface,
                            seat: event.seat,
                            device: event.device,
                            keycode: evdev_keycode,
                            source_time_msec: event.time_msec,
                        },
                        now_msec,
                        key_repeat_map.evdev_key_repeats(evdev_keycode),
                    ) {
                        sophia_engine::KeyRepeatArmOutcome::Armed
                        | sophia_engine::KeyRepeatArmOutcome::NotRepeatable => {}
                        sophia_engine::KeyRepeatArmOutcome::SeatCapacityExhausted => {
                            return Err("key repeat seat capacity exhausted".into());
                        }
                    }
                }
                report.keys_routed = report.keys_routed.saturating_add(1);
                report.key_targets.push(target_surface);
                if pressed {
                    report
                        .routed_key_presses
                        .push((event.serial, event.time_msec));
                }
                report.deliveries.push(delivery);
            }
