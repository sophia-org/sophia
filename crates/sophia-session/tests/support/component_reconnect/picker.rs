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
