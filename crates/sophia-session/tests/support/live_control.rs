use super::*;
use crate::live_session::c_sdk_fixture_process as process;
use sophia_protocol::{ControlCommand, ControlOutcome, ControlOwner};
use sophia_runtime::AdminClient;
use std::os::unix::fs::PermissionsExt;

#[test]
#[ignore = "runs a supervised policy process in a Linux namespace; tools/check_control_protocol.sh --live-owner"]
fn real_owner_commits_actions_and_confirms_replacement_commit() {
    owner_run(false);
}

#[test]
#[ignore = "runs a supervised policy process in a Linux namespace; tools/check_control_protocol.sh --live-owner"]
fn real_owner_commits_delegated_focus_and_fences_takeover() {
    owner_run(true);
}

fn owner_run(delegated: bool) {
    let _ = crate::install_session_output(crate::SessionOutput::new(
        |line| eprintln!("{line}"),
        |line| eprintln!("{line}"),
    ));
    let scratch = process::Scratch::new();
    let root = &scratch.0;
    let executable = process::compile(
        root,
        &["nine_p", "wm_files", "wm_session", "launch_auth"],
        "live_control_peer.c",
    );
    let profile = root.join("desktop.kdl");
    std::fs::write(
        &profile,
        if delegated {
            "schema 1\n"
        } else {
            "schema 1\nsession { control \"host-admin\"; }\n"
        },
    )
    .unwrap();
    std::fs::set_permissions(&profile, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut args = vec![
        format!("--desktop-profile={}", profile.display()),
        format!("--wm-process={}", executable.display()),
        "--wm-interface=sophia_wm_v1".into(),
        "--wm-transport=9p2000.L".into(),
    ];
    if delegated {
        args.push("--wm-process-arg=--operator".into());
    }
    let mut config = super::session_config_tests::isolated_session_config(&args).unwrap();
    config.wm_socket_path = root.join("wm.sock");
    config.factotum = Some(SessionFactotum {
        agent: "/unused/fixture-agent".into(),
        pam_helper: "/unused/fixture-helper".into(),
        pam_service: "fixture".into(),
        user: "fixture".into(),
    });
    let mut auth = crate::live_session::tests::lock_provider_factotum::Fixture::new();
    let wake = OwnerWake::new().unwrap();
    let prepared = LiveWmSession::prepare_public_launch(&mut config).unwrap();
    let started = LiveWmSession::activate_public_launch_authenticated(
        &mut config,
        prepared,
        WmStartupContext {
            launches: &mut auth.coordinator,
            namespace: sophia_protocol::NamespaceId::from_raw(2),
            wake: &wake,
            registration: None,
        },
    )
    .unwrap();
    let output = sophia_engine::HeadlessOutput::deterministic();
    let mut wm = LiveWmSession::from_config(&config, &[output], started, None)
        .unwrap()
        .unwrap();
    let mut layout = PersistentLiveLayout::default();
    let lock = crate::session_lock::SessionLockState::new();
    let mut scripting = LiveControlState::with_service(
        (!delegated).then(|| config.control_transport.bind(root, false).unwrap()),
    );
    if delegated {
        scripting.operator = Some(
            crate::operator::AuthenticatedSeat::new(
                crate::operator::Desktop::Disposable,
                &auth.coordinator,
            )
            .unwrap(),
        );
        wm.start_inspection(&mut config, 1, scripting.operator.as_ref());
        assert!(config.inspection_socket.is_none());
        seed_windows(&mut layout);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while wm.committed == 0 {
        auth.tick();
        pump(&mut wm, &mut config, &mut layout, output);
        let public = wm.public.as_ref().unwrap();
        assert!(
            Instant::now() < deadline,
            "initial policy commit: negotiated={} configured={} ready={} queued={} in_flight={:?} degraded={}",
            public.negotiated,
            public.configured,
            public.transport_ready,
            public.queue.len(),
            public.in_flight_request,
            wm.degraded,
        );
    }
    assert!(
        wm.pointer_focus_enabled(),
        "startup must retain the negotiated pointer-focus capability"
    );
    scripting.service(Some(&mut wm), &layout, output, &lock, false, None);
    if delegated {
        delegated_focus(&mut scripting, &mut layout, &mut wm, output, &lock, &wake);
        return;
    }
    let socket = scripting
        .service
        .as_ref()
        .unwrap()
        .socket_path()
        .to_path_buf();
    // The catalog lists the three session operations beside the action.
    let names = scripting
        .catalog
        .commands
        .iter()
        .map(|c| c.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["focus-next", "logout", "reload-profile", "restart-wm"]
    );
    // An agent's action takes the same way, on a ticket of Session's own.
    for cancelled in [true, false] {
        let command = ControlCommand {
            owner: ControlOwner::Policy,
            name: "focus-next".into(),
        };
        let generation = scripting.catalog.generation;
        let ticket = sophia_runtime::ControlTicket::by_session(generation, command).unwrap();
        let public = wm.public.as_mut().unwrap();
        assert!(public.named_action("logout").is_none());
        assert!(public.queue_action(ticket.clone()));
        if cancelled {
            ticket.finish(ControlOutcome::Denied);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        let proposal = loop {
            auth.tick();
            let proposal = wm.poll_request(&mut layout, output, true).unwrap();
            if proposal.is_some() || wm.public.as_ref().unwrap().control_tickets.is_empty() {
                break proposal;
            }
            assert!(Instant::now() < deadline, "an agent's proposal");
            std::thread::sleep(Duration::from_millis(1));
        };
        if cancelled {
            assert!(proposal.is_none() && !ticket.dispatched());
            continue;
        }
        assert!(ticket.dispatched() && ticket.outcome().is_none());
        let result = layout.commit_proposal(proposal.unwrap());
        wm.apply_commit_result(result, None, output.id).unwrap();
        assert_eq!(ticket.outcome(), Some(ControlOutcome::Committed));
    }
    for command in [
        ControlCommand {
            owner: ControlOwner::Policy,
            name: "focus-next".into(),
        },
        ControlCommand {
            owner: ControlOwner::Session,
            name: "restart-wm".into(),
        },
        ControlCommand {
            owner: ControlOwner::Session,
            name: "restart-wm".into(),
        },
    ] {
        let expected = if command.owner == ControlOwner::Policy {
            ControlOutcome::Committed
        } else {
            ControlOutcome::Completed
        };
        let committed_before = wm.committed;
        let epoch_before = wm.public.as_ref().unwrap().connection_epoch;
        let path = socket.clone();
        let client = std::thread::spawn(move || invoke(&path, command));
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut held_proposal = None;
        while held_proposal.is_none() {
            auth.tick();
            scripting.service(Some(&mut wm), &layout, output, &lock, false, None);
            wm.poll_restart(&mut layout, output).unwrap();
            wm.poll_wm_authentication(&mut auth.coordinator, wake.notifier(), &mut layout, output)
                .unwrap();
            held_proposal = wm.poll_request(&mut layout, output, true).unwrap();
            wm.settle_desktop_reload(&mut config, true).unwrap();
            if client.is_finished() {
                panic!("premature result: {:?}", client.join().unwrap());
            }
            assert!(Instant::now() < deadline, "scripted proposal");
            std::thread::sleep(Duration::from_millis(1));
        }
        // A fully received policy proposal is still not a successful command.
        std::thread::sleep(Duration::from_millis(30));
        assert!(!client.is_finished());
        let result = layout.commit_proposal(held_proposal.unwrap());
        let settlement = wm.apply_commit_result(result, None, output.id).unwrap();
        assert!(
            settlement.physical_action.is_none(),
            "scripts cannot claim physical input evidence"
        );
        while !client.is_finished() {
            scripting.service(Some(&mut wm), &layout, output, &lock, false, None);
            assert!(Instant::now() < deadline, "terminal scripting outcome");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(client.join().unwrap(), expected);
        assert_eq!(wm.committed, committed_before + 1);
        assert!(wm.pointer_focus_enabled());
        if expected == ControlOutcome::Completed {
            assert_eq!(
                wm.public.as_ref().unwrap().connection_epoch,
                epoch_before + 1
            );
        }
    }
    // A queued action cannot follow a changed private mapping in the same
    // owner turn that accepted it, before catalog republication runs.
    let path = socket.clone();
    let stale = std::thread::spawn(move || {
        invoke(
            &path,
            ControlCommand {
                owner: ControlOwner::Policy,
                name: "focus-next".into(),
            },
        )
    });
    let before = wm.committed;
    let deadline = Instant::now() + Duration::from_secs(3);
    while wm.public.as_ref().unwrap().control_tickets.is_empty() {
        scripting.service(Some(&mut wm), &layout, output, &lock, false, None);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    wm.public.as_mut().unwrap().control_generation = 0;
    while !stale.is_finished() {
        assert!(
            wm.poll_request(&mut layout, output, true)
                .unwrap()
                .is_none()
        );
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(stale.join().unwrap(), ControlOutcome::Stale);
    assert_eq!(wm.committed, before);

    // reload-profile raises the owner loop's reload request and settles only
    // on the reload owner's outcome, never on hand-off.
    scripting.service(Some(&mut wm), &layout, output, &lock, false, None);
    let path = socket.clone();
    let reload = std::thread::spawn(move || {
        invoke(
            &path,
            ControlCommand {
                owner: ControlOwner::Session,
                name: "reload-profile".into(),
            },
        )
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut requested = SessionControlRequests::default();
    while !requested.reload_profile {
        scripting.service(Some(&mut wm), &layout, output, &lock, false, None);
        requested = scripting.take_session_requests();
        assert!(Instant::now() < deadline, "reload request raised");
        std::thread::sleep(Duration::from_millis(1));
    }
    std::thread::sleep(Duration::from_millis(30));
    assert!(!reload.is_finished(), "a handed-off reload is not settled");
    scripting.settle_reload(DesktopProfileReloadOutcome::Unchanged, &wm);
    while !reload.is_finished() {
        scripting.service(Some(&mut wm), &layout, output, &lock, false, None);
        assert!(Instant::now() < deadline, "reload settlement");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(reload.join().unwrap(), ControlOutcome::Unchanged);

    // logout raises the logout request and completes once admitted.
    let path = socket.clone();
    let logout = std::thread::spawn(move || {
        invoke(
            &path,
            ControlCommand {
                owner: ControlOwner::Session,
                name: "logout".into(),
            },
        )
    });
    let mut requested = SessionControlRequests::default();
    while !logout.is_finished() {
        scripting.service(Some(&mut wm), &layout, output, &lock, false, None);
        let taken = scripting.take_session_requests();
        requested.logout |= taken.logout;
        assert!(Instant::now() < deadline, "logout settlement");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(requested.logout);
    assert_eq!(logout.join().unwrap(), ControlOutcome::Completed);
    drop(scripting);
    drop(wm);
}

fn invoke(path: &std::path::Path, command: ControlCommand) -> ControlOutcome {
    AdminClient::connect(path)
        .unwrap()
        .invoke(command)
        .unwrap()
        .1
}

fn pump(
    wm: &mut LiveWmSession,
    config: &mut PersistentXtermSessionConfig,
    layout: &mut PersistentLiveLayout,
    output: sophia_engine::HeadlessOutput,
) {
    wm.poll_restart(layout, output).unwrap();
    if let Some(proposal) = wm.poll_request(layout, output, true).unwrap() {
        let result = layout.commit_proposal(proposal);
        wm.apply_commit_result(result, None, output.id).unwrap();
    }
    // The real loop commits the staged action configuration at input-idle.
    // A configuration receipt alone does not make its catalog available.
    wm.settle_desktop_reload(config, true).unwrap();
    std::thread::sleep(Duration::from_millis(1));
}

fn seed_windows(layout: &mut PersistentLiveLayout) {
    let client = sophia_protocol::AuthorityClientId::from_raw(1);
    let mut batch = crate::live_session::wm_update_coordinator_batch(TransactionId::from_raw(1));
    batch.client = Some(client);
    for index in 1..=2 {
        let surface = SurfaceId::new(index, 1);
        let geometry = Rect {
            x: (index as i32 - 1) * 360 + 20,
            y: 40,
            width: 300,
            height: 200,
        };
        add_test_surface_route(&mut batch, surface, client);
        batch.surface_presentations.push(
            sophia_protocol::AuthoritySurfacePresentationObservation {
                surface,
                role: sophia_protocol::SurfacePresentationRole::PolicyManaged,
                kind: sophia_protocol::LayoutNodeKind::Toplevel,
                placement_preference: sophia_protocol::SurfacePlacementPreference::Default,
                owner: None,
                stack_rank: index,
                mapped: true,
                geometry,
                constraints: sophia_protocol::SurfaceConstraints {
                    min_size: None,
                    max_size: None,
                },
                generation: 1,
            },
        );
        let layer = wm_session_tests::test_layer(surface, geometry);
        layout
            .layout_epochs
            .record_committed(surface, layer.source_size);
        layout.layers.insert(surface, layer);
    }
    layout.observe_authority_batch(&batch);
}

fn delegated_focus(
    scripting: &mut LiveControlState,
    layout: &mut PersistentLiveLayout,
    wm: &mut LiveWmSession,
    output: sophia_engine::HeadlessOutput,
    lock: &crate::session_lock::SessionLockState,
    wake: &OwnerWake,
) {
    use std::os::fd::OwnedFd;
    use std::process::{Command, Stdio};
    let peer = std::env::var_os("SOPHIA_OPERATOR_PEER");
    let signer = super::operator_admission::Signer::new(42);
    let observer = super::operator_admission::Signer::new(43);
    assert!(scripting.service.is_none());
    let mut commands = (*scripting.catalog).clone();
    commands
        .commands
        .retain(|c| c.owner == ControlOwner::Policy);
    assert_eq!(commands.commands.len(), 1);
    let grant =
        |scripting: &mut LiveControlState,
         inspection: Option<sophia_runtime::inspection::OperatorInspectionSource>| {
            let mut scope = commands.clone();
            if inspection.is_some() {
                scope.commands.clear();
            }
            // The trusted fixture supplies transport facts. Both signers
            // prove enrollment and every invocation through real Factotum.
            let operator = scripting.operator.as_mut().unwrap();
            operator.interrupt();
            let signer = if inspection.is_some() {
                &observer
            } else {
                &signer
            };
            let streams =
                signer.isolated_grant(operator, lock, &scripting.catalog, scope, inspection);
            scripting.set_owner_wake(&wake.notifier());
            streams
        };
    let focus = |wm: &mut LiveWmSession, scripting: &mut LiveControlState| {
        wm.service_inspection(false);
        let public = wm.public.as_ref().unwrap();
        let scene = inspection_snapshot(public, 1, public.connection_epoch);
        assert_eq!(scene.state, InspectionState::Ready);
        assert_eq!(scene.surfaces.len(), 2);
        if let Some(peer) = &peer {
            let source = public
                .inspection
                .as_ref()
                .unwrap()
                .service
                .operator_source()
                .unwrap();
            let stream = grant(scripting, Some(source)).inspection.unwrap();
            let output = Command::new(peer)
                .args(["-", "-", "operator-view"])
                .stdin(Stdio::from(OwnedFd::from(stream)))
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            let decoded =
                sophia_protocol::inspection::decode_inspection_snapshot(&output.stdout).unwrap();
            assert_eq!(decoded.snapshot, scene);
        }
        scene.outputs[0].focus.unwrap().index
    };
    assert_eq!(focus(wm, scripting), 1);
    let mut controls = SessionControlQueue::default();
    let pid = rustix::process::Pid::from_raw(wm.supervisor.child_id().unwrap() as i32).unwrap();
    for expected in [
        ControlOutcome::Committed,
        ControlOutcome::Rejected,
        ControlOutcome::Denied,
        ControlOutcome::Stale,
    ] {
        let stream = grant(scripting, None).commands.unwrap();
        let commands = commands.clone();
        let external = peer
            .clone()
            .filter(|_| expected == ControlOutcome::Committed);
        let child = std::thread::spawn(move || {
            if let Some(peer) = external {
                let status = Command::new(peer)
                    .args(["-", "-", "operator-owner"])
                    .stdin(Stdio::from(OwnedFd::from(stream)))
                    .status()
                    .unwrap();
                assert!(status.success());
                return;
            }
            let mut client = AdminClient::over(stream).unwrap();
            assert_eq!(client.commands().unwrap(), commands);
            let outcome = client.invoke(commands.commands[0].clone());
            if expected == ControlOutcome::Denied {
                assert!(outcome.is_err() || outcome.unwrap().1 == ControlOutcome::Denied);
            } else {
                assert_eq!(outcome.unwrap().1, expected);
            }
        });
        let before = wm.topology_policy_commit_serial();
        let deadline = Instant::now() + Duration::from_secs(5);
        let proposal = loop {
            scripting.service(Some(wm), layout, output, lock, false, None);
            if let Some(proposal) = wm.poll_request(layout, output, true).unwrap() {
                break proposal;
            }
            assert!(!child.is_finished() && Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(
            proposal.focus.unwrap().index(),
            if expected == ControlOutcome::Committed {
                2
            } else {
                1
            }
        );
        if expected == ControlOutcome::Denied {
            scripting.interrupt_operator(crate::diagnostics::assistant::Stage::SeatChanged);
        }
        if expected == ControlOutcome::Stale {
            wm.public.as_mut().unwrap().control_generation = 0;
        }
        let result = wm.stage_policy(layout, proposal, &mut controls).unwrap();
        assert_eq!(controls.pending_len(), 0);
        if expected != ControlOutcome::Committed {
            assert!(result.is_none());
            assert_eq!(wm.topology_policy_commit_serial(), before);
        } else {
            let settled = wm
                .apply_commit_result(result.unwrap(), None, output.id)
                .unwrap();
            assert!(settled.physical_action.is_none() && settled.session_action.is_none());
            assert_eq!(wm.topology_policy_commit_serial(), before + 1);
        }
        child.join().unwrap();
        assert_eq!(focus(wm, scripting), 2);
        assert!(layout.pending.is_none());
        assert!(wm.public.as_ref().unwrap().control_tickets.is_empty());
    }
    policy_file_recovery::assert_peer_success(pid);
}
