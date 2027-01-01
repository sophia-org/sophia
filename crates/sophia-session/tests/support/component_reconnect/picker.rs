//! t385: why a picker failed and what became of the request to open it.
//! Requests enter through the catalog queue and the real service pass.
use super::*;
use crate::live_session::{PreparedSessionProfile, SessionApplicationSpec};

#[path = "picker_deferral.rs"]
mod deferral;
#[path = "picker_keyboard.rs"]
mod keyboard;
#[path = "picker_scan.rs"]
mod scan;

const CHILD: &str = "SOPHIA_TEST_PICKER_RECORDS";

/// Run `scenario` in a child, whose output owner is process-wide, and return
/// the retained form of its launcher records.
fn records(scenario: impl FnOnce()) -> Option<Vec<String>> {
    records_where(scenario, |line| {
        line.starts_with("sophia_native_launcher ") || line.contains(" status=catalog_failed ")
    })
}

fn records_where(scenario: impl FnOnce(), keep: impl Fn(&str) -> bool) -> Option<Vec<String>> {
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
            .filter(|line| keep(line))
            .filter_map(crate::diagnostics::reduced_record)
            .collect(),
    )
}

/// A harness with a launcher selected and its catalog scan not begun.
fn unscanned() -> Harness {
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
            services: Vec::new(),
            service_actions: Vec::new(),
            pointer: Default::default(),
            each_output: false,
            preferred_output: None,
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
    h
}

/// A harness whose application catalog has been scanned, so the launcher
/// service runs every step.
fn picker() -> Harness {
    let mut h = unscanned();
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

/// Ask for a place 64 wide, or for a new size of `prior`, through the real
/// service pass.
fn place(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    opening: u64,
    request_id: u64,
    prior: ContentAllocationId,
    desired_height: u32,
) -> sophia_protocol::ContentAllocationResult {
    use sophia_protocol::shell_files::ShellFileNativeLauncherRecord;
    use sophia_shell_client::NativeLauncherObservation;
    let first = prior == ContentAllocationId::default();
    peer.enqueue_native_launcher_tracked(&ShellFileNativeLauncherRecord {
        transaction: TransactionId::from_raw(79 + request_id),
        record: ShellNativeLauncherRecord::AllocationRequest(NativeLauncherAllocationRequest {
            grant: key.grant,
            output: OUTPUT,
            opening,
            request_id,
            prior,
            operation: if first { 1 } else { 2 },
            edge: 1,
            desired_width: 64,
            desired_height,
            margins: ContentMargins::default(),
        }),
    })
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        turn(h, ComponentPresentation::Active);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Connected,
            "the picker must outlive its request"
        );
        peer.poll_io().unwrap();
        if let Some(NativeLauncherObservation::Content(
            _,
            ShellContentRecord::AllocationResult(result),
        )) = peer.take_native_launcher_observation().unwrap()
        {
            assert_eq!(result.allocation_request_id, request_id);
            return result;
        }
        assert!(Instant::now() < deadline, "native allocation not answered");
        std::thread::yield_now();
    }
}

/// Give this picker an allocation and one uploaded image, not yet shown.
fn draw(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    opening: u64,
) -> ContentResourceLease {
    let result = place(h, key, peer, opening, 1, ContentAllocationId::default(), 16);
    assert_eq!(result.status, 1, "{result:?}");
    wire::upload(&mut wire::Component(&mut h.owner, key), peer)
}

/// A picker may cover half of this output, 64x16 of 64x32.
#[test]
fn a_picker_over_the_coverage_limit_is_refused_and_may_ask_again() {
    let mut h = picker();
    let (key, mut peer) = wire::connect(&mut h.owner, 1);
    assert!(h.catalog.queue_open(output().id));
    let id = open(&mut h, key, &mut peer);
    let held = |h: &mut Harness| {
        h.owner
            .with_service(key, |_, t| t.content_allocation_snapshots())
            .unwrap()
    };
    let refused = (2, ContentReason::Budget as u16);
    let none = ContentAllocationId::default();

    let over = place(&mut h, key, &mut peer, id, 1, none, 17);
    assert_eq!((over.status, over.reason), refused);
    assert!(held(&mut h).is_empty());

    let fits = place(&mut h, key, &mut peer, id, 2, none, 16);
    assert_eq!(fits.status, 1, "{fits:?}");
    let before = held(&mut h);
    assert_eq!(before.len(), 1);

    let over = place(&mut h, key, &mut peer, id, 3, fits.allocation, 17);
    assert_eq!((over.status, over.reason), refused);
    assert_eq!(held(&mut h), before);
    assert_eq!(opening(&mut h, key), Some(id));
}

/// Put this picker's pixels on the simulated screen without another visit.
fn show(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    opening: u64,
) -> ContentResourceLease {
    let lease = draw(h, key, peer, opening);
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

#[test]
fn a_request_survives_one_picker_restart() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (first, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        open(&mut h, first, &mut peer);
        drop(peer);
        h.service_until_revoked(first);
        turn(&mut h, ComponentPresentation::Active);
        let (second, mut peer) = wire::connect(&mut h.owner, 1);
        let id = open(&mut h, second, &mut peer);
        let _lease = show(&mut h, second, &mut peer, id);
        turn(&mut h, ComponentPresentation::Active);
        // Presented is final: a later failure asks nobody else to open.
        drop(peer);
        h.service_until_revoked(second);
        assert_closed_replacement(&mut h);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_retried output=1 opening=1",
            "status=open_sent output=1 opening=2",
            "status=open_presented output=1 opening=2",
        ]
    );
}

/// A replacement picker is served normally and never told to open.
fn assert_closed_replacement(h: &mut Harness) {
    let (key, mut peer) = wire::connect(&mut h.owner, 1);
    for _ in 0..8 {
        turn(h, ComponentPresentation::Active);
        peer.poll_io().unwrap();
    }
    assert_eq!(opening(h, key), None);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
}

#[test]
fn a_second_picker_failure_ends_the_request() {
    let Some(rows) = records(|| {
        let mut h = picker();
        assert!(h.catalog.queue_open(output().id));
        for _ in 0..2 {
            let (key, mut peer) = wire::connect(&mut h.owner, 1);
            open(&mut h, key, &mut peer);
            drop(peer);
            h.service_until_revoked(key);
            turn(&mut h, ComponentPresentation::Active);
        }
        assert_closed_replacement(&mut h);
    }) else {
        return;
    };
    let rows = trail(&rows);
    let (last, rest) = rows.split_last().unwrap();
    assert_eq!(
        rest,
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_retried output=1 opening=1",
            "status=open_sent output=1 opening=2",
        ]
    );
    // The wire or the service may notice the departure first.
    assert!(
        [
            "status=open_dropped output=1 opening=2 cause=disconnected",
            "status=open_dropped output=1 opening=2 cause=failed",
        ]
        .contains(last),
        "{last}"
    );
}

#[test]
fn a_retry_ends_ten_seconds_after_the_key_press() {
    let Some(rows) = records(|| {
        let mut h = picker();
        // Lost inside the first deadline. No replacement collects the request.
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        open(&mut h, key, &mut peer);
        h.catalog.age_open_request(Duration::from_secs(4));
        drop(peer);
        h.service_until_revoked(key);
        turn(&mut h, ComponentPresentation::Active);
        h.catalog.age_open_request(Duration::from_secs(4));
        turn(&mut h, ComponentPresentation::Active);
        assert!(!h.catalog.queue_open(output().id));
        h.catalog.age_open_request(Duration::from_secs(2));
        turn(&mut h, ComponentPresentation::Active);
        assert_closed_replacement(&mut h);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_retried output=1 opening=1",
            "status=open_refused output=1 cause=pending",
            "status=open_expired output=1 opening=0",
        ]
    );
}

#[test]
fn a_picker_lost_after_the_deadline_is_not_retried() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        open(&mut h, key, &mut peer);
        h.catalog.age_open_request(Duration::from_secs(5));
        drop(peer);
        h.service_until_revoked(key);
        assert_closed_replacement(&mut h);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_expired output=1 opening=1",
        ]
    );
}

#[test]
fn a_picker_that_never_appears_is_withdrawn_and_the_next_press_works() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        let first = open(&mut h, key, &mut peer);
        h.catalog.age_open_request(Duration::from_secs(4));
        turn(&mut h, ComponentPresentation::Active);
        assert_eq!(opening(&mut h, key), Some(first));
        assert!(!h.catalog.queue_open(output().id));
        h.catalog.age_open_request(Duration::from_secs(1));
        turn(&mut h, ComponentPresentation::Active);
        assert_eq!(opening(&mut h, key), None);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Connected
        );
        assert!(h.catalog.queue_open(output().id));
        let second = open(&mut h, key, &mut peer);
        let _lease = show(&mut h, key, &mut peer, second);
        turn(&mut h, ComponentPresentation::Active);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_refused output=1 cause=pending",
            "status=open_expired output=1 opening=1",
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=2",
            "status=open_presented output=1 opening=2",
        ]
    );
}

#[test]
fn a_press_after_a_withdrawal_opens_on_the_output_it_names() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let heads = [1, 2].map(|id| HeadlessOutput {
            id: OutputId::from_raw(id),
            ..output()
        });
        h.backend = SessionContentFixture::new(&heads).unwrap();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        let mut visit = |h: &mut Harness| {
            h.owner.retry_at[0] = Some(Instant::now() + Duration::from_secs(60));
            h.owner.retry_at[1] = Some(Instant::now() + Duration::from_secs(60));
            h.service_in(&heads, ComponentPresentation::Active);
            peer.poll_io().unwrap();
            h.owner
                .with_service(key, |_, t| t.native_launcher_state())
                .unwrap()
                .map(|(opening, _)| opening.output.id)
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        for id in [1, 2] {
            assert!(h.catalog.queue_open(OutputId::from_raw(id)));
            while visit(&mut h) != Some(id) {
                assert!(Instant::now() < deadline, "opening not published");
                std::thread::yield_now();
            }
            h.catalog.age_open_request(Duration::from_secs(5));
            assert_eq!(visit(&mut h), None);
        }
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_expired output=1 opening=1",
            "status=open_requested output=2 opening=0",
            "status=open_sent output=2 opening=2",
            "status=open_expired output=2 opening=2",
        ]
    );
}

#[test]
fn a_replacement_picker_may_appear_until_ten_seconds_after_the_press() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        open(&mut h, key, &mut peer);
        h.catalog.age_open_request(Duration::from_secs(4));
        drop(peer);
        h.service_until_revoked(key);
        turn(&mut h, ComponentPresentation::Active);
        // Not yet collected when the time for the first picker is over.
        h.catalog.age_open_request(Duration::from_secs(2));
        turn(&mut h, ComponentPresentation::Active);
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        let second = open(&mut h, key, &mut peer);
        h.catalog.age_open_request(Duration::from_secs(2));
        turn(&mut h, ComponentPresentation::Active);
        assert_eq!(opening(&mut h, key), Some(second));
        h.catalog.age_open_request(Duration::from_secs(2));
        turn(&mut h, ComponentPresentation::Active);
        assert_eq!(opening(&mut h, key), None);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_retried output=1 opening=1",
            "status=open_sent output=1 opening=2",
            "status=open_expired output=1 opening=2",
        ]
    );
}

#[test]
fn a_covered_or_unavailable_screen_ends_the_retry() {
    let Some(rows) = records(|| {
        for presentation in [
            ComponentPresentation::Covered,
            ComponentPresentation::Unavailable,
            ComponentPresentation::Draining,
        ] {
            // Lost first, then covered, and covered first, then lost.
            for covered_first in [false, true] {
                let mut h = picker();
                let (key, mut peer) = wire::connect(&mut h.owner, 1);
                assert!(h.catalog.queue_open(output().id));
                open(&mut h, key, &mut peer);
                if covered_first {
                    turn(&mut h, presentation);
                }
                drop(peer);
                if h.owner.phase(key).unwrap() != ComponentConnectionPhase::Revoked {
                    h.service_until_revoked(key);
                }
                turn(&mut h, ComponentPresentation::Active);
                turn(&mut h, presentation);
                turn(&mut h, ComponentPresentation::Active);
                assert_closed_replacement(&mut h);
            }
        }
    }) else {
        return;
    };
    let rows = trail(&rows);
    let count = |status: &str| rows.iter().filter(|row| row.starts_with(status)).count();
    assert_eq!(count("status=open_sent"), 6, "{rows:?}");
    assert_eq!(count("status=open_dropped"), 6, "{rows:?}");
    assert_eq!(count("status=open_retried"), 3, "{rows:?}");
}

#[test]
fn a_fresh_request_waits_out_a_hotplug_but_not_a_lock() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        for _ in 0..3 {
            turn(&mut h, ComponentPresentation::Draining);
        }
        let id = open(&mut h, key, &mut peer);
        let _lease = show(&mut h, key, &mut peer, id);
        turn(&mut h, ComponentPresentation::Active);

        let mut h = picker();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        turn(&mut h, ComponentPresentation::Covered);
        for _ in 0..8 {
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
            "status=open_sent output=1 opening=1",
            "status=open_presented output=1 opening=1",
            "status=open_requested output=1 opening=0",
            "status=open_dropped output=1 opening=0 cause=unavailable",
        ]
    );
}

#[test]
fn a_picker_seen_only_by_the_display_is_not_opened_twice() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(output().id));
        let id = open(&mut h, key, &mut peer);
        // It reached the screen and died before the next service visit.
        let _lease = show(&mut h, key, &mut peer, id);
        drop(peer);
        h.service_until_revoked(key);
        assert_closed_replacement(&mut h);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=1 opening=0",
            "status=open_sent output=1 opening=1",
            "status=open_presented output=1 opening=1",
        ]
    );
}

#[test]
fn a_request_for_a_missing_output_fails_one_picker_only() {
    let Some(rows) = records(|| {
        let mut h = picker();
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(OutputId::from_raw(9)));
        while h.owner.phase(key).unwrap() == ComponentConnectionPhase::Connected {
            turn(&mut h, ComponentPresentation::Active);
            let _ = peer.poll_io();
        }
        assert_closed_replacement(&mut h);
    }) else {
        return;
    };
    assert_eq!(
        trail(&rows),
        [
            "status=open_requested output=9 opening=0",
            "status=open_dropped output=9 opening=1 cause=failed",
        ]
    );
}
