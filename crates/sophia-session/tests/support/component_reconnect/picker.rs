//! t385: why a picker failed and what became of the request to open it.
//! Requests enter through the catalog queue and the real service pass.
use super::*;
use crate::live_session::{PreparedSessionProfile, SessionApplicationSpec};

const CHILD: &str = "SOPHIA_TEST_PICKER_RECORDS";

/// Run `scenario` in a child, whose output owner is process-wide, and return
/// the retained form of its launcher records.
fn records(scenario: impl FnOnce()) -> Option<Vec<String>> {
    if std::env::var_os(CHILD).is_some() {
        crate::install_session_output(crate::SessionOutput::new(
            |line| eprintln!("{line}"),
            |line| eprintln!("{line}"),
        ))
        .unwrap();
        scenario();
        return None;
    }
    let name = std::thread::current().name().unwrap().to_owned();
    let run = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{log}");
    Some(
        log.lines()
            .filter(|line| {
                line.starts_with("sophia_native_launcher ")
                    || line.contains(" status=catalog_failed ")
            })
            .filter_map(crate::diagnostics::reduced_record)
            .collect(),
    )
}

/// A harness whose application catalog has been scanned, so the launcher
/// service runs every step.
fn picker() -> Harness {
    let mut h = Harness::new();
    let mut selected = h.config.session_profile.candidate().clone();
    selected
        .components
        .shell_components
        .push(ShellComponentConfig {
            id: "menu".into(),
            role: ShellComponentRole::ApplicationLauncher,
            executable: "/absent/menu".into(),
            config: None,
            reservation: None,
            gpu: ShellGpuMode::Denied,
            transport: sophia_config::ShellTransportSelection::NineP2000L,
        });
    h.config.session_profile = PreparedSessionProfile::new(selected).unwrap();
    h.config.application_catalog = Some(sophia_config::ApplicationCatalogConfig {
        name: "apps".into(),
        sources: vec![],
        applications: vec!["app1".into()],
        terminal: None,
        terminal_arguments: vec![],
    });
    h.config.applications.applications.insert(
        "app1".into(),
        SessionApplicationSpec {
            id: "app1".into(),
            executable: "/bin/true".into(),
            arguments: vec![],
            placement_classification: None,
        },
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while !h
        .catalog
        .visit_scan(&h.config, &mut h.launches, Path::new("/nonexistent"))
        .unwrap()
    {
        assert!(Instant::now() < deadline, "catalog scan missing");
        std::thread::sleep(Duration::from_millis(1));
    }
    h
}

/// Service the picker without starting a real process for either slot.
fn turn(h: &mut Harness, presentation: ComponentPresentation) {
    h.owner.retry_at[0] = Some(Instant::now() + Duration::from_secs(60));
    h.owner.retry_at[1] = Some(Instant::now() + Duration::from_secs(60));
    h.service_in(&[output()], presentation);
}

#[test]
fn a_failed_request_names_its_step_and_cause() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, _peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(OutputId::from_raw(9)));
        turn(&mut h, ComponentPresentation::Active);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Revoked
        );
    }) else {
        return;
    };
    assert!(
        rows.iter().any(|row| row
            == "sophia_shell_component schema=1 status=catalog_failed slot=1 connection_epoch=1 content_grant_epoch=1 stage=open_request cause=output_unpublished"),
        "{rows:?}"
    );
}

#[test]
fn a_failure_after_presentation_names_the_input_step() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, _peer, binding) = coordination::present_launcher(&mut h, &[output()]);
        h.owner
            .with_service(key, |service, t| {
                let ShellComponentService::Launcher { content, .. } = service else {
                    panic!("launcher")
                };
                // Queued long before the monotonic clock's present reading.
                assert!(
                    content
                        .queue_input(
                            t,
                            binding,
                            TransactionId::from_raw(100),
                            NativeLauncherInputKind::Text,
                            "synthetic",
                            1
                        )
                        .unwrap()
                );
            })
            .unwrap();
        turn(&mut h, ComponentPresentation::Active);
    }) else {
        return;
    };
    assert!(
        rows.iter().any(|row| row
            == "sophia_shell_component schema=1 status=catalog_failed slot=1 connection_epoch=1 content_grant_epoch=1 stage=input cause=wrong_activation"),
        "{rows:?}"
    );
    assert!(!rows.concat().contains("synthetic"));
}

const NATIVE: &str = "sophia_native_launcher schema=1 ";

/// The request trail alone, as `status=... output=... opening=... [cause=...]`.
fn trail(rows: &[String]) -> Vec<&str> {
    let trail: Vec<_> = rows
        .iter()
        .filter_map(|row| row.strip_prefix(NATIVE))
        .filter(|row| row.starts_with("status=open_"))
        .collect();
    let count = |statuses: &[&str]| {
        trail
            .iter()
            .filter(|row| statuses.contains(&row.split(' ').next().unwrap()))
            .count()
    };
    assert_eq!(
        count(&["status=open_requested"]),
        count(&[
            "status=open_presented",
            "status=open_dropped",
            "status=open_expired"
        ]),
        "every accepted request has one outcome: {trail:?}"
    );
    trail
}

fn opening(h: &mut Harness, key: ComponentConnectionKey) -> Option<u64> {
    h.owner
        .with_service(key, |_, t| t.native_launcher_state())
        .unwrap()
        .map(|(opening, _)| opening.opening)
}

/// Service until the connected picker has been told to open.
fn open(h: &mut Harness, key: ComponentConnectionKey, peer: &mut ShellConnection) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        turn(h, ComponentPresentation::Active);
        peer.poll_io().unwrap();
        if let Some(opening) = opening(h, key) {
            return opening;
        }
        assert!(Instant::now() < deadline, "opening not published");
        std::thread::yield_now();
    }
}

/// Put this picker's pixels on the simulated screen without another visit.
fn show(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    opening: u64,
) -> ContentResourceLease {
    use sophia_protocol::shell_files::ShellFileNativeLauncherRecord;
    use sophia_shell_client::NativeLauncherObservation;
    peer.enqueue_native_launcher_tracked(&ShellFileNativeLauncherRecord {
        transaction: TransactionId::from_raw(80),
        record: ShellNativeLauncherRecord::AllocationRequest(NativeLauncherAllocationRequest {
            grant: key.grant,
            output: OUTPUT,
            opening,
            request_id: 1,
            prior: ContentAllocationId::default(),
            operation: 1,
            edge: 1,
            desired_width: 64,
            desired_height: 16,
            margins: ContentMargins::default(),
        }),
    })
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        turn(h, ComponentPresentation::Active);
        peer.poll_io().unwrap();
        if let Some(NativeLauncherObservation::Content(
            _,
            ShellContentRecord::AllocationResult(result),
        )) = peer.take_native_launcher_observation().unwrap()
        {
            assert_eq!(result.status, 1, "{result:?}");
            break;
        }
        assert!(Instant::now() < deadline, "native allocation not granted");
        std::thread::yield_now();
    }
    let lease = wire::upload(&mut wire::Component(&mut h.owner, key), peer);
    h.backend
        .admit(
            neighbor_frame(lease.clone()),
            LiveShellContentLayer::Launcher,
        )
        .unwrap();
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    lease
}

#[test]
fn a_shown_picker_ends_its_request_once() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        let id = open(&mut h, key, &mut peer);
        let _lease = show(&mut h, key, &mut peer, id);
        for _ in 0..3 {
            turn(&mut h, ComponentPresentation::Active);
        }
        // The picker is on screen, so another request has nothing to do.
        assert!(h.catalog.queue_open(output().id));
        turn(&mut h, ComponentPresentation::Active);
        assert_eq!(opening(&mut h, key), Some(id));
        drop(peer);
        h.service_until_revoked(key);
        turn(&mut h, ComponentPresentation::Active);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_presented output=1 opening=1",
            "status=open_requested output=1 opening=0",
            "status=open_dropped output=1 opening=2 cause=already_open",
        ]
    );
}

#[test]
fn repeated_requests_are_refused_while_one_is_pending() {
    let Some(rows) = records(|| {
        let mut h = picker();
        assert!(h.catalog.queue_open(output().id));
        for _ in 0..3 {
            assert!(!h.catalog.queue_open(output().id));
        }
        turn(&mut h, ComponentPresentation::Unavailable);
        turn(&mut h, ComponentPresentation::Unavailable);
        assert!(!h.catalog.queue_open(OutputId::from_raw(0)));
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_refused output=1 cause=pending",
            "status=open_refused output=1 cause=pending",
            "status=open_refused output=1 cause=pending",
            "status=open_dropped output=1 opening=0 cause=unavailable",
            "status=open_refused output=0 cause=invalid",
        ]
    );
}

#[test]
fn a_request_no_picker_collects_expires() {
    let Some(rows) = records(|| {
        let mut h = picker();
        assert!(h.catalog.queue_open(output().id));
        h.catalog.age_open_request(Duration::from_secs(4));
        turn(&mut h, ComponentPresentation::Active);
        h.catalog.age_open_request(Duration::from_secs(1));
        turn(&mut h, ComponentPresentation::Active);
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        for _ in 0..4 {
            turn(&mut h, ComponentPresentation::Active);
            peer.poll_io().unwrap();
        }
        assert_eq!(opening(&mut h, key), None);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_expired output=1 opening=0",
        ]
    );
}

#[test]
fn shutdown_ends_a_pending_request() {
    let Some(rows) = records(|| {
        let mut h = picker();
        assert!(h.catalog.queue_open(output().id));
        let mut failures = Vec::new();
        h.catalog.stop(&mut h.launches, &mut failures);
        h.catalog.stop(&mut h.launches, &mut failures);
        assert!(failures.is_empty(), "{failures:?}");
        assert!(!h.catalog.queue_open(output().id));
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_dropped output=1 opening=0 cause=stopped",
            "status=open_refused output=1 cause=stopped",
        ]
    );
}
