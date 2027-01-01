#![cfg(test)]

//! Retry spacing across the failures a slot can have: refused starts, stops
//! after a service failure, and the healthy tenure that starts the count
//! afresh. The public scheduler contract is exercised in
//! `tests/shell_component_processes.rs`; these reach the count itself.

use super::*;
use std::time::{Duration, Instant};

#[cfg(all(
    feature = "native-pixel-pull",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[test]
fn linux_shell_request_follows_the_selected_plan_until_shutdown() {
    use crate::launch_authentication::LaunchCoordinator;
    use crate::live_session::c_sdk_fixture_process::Scratch;
    use crate::live_session::tests::lock_provider_factotum;

    let root = Scratch::new();
    let config = root.0.join("panel.kdl");
    std::fs::write(&config, b"").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut owner = session_with_config(&root.0, Some(config.clone()));
    owner.enable_frame_transactions(false, false).unwrap();
    let namespaces = lock_provider_factotum::namespaces();
    let launches = LaunchCoordinator::new(Default::default(), namespaces.clone());
    owner
        .authenticate(&launches, &mut namespaces.lock().unwrap())
        .unwrap();
    let Some(key) = owner.processes.reserve_linux_shell_fixture(0) else {
        return;
    };
    let request = owner.linux_request(key).unwrap();
    assert_eq!(
        request.executable,
        Path::new("/nonexistent-sophia-component")
    );
    assert_eq!(request.inputs.shell().path(), root.0.join("bar/t533.9p"));
    let panel = request.inputs.panel().unwrap();
    assert_eq!(panel.config(), config);
    assert_eq!(panel.thickness().get(), 28);
    assert!(panel.reader().is_none());
    request.inputs.check_before_spawn().unwrap();
    owner.request_shutdown().unwrap();
    assert!(owner.linux_request(key).is_err());
}

fn session(root: &Path) -> ShellComponentSession {
    session_with_config(root, None)
}

fn session_with_config(root: &Path, config: Option<std::path::PathBuf>) -> ShellComponentSession {
    let selection = ShellComponentConfig {
        id: "bar".into(),
        role: ShellComponentRole::Bar,
        executable: "/nonexistent-sophia-component".into(),
        config,
        reservation: None,
        gpu: ShellGpuMode::Denied,
        transport: Default::default(),
        services: Vec::new(),
        service_actions: Vec::new(),
        pointer: Default::default(),
        each_output: false,
        preferred_output: None,
    };
    let mut owner = ShellComponentSession::prepare(
        &[selection],
        28,
        None,
        root,
        ShellContentAdmissionPolicy::Granted {
            discrete_input: true,
        },
    )
    .unwrap();
    owner.set_presentation_available(true).unwrap();
    owner
}

fn retire(mut owner: ShellComponentSession, root: &Path) {
    let outputs = [sophia_engine::HeadlessOutput {
        id: sophia_protocol::OutputId::from_raw(1),
        size: sophia_protocol::Size {
            width: 64,
            height: 64,
        },
        scale: 1,
    }];
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    owner.request_shutdown().unwrap();
    owner.poll(1024).unwrap();
    owner.settle_revocations(Some(&mut runtime)).unwrap();
    assert!(owner.finish_after_backend_drop(()).unwrap().1.quiescent());
    drop(owner);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn authenticated_startup_timeout_counts_once() {
    use crate::launch_authentication::LaunchCoordinator;
    use crate::live_session::tests::lock_provider_factotum;

    let root = std::env::temp_dir().join(format!("component-auth-timeout-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut owner = session(&root);
    let namespaces = lock_provider_factotum::namespaces();
    let mut launches = LaunchCoordinator::new(Default::default(), namespaces.clone());
    owner
        .authenticate(&launches, &mut namespaces.lock().unwrap())
        .unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let key = owner.start_next(Instant::now(), |_| true).unwrap().unwrap();
    assert!(owner.process_retained(key));
    #[cfg(all(
        feature = "experimental-output-host",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    let each = {
        let mut selected = owner.plans[0].selection().clone();
        selected.each_output = true;
        owner.refresh_bar_output(Some(&selected)).unwrap();
        assert!(!owner.plans[0].selection().each_output);
        assert_eq!(owner.attempt(0), Some(key));
        selected
    };
    // No authority is available. Advance the launch clock past its deadline.
    let expired = Instant::now() + Duration::from_secs(11);
    let visit = owner
        .processes
        .visit_authenticated(1024, &mut launches, wake.notifier(), expired);
    assert!(visit.processes.iter().flatten().any(|event| matches!(event,
        ComponentProcessEvent::Failed(k, _) if *k == key)));
    owner
        .finish_poll(visit, ShellComponentProcesses::turn_connected)
        .unwrap();
    owner
        .poll_authenticated(1024, &mut launches, wake.notifier())
        .unwrap();
    assert!(!owner.process_retained(key));
    assert_eq!(owner.failures[0], 1);
    assert_eq!(owner.started_at[0], None);
    #[cfg(all(
        feature = "experimental-output-host",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    {
        let outputs = [sophia_engine::HeadlessOutput {
            id: sophia_protocol::OutputId::from_raw(1),
            size: sophia_protocol::Size {
                width: 64,
                height: 64,
            },
            scale: 1,
        }];
        let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
        owner.settle_revocations(Some(&mut runtime)).unwrap();
        owner.refresh_bar_output(Some(&each)).unwrap();
        assert!(owner.plans[0].selection().each_output);
        assert_eq!(owner.failures[0], 1);
        let mut named = each;
        named.each_output = false;
        named.preferred_output = Some("DP-1".into());
        owner.refresh_bar_output(Some(&named)).unwrap();
        assert_eq!(owner.plans[0].selection(), &named);
    }
    retire(owner, &root);
}

#[test]
fn a_service_failure_counts_like_a_refused_start() {
    let root =
        std::env::temp_dir().join(format!("component-service-failure-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut owner = session(&root);
    let now = Instant::now();

    // A refused start is the first failure, at the base interval.
    assert!(owner.start_next(now, |_| true).is_err());
    assert_eq!(owner.failures[0], 1);
    assert_eq!(owner.retry_at[0], Some(now + RETRY_BASE));
    assert_eq!(owner.entered_backoff, None);

    // The component then stopped after failing in service: the second
    // failure, and the one at which the spacing first widens.
    assert!(owner.record_service_failure(0, now).unwrap());
    assert_eq!(owner.failures[0], 2);
    assert_eq!(owner.retry_at[0], Some(now + 2 * RETRY_BASE));

    // A third is spaced further and is not the transition again.
    assert!(!owner.record_service_failure(0, now).unwrap());
    assert_eq!(owner.failures[0], 3);
    assert_eq!(owner.retry_at[0], Some(now + 4 * RETRY_BASE));

    assert!(owner.record_service_failure(1, now).is_err());
    retire(owner, &root);
}

#[test]
fn a_healthy_tenure_starts_the_count_afresh() {
    let root =
        std::env::temp_dir().join(format!("component-healthy-tenure-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut owner = session(&root);
    let now = Instant::now();

    // An old run of failures, then a start that succeeded at `now`.
    owner.failures[0] = 5;
    owner.started_at[0] = Some(now);
    // Failing within the tenure continues the run.
    let within = now + HEALTHY_TENURE - Duration::from_millis(1);
    assert!(!owner.record_service_failure(0, within).unwrap());
    assert_eq!(owner.failures[0], 6);
    assert_eq!(owner.started_at[0], None);

    // Failing after a healthy tenure is the first failure of a new run.
    owner.started_at[0] = Some(now);
    let later = now + HEALTHY_TENURE;
    assert!(!owner.record_service_failure(0, later).unwrap());
    assert_eq!(owner.failures[0], 1);
    assert_eq!(owner.retry_at[0], Some(later + RETRY_BASE));

    // A refused start after a healthy tenure counts the same way, and does
    // not report a backoff transition it did not make.
    let due = later + RETRY_BASE;
    owner.failures[0] = 5;
    owner.started_at[0] = Some(now);
    assert!(owner.start_next(due, |_| true).is_err());
    assert_eq!(owner.failures[0], 1);
    assert_eq!(owner.entered_backoff, None);
    assert_eq!(owner.retry_at[0], Some(due + RETRY_BASE));
    retire(owner, &root);
}

// An unsupported kernel spends the attempt even earlier. Exercise the
// same ordinary retry and disabled control with no child to reap.
#[cfg(feature = "experimental-panel-transfer")]
fn refused_before_launch(owner: &mut ShellComponentSession, now: Instant) -> bool {
    #[cfg(feature = "experimental-resident-transfer")]
    {
        use std::os::fd::AsFd;
        let (probe, _) = std::os::unix::net::UnixStream::pair().unwrap();
        if let Err(e) = sophia_linux_peer::byte_stream::restrict(probe.as_fd()) {
            assert_eq!(
                e.raw_os_error(),
                Some(rustix::io::Errno::NOPROTOOPT.raw_os_error())
            );
            assert_eq!(
                owner.start_next(now, |_| true).unwrap_err().to_string(),
                "descriptor_policy"
            );
            assert!(owner.processes.attempt(0).is_none());
            assert!(!owner.pilot.as_ref().unwrap().selects(0));
            assert!(owner.start_next(now, |_| true).unwrap().is_none());
            eprintln!("descriptor policy unavailable, trial spent before launch");
            return true;
        }
    }
    #[cfg(not(feature = "experimental-resident-transfer"))]
    let _ = (owner, now);
    false
}

#[cfg(feature = "experimental-panel-transfer")]
#[test]
fn private_panel_reaps_and_settles_before_one_replacement_and_never_after_shutdown() {
    use super::super::private_panel::Pilot;
    use crate::launch_authentication::LaunchCoordinator;
    use crate::live_session::tests::lock_provider_factotum;

    for mode in ["before", "before-control"] {
        let root = std::env::temp_dir().join(format!("panel-{mode}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut owner = session(&root);
        owner.pilot = Pilot::scheduled_fixture(0, mode);
        let namespaces = lock_provider_factotum::namespaces();
        let mut launches = LaunchCoordinator::new(Default::default(), namespaces.clone());
        owner
            .authenticate(&launches, &mut namespaces.lock().unwrap())
            .unwrap();
        let wake = sophia_wake::Wake::new().unwrap();
        let now = Instant::now();
        let later = now + Duration::from_secs(20);
        let first = if refused_before_launch(&mut owner, now) {
            None
        } else {
            let first = owner.start_next(now, |_| true).unwrap().unwrap();
            assert!(owner.process_retained(first));
            assert!(owner.fail_before_service(first).unwrap());
            assert!(!owner.fail_before_service(first).unwrap());
            assert!(owner.start_next(later, |_| true).unwrap().is_none());
            owner
                .poll_authenticated(1024, &mut launches, wake.notifier())
                .unwrap();
            assert!(!owner.process_retained(first));
            assert!(owner.start_next(later, |_| true).unwrap().is_none());
            Some(first)
        };
        let mut runtime = LiveProductionVisualRuntime::new(
            &[sophia_engine::HeadlessOutput {
                id: sophia_protocol::OutputId::from_raw(1),
                size: sophia_protocol::Size {
                    width: 64,
                    height: 64,
                },
                scale: 1,
            }],
            None,
        )
        .unwrap();
        owner.settle_revocations(Some(&mut runtime)).unwrap();
        let replacement = owner.start_next(later, |_| true).unwrap();
        if mode == "before" {
            let next = replacement.unwrap();
            if let Some(first) = first {
                assert_ne!(first.grant, next.grant);
                assert!(!owner.fail_before_service(first).unwrap());
            }
            assert!(!owner.fail_before_service(next).unwrap());
            assert!(
                owner
                    .processes
                    .connections()
                    .socket_path(0)
                    .unwrap()
                    .ends_with("shell.sock")
            );
            owner
                .start_next(later + Duration::from_secs(11), |_| true)
                .unwrap();
            // Late evidence cannot kill the known panel.
            assert!(!owner.pilot_blocked(0));
            assert!(owner.process_retained(next));
            assert_ne!(
                owner.processes.phase(next).unwrap(),
                ComponentConnectionPhase::Revoked
            );
            owner.stop(next).unwrap();
            owner
                .poll_authenticated(1024, &mut launches, wake.notifier())
                .unwrap();
            owner.settle_revocations(Some(&mut runtime)).unwrap();
        } else {
            assert!(replacement.is_none());
            assert!(owner.start(0).is_err());
        }
        owner.request_shutdown().unwrap();
        assert!(
            owner
                .start_next(later + Duration::from_secs(120), |_| true)
                .unwrap()
                .is_none()
        );
        retire(owner, &root);
    }
}

#[cfg(feature = "experimental-panel-transfer")]
#[test]
fn private_panel_failed_rollback_launch_returns_to_normal_spacing() {
    use super::super::private_panel::Pilot;
    use crate::launch_authentication::LaunchCoordinator;
    use crate::live_session::tests::lock_provider_factotum;

    let root = std::env::temp_dir().join(format!("panel-retry-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("bar.kdl");
    std::fs::write(&file, b"").unwrap();
    let mut owner = session_with_config(&root, Some(file.clone()));
    let namespaces = lock_provider_factotum::namespaces();
    let mut launches = LaunchCoordinator::new(Default::default(), namespaces.clone());
    owner
        .authenticate(&launches, &mut namespaces.lock().unwrap())
        .unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    std::fs::remove_file(&file).unwrap();
    owner.pilot = Pilot::scheduled_fixture(0, "before");
    let now = Instant::now();
    let mut runtime = LiveProductionVisualRuntime::new(
        &[sophia_engine::HeadlessOutput {
            id: sophia_protocol::OutputId::from_raw(1),
            size: sophia_protocol::Size {
                width: 64,
                height: 64,
            },
            scale: 1,
        }],
        None,
    )
    .unwrap();
    // The configured file disappears for both attempts, then returns.
    for at in [now, now + RETRY_BASE] {
        assert!(owner.start_next(at, |_| true).is_err());
        owner.poll(1024).unwrap();
        owner.settle_revocations(Some(&mut runtime)).unwrap();
    }
    assert!(!owner.pilot_blocked(0));
    std::fs::write(&file, b"").unwrap();
    assert!(
        owner
            .start_next(now + 2 * RETRY_BASE, |_| true)
            .unwrap()
            .is_none()
    );
    let next = owner
        .start_next(now + 3 * RETRY_BASE, |_| true)
        .unwrap()
        .unwrap();
    assert!(!owner.fail_before_service(next).unwrap());
    owner.stop(next).unwrap();
    owner
        .poll_authenticated(1024, &mut launches, wake.notifier())
        .unwrap();
    retire(owner, &root);
}

#[cfg(feature = "experimental-panel-transfer")]
#[test]
fn private_panel_pause_during_trial_then_again_before_rollback_picture() {
    use super::super::private_panel::Pilot;
    use crate::launch_authentication::LaunchCoordinator;
    use crate::live_session::tests::lock_provider_factotum;
    let root = std::env::temp_dir().join(format!("panel-pause-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut owner = session(&root);
    owner.pilot = Pilot::scheduled_fixture(0, "after");
    #[cfg(feature = "experimental-panel-default")]
    owner.enable_frame_transactions(true, true).unwrap();
    let mut runtime = LiveProductionVisualRuntime::new(
        &[sophia_engine::HeadlessOutput {
            id: sophia_protocol::OutputId::from_raw(1),
            size: sophia_protocol::Size {
                width: 64,
                height: 64,
            },
            scale: 1,
        }],
        None,
    )
    .unwrap();
    let namespaces = lock_provider_factotum::namespaces();
    let mut launches = LaunchCoordinator::new(Default::default(), namespaces.clone());
    owner
        .authenticate(&launches, &mut namespaces.lock().unwrap())
        .unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let mut at = Instant::now();
    let mut grants = Vec::new();
    let refused = refused_before_launch(&mut owner, at);
    if refused {
        at += Duration::from_secs(20);
    }
    for attempt in 0..3 {
        let key = owner.start_next(at, |_| true).unwrap().unwrap();
        assert!(!grants.contains(&key.grant));
        grants.push(key.grant);
        // Deterministically pause after reservation and before any picture.
        // On recovery and subsequent losses only the ordinary listener remains.
        #[cfg(feature = "experimental-resident-transfer")]
        {
            assert!(owner.ready[key.slot].is_none());
            let private = attempt == 0 && !refused;
            let expected = if private { "t533.9p" } else { "shell.sock" };
            assert!(
                owner
                    .processes
                    .connections()
                    .socket_path(key.slot)
                    .unwrap()
                    .ends_with(expected)
            );
        }
        owner.note_panel_pause("topology_rebuild");
        owner.set_presentation_available(false).unwrap();
        assert_eq!(
            owner.processes.connections().trial_cause(key),
            (attempt == 0 && !refused).then_some("outputs_changed")
        );
        owner
            .poll_authenticated(1024, &mut launches, wake.notifier())
            .unwrap();
        owner.settle_revocations(Some(&mut runtime)).unwrap();
        at += Duration::from_secs(20);
        assert!(owner.start_next(at, |_| true).unwrap().is_none());
        owner.set_presentation_available(true).unwrap();
    }
    retire(owner, &root);
}

#[cfg(feature = "experimental-panel-transfer")]
#[test]
fn private_panel_missing_authentication_is_refused_before_reservation() {
    use super::super::private_panel::Pilot;
    let root = std::env::temp_dir().join(format!("panel-no-auth-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut owner = session(&root);
    owner.pilot = Pilot::scheduled_fixture(0, "observe");
    let now = Instant::now();
    let error = owner.start_next(now, |_| true).unwrap_err();
    assert_eq!(error.to_string(), "no_fresh_authentication");
    assert!(owner.processes.attempt(0).is_none());
    assert!(!owner.pilot.as_ref().unwrap().selects(0));
    assert!(owner.start_next(now, |_| true).unwrap().is_none());
    retire(owner, &root);
}

#[cfg(all(
    feature = "experimental-panel-transfer",
    feature = "experimental-native-frame-transaction",
    not(feature = "experimental-panel-default")
))]
#[test]
fn private_panel_refuses_lean_before_starting_a_trial_process() {
    use super::super::private_panel::Pilot;
    use crate::launch_authentication::LaunchCoordinator;
    use crate::live_session::tests::lock_provider_factotum;
    let root = std::env::temp_dir().join(format!("panel-lean-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut owner = session(&root);
    owner.pilot = Pilot::scheduled_fixture(0, "observe");
    owner.processes.enable_lean_frame_transactions().unwrap();
    let namespaces = lock_provider_factotum::namespaces();
    let launches = LaunchCoordinator::new(Default::default(), namespaces.clone());
    owner
        .authenticate(&launches, &mut namespaces.lock().unwrap())
        .unwrap();
    let now = Instant::now();
    let error = owner.start_next(now, |_| true).unwrap_err();
    assert_eq!(error.to_string(), "frame_transactions");
    assert!(owner.processes.attempt(0).is_none());
    assert!(!owner.pilot.as_ref().unwrap().selects(0));
    assert!(owner.start_next(now, |_| true).unwrap().is_none());
    retire(owner, &root);
}
