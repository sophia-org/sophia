use sophia_protocol::*;
use sophia_runtime::*;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn cli_discovers_invokes_and_reports_machine_outcomes() {
    let transport = "9p2000.L";
    let root = std::env::temp_dir().join(format!("sc-cli-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let service = ControlService::bind_files(&root).unwrap();
    let catalog = Arc::new(ControlCatalog {
        generation: 4,
        commands: vec![ControlCommand {
            owner: ControlOwner::Policy,
            name: "-focus next".into(),
        }],
    });
    while !service.publish(catalog.clone(), &[]) {
        std::thread::yield_now();
    }
    let cli = env!("CARGO_BIN_EXE_sophia");
    let api = Command::new(cli)
        .args(["msg", "--socket"])
        .arg(service.socket_path())
        .arg("api")
        .output()
        .unwrap();
    assert!(api.status.success());
    assert_eq!(api.stdout, admin_files::ADMIN_API_V1.as_bytes());
    assert!(service.try_request().is_none());
    let listed = Command::new(cli)
        .args(["msg", "--transport", transport])
        .args(["--json", "--socket"])
        .arg(service.socket_path())
        .arg("commands")
        .output()
        .unwrap();
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    assert!(String::from_utf8_lossy(&listed.stdout).contains("\"catalog_generation\":4"));
    let default = Command::new(cli)
        .args(["msg", "--json", "--socket"])
        .arg(service.socket_path())
        .arg("commands")
        .output()
        .unwrap();
    assert!(
        default.status.success(),
        "{}",
        String::from_utf8_lossy(&default.stderr)
    );
    assert_eq!(default.stdout, listed.stdout);
    for (outcome, exit) in [
        (ControlOutcome::Committed, 0),
        (ControlOutcome::Rejected, 1),
        (ControlOutcome::Indeterminate, 1),
    ] {
        let child = Command::new(cli)
            .args(["msg", "--transport", transport, "--json", "--socket"])
            .arg(service.socket_path())
            .args(["policy", "--", "-focus next"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let ticket = loop {
            if let Some(ticket) = service.try_request() {
                break ticket;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        while !ticket.claim() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        ticket.finish(outcome);
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(exit));
        assert!(
            String::from_utf8_lossy(&output.stdout)
                .contains(&format!("\"outcome\":\"{}\"", outcome.name()))
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("\"request_id\":1"));
    }
    let absent = Command::new(cli)
        .args(["msg", "--transport", transport, "--json", "--socket"])
        .arg(service.socket_path())
        .args(["session", "reload-profile"])
        .output()
        .unwrap();
    assert_eq!(absent.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&absent.stderr).contains("not-invoked"));
    assert!(service.try_request().is_none());
    drop(service);
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn cli_requires_explicit_discovery_and_valid_syntax() {
    for args in [
        vec!["msg", "--json", "commands"],
        vec!["msg", "--json", "--socket", "relative", "commands"],
        vec!["msg", "--json", "policy"],
        vec!["msg", "--json", "--transport", "invalid", "commands"],
        // The retired selector is refused before any connection.
        vec!["msg", "--json", "--transport", "current-ipc", "commands"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_sophia"))
            .args(&args)
            .env_remove(SOPHIA_CONTROL_SOCKET_ENV)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        // Without this, the row would also pass on the missing socket.
        if args.contains(&"current-ipc") {
            assert!(String::from_utf8_lossy(&output.stderr).contains("current-ipc is retired"));
        }
    }
}

#[test]
fn delegated_cli_uses_only_its_connected_stream() {
    use std::process::Stdio;
    let cli = env!("CARGO_BIN_EXE_sophia");
    let id = OperatorIdentity {
        principal: sophia_runtime::OperatorPrincipal::ConfinedAgent(2.try_into().unwrap()),
        generation: 3.try_into().unwrap(),
        profile: OperatorProfile::Isolated,
    };
    let catalog = ControlCatalog {
        generation: 5,
        commands: vec![ControlCommand {
            owner: ControlOwner::Policy,
            name: "focus next".into(),
        }],
    };
    for (args, expected) in [
        (
            vec!["api"],
            "\"api\":\"v1 api admin read=api,info,commands,status write=ctl\"",
        ),
        (vec!["commands"], "focus next"),
        (vec!["policy", "focus next"], "committed"),
    ] {
        let (service, stream) =
            OperatorCommands::issue(id, Instant::now() + Duration::from_secs(5), catalog.clone())
                .unwrap();
        let child = Command::new(cli)
            .args(["operator", "--json"])
            .args(&args)
            .env(SOPHIA_CONTROL_SOCKET_ENV, "/unreachable")
            .stdin(Stdio::from(std::os::fd::OwnedFd::from(stream)))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        if args.len() == 2 {
            let deadline = Instant::now() + Duration::from_secs(3);
            let ticket = loop {
                assert!(Instant::now() < deadline);
                if let Some(ticket) = service.try_request() {
                    break ticket;
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            assert_eq!(ticket.operator(), Some(id));
            while !ticket.claim() {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(ticket.commit_operator(5, || ControlOutcome::Committed));
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8(out.stdout).unwrap().contains(expected));
    }
    for args in [["session", "logout"], ["--socket", "/unused"]] {
        assert!(
            !Command::new(cli)
                .arg("operator")
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
}

#[test]
fn operator_inspection_receives_a_private_snapshot_without_command_access() {
    use sophia_runtime::inspection::*;
    use sophia_session::{operator::*, session_lock::SessionLockState};
    let mut source = InspectionService::private().unwrap();
    source.fence(9, None).unwrap();
    let snapshot = InspectionSnapshot {
        session_generation: 4,
        wm_epoch: 9,
        scene_generation: 6,
        selected_capabilities: 0,
        wire: InspectionWire::CurrentIpc,
        state: InspectionState::Ready,
        outputs: vec![],
        surfaces: vec![],
    };
    source.publisher().publish(snapshot.clone(), None).unwrap();
    let principal = Principal::ConfinedAgent(std::num::NonZeroU64::MIN);
    let commands = ControlCatalog {
        generation: 8,
        commands: Vec::new(),
    };
    let mut seat = OperatorSeat::new(Desktop::Disposable);
    seat.replace_policy(vec![Enrollment {
        principal,
        profile: OperatorProfile::Isolated,
        assistant_consent: AssistantConsent::default(),
        peer: rustix::process::pidfd_open(
            rustix::process::getpid(),
            rustix::process::PidfdFlags::empty(),
        )
        .unwrap(),
        commands: commands.clone(),
        inspection: source.operator_source(),
    }])
    .unwrap();
    let streams = seat
        .connect(
            principal,
            &SessionLockState::new(),
            &commands,
            Duration::from_secs(10),
        )
        .unwrap();
    assert!(streams.commands.is_none());
    let output = Command::new(env!("CARGO_BIN_EXE_sophia"))
        .args(["operator", "inspect", "--json", "snapshot"])
        .env(SOPHIA_WM_INSPECT_SOCKET_ENV, "/unreachable")
        .stdin(std::process::Stdio::from(std::os::fd::OwnedFd::from(
            streams.inspection.unwrap(),
        )))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    assert_eq!(
        decode_inspection_snapshot(&output.stdout).unwrap().snapshot,
        snapshot
    );
}

#[test]
fn cli_session_alone_prints_what_the_profile_says() {
    let root = std::env::temp_dir().join(format!("sc-profile-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let service = ControlService::bind_files(&root).unwrap();
    let text = "left-out Super+k unknown policy action fcous\n";
    let run = |json: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sophia"))
            .arg("msg")
            .args(json)
            .arg("--socket")
            .arg(service.socket_path())
            .arg("session")
            .output()
            .unwrap()
    };
    // An older session has no such file.
    assert_eq!(run(&[]).status.code(), Some(2));
    service.set_profile(text.into());
    let told = run(&[]);
    let error = String::from_utf8_lossy(&told.stderr);
    assert_eq!(told.stdout, text.as_bytes(), "{error}");
    // More than Session ever says.
    let long = text.repeat(600);
    service.set_profile(long.clone());
    assert_eq!(run(&[]).stdout, long.as_bytes());
    service.set_profile(text.into());
    let json = String::from_utf8(run(&["--json"]).stdout).unwrap();
    assert_eq!(
        json,
        format!("{{\"profile\":\"{}\\u000a\"}}\n", text.trim_end())
    );
    assert!(service.try_request().is_none());
    drop(service);
    std::fs::remove_dir(root).unwrap();
}
