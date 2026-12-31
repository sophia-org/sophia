//! SDK recipient through real launch authentication and the common portal lease.
//! Transfer policy and source bytes are supplied; no application frontend runs.
#![cfg(test)]
use super::*;
use sophia_9p_client::pipeline::{Pipeline, Reply};
use sophia_9p_client::records::Fid;
#[path = "../../../sophia-cli/src/commands/capture.rs"]
mod capture_cli;
#[path = "namespace_capture_fixture.rs"]
pub(super) mod capture_fixture;
#[path = "../../../sophia-portal/tests/support/client_object_fixture.rs"]
mod objects;

struct Bootstrap(PathBuf);
impl Drop for Bootstrap {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn clipboard_reader_binds_the_authenticated_open() {
    run_boundary("clipboard-v2");
    run_boundary("clipboard-expiry");
}

#[test]
fn portal_boundaries_revoke_retained_sdk_reads_without_closing_the_role() {
    for boundary in ["generation", "lock", "replacement"] {
        run_boundary(boundary);
    }
}
#[test]
fn capture_cli_reads_one_image_through_real_namespace_launch_authentication() {
    run_boundary("capture");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_startup_uses_real_namespace_authentication() {
    run_boundary("sdk-startup");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_reads_retained_supplied_frame() {
    run_boundary("sdk-frame");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_mid_read_revocation_hides_partial_image() {
    run_boundary("sdk-frame-revoke");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_requests_capture_then_reads_frame() {
    run_boundary("sdk-request");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_locked_capture_is_refused() {
    run_boundary("sdk-request-refused");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_queued_capture_is_cancelled_by_lock() {
    run_boundary("sdk-request-cancelled");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_active_capture_is_cancelled_by_lock() {
    run_boundary("sdk-request-cancelled-active");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_busy_capture_is_refused() {
    run_boundary("sdk-request-busy");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_stale_capture_serial_is_refused() {
    run_boundary("sdk-request-stale");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_transfer_delivery() {
    run_boundary("sdk-transfer");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER with binary transfer checks"]
fn external_sdk_portal_binary_delivery_and_revocation() {
    run_boundary("sdk-transfer-binary");
    run_boundary("sdk-transfer-binary-revoke");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_transfer_absence() {
    run_boundary("sdk-transfer-absent");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_watch_lock() {
    run_boundary("sdk-watch-lock");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_watch_replacement() {
    run_boundary("sdk-watch-replacement");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_watch_source_generation() {
    run_boundary("sdk-watch-generation");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_watch_absence() {
    run_boundary("sdk-watch-absent");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_watch_local_cancellation() {
    run_boundary("sdk-watch-cancel");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_watch_deadline() {
    run_boundary("sdk-watch-expire");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_session_flush_preserves_transfer() {
    run_boundary("sdk-session-cancel");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_session_old_watch_and_new_transfer() {
    run_boundary("sdk-session-revoke");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independent SDK peer"]
fn external_sdk_portal_session_capture_replaces_watched_frame() {
    run_boundary("sdk-session-capture");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independent SDK peer"]
fn external_sdk_portal_session_frame_survives_watch_cancellation() {
    run_boundary("sdk-session-frame");
}
#[test]
#[ignore = "requires SOPHIA_PORTAL_AUTH_PEER naming an independently built SDK peer"]
fn external_sdk_portal_transfer_revocation_hides_scratch() {
    run_boundary("sdk-transfer-revoke");
}
#[test]
#[ignore = "requires SOPHIA_TEST_CAPTURE_CLI naming the built generic Sophia CLI"]
fn capture_cli_bootstrap_uses_the_attested_launch_channel() {
    run_boundary("capture-bootstrap");
}
#[test]
#[ignore = "requires SOPHIA_TEST_CAPTURE_CLI naming the built generic Sophia CLI"]
fn capture_cli_reads_a_4k_image_within_the_existing_grant_deadline() {
    run_boundary("capture-bootstrap-large");
}
#[test]
#[ignore = "requires a revision 2 authenticated recipient peer"]
fn external_sdk_clipboard_v2() {
    for mode in [
        "sdk-clipboard-v2-absent",
        "sdk-clipboard-v2-65536",
        "sdk-clipboard-v2-65537",
        "sdk-clipboard-v2",
        "sdk-clipboard-v2-revoke",
    ] {
        run_boundary(mode)
    }
}
fn run_boundary(boundary: &str) {
    let sdk_v2 = boundary.starts_with("sdk-clipboard-v2") && !boundary.ends_with("-absent");
    let external = boundary.starts_with("sdk-");
    let sdk_session = boundary.starts_with("sdk-session");
    let sdk_watch = boundary.starts_with("sdk-watch");
    let watch_absent = boundary == "sdk-watch-absent";
    let sdk_transfer = boundary.starts_with("sdk-transfer");
    let transfer_absent = boundary == "sdk-transfer-absent";
    let binary = boundary.starts_with("sdk-transfer-binary");
    let transfer_revoke = sdk_transfer && boundary.ends_with("-revoke");
    let sdk_request = boundary.starts_with("sdk-request");
    let locked_request = boundary == "sdk-request-refused";
    let occupied_request = matches!(boundary, "sdk-request-busy" | "sdk-request-stale");
    let refused_request = locked_request || occupied_request;
    let cancelled_request = boundary.starts_with("sdk-request-cancelled");
    let session_capture = boundary == "sdk-session-capture";
    let sdk_frame = boundary.starts_with("sdk-frame")
        || sdk_request
        || session_capture
        || boundary == "sdk-session-frame";
    let revoke_frame = boundary == "sdk-frame-revoke";
    let is_capture = boundary.starts_with("capture") || sdk_frame;
    let standalone = boundary.starts_with("capture-bootstrap");
    let (width, height) = if boundary.ends_with("-large") {
        (3840, 2160)
    } else if sdk_frame {
        (256, 128)
    } else {
        (2, 2)
    };
    let mut f = Fixture::with_capabilities(
        sophia_protocol::NamespaceProfile::Confined,
        sophia_protocol::NamespaceCapabilities::NONE.with_request(if is_capture {
            sophia_protocol::NamespacePortalCapability::ScreenCapture
        } else {
            sophia_protocol::NamespacePortalCapability::Clipboard
        }),
    );
    std::fs::write(
        f.root.join("recipe"),
        "namespace-recipe 1\nmount portal roles/portal\n",
    )
    .unwrap();
    let streamed = (sdk_v2 || boundary.starts_with("clipboard-")).then(|| {
        Arc::new(
            sophia_portal::recipient_object::PortalObjectRecipient::new(NamespaceId::from_raw(2))
                .with_clipboard_trial(),
        )
    });
    let objects = if binary {
        objects::Fixture::binary()
    } else {
        objects::Fixture::new()
    };
    if sdk_session || (sdk_transfer && !binary && !transfer_absent) || (sdk_watch && !watch_absent)
    {
        objects.transfer(1);
    }
    let capture = is_capture.then(|| capture_fixture::Fixture::new(width, height));
    if sdk_frame && !sdk_request {
        capture.as_ref().unwrap().install_supplied_frame();
    }
    if locked_request {
        capture.as_ref().unwrap().lock_requests();
    }
    if occupied_request {
        capture.as_ref().unwrap().queue_request();
    }
    let executable = if external {
        let path = PathBuf::from(std::env::var_os("SOPHIA_PORTAL_AUTH_PEER").unwrap());
        assert!(path.is_absolute() && path.is_file());
        path
    } else {
        std::env::current_exe().unwrap()
    };
    let bootstrap = Bootstrap(executable.with_file_name(format!(
        "recipe-portal-bootstrap-{}-{boundary}",
        std::process::id()
    )));
    let mut compiler = std::process::Command::new("/usr/bin/cc");
    if external {
        compiler.arg("-DSOPHIA_TEST_EXTERNAL_PEER");
    }
    assert!(compiler.env_clear().env("PATH", "/usr/bin:/bin")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-O2"])
        .arg("-DSOPHIA_TEST_CHILD=\"namespace_launch::tests::portal_dispatch::recipe_portal_child\"")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/lock_rust_bootstrap.c"))
        .arg("-o").arg(&bootstrap.0).status().unwrap().success());
    let reports = f.root.join("reports");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&reports)
        .unwrap();
    let report = reports.join("progress");
    let mut request = f.request();
    request.recipe = LoadedNamespaceRecipe::load(
        &NamespaceRecipeConfig {
            name: "recipient".into(),
            profile: NamespaceRecipeProfile::ConfinedX { group: 7 },
            source: Some("recipe".into()),
            request: vec![if is_capture {
                sophia_config::namespace_policy::RecipePortalCapability::ScreenCapture
            } else {
                sophia_config::namespace_policy::RecipePortalCapability::Clipboard
            }],
            publish: vec![],
            developer_launch: true,
            capture_outputs: vec![],
            services: vec![],
        },
        &f.root,
    )
    .unwrap()
    .into();
    let mut endpoint = request.approved.remove("inspection").unwrap();
    endpoint.service.interface = "portal-client".into();
    let reference = endpoint.service.clone();
    request.approved.insert("portal".into(), endpoint);
    request.launch = ProcessLaunchSpec::new(&bootstrap.0)
        .arg(&executable)
        .arg("unused")
        .arg(&report)
        .env("SOPHIA_TEST_PORTAL_BOUNDARY", boundary)
        .protection_domain(
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])
                .unwrap()
                .path(ProtectionPath::read_only(&executable))
                .unwrap()
                .path(ProtectionPath::read_write(&reports))
                .unwrap(),
        );
    if standalone {
        let cli =
            PathBuf::from(std::env::var_os("SOPHIA_TEST_CAPTURE_CLI").expect("built CLI path"));
        request.launch = ProcessLaunchSpec::new(&cli)
            .arg("capture")
            .arg("7")
            .arg("--output")
            .arg(report.with_extension("pam"))
            .protection_domain(
                ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])
                    .unwrap()
                    .path(ProtectionPath::read_write(&reports))
                    .unwrap(),
            );
    }
    let mut pending = f
        .service
        .start(
            request,
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut running = loop {
        assert!(Instant::now() < deadline, "portal child startup deadline");
        f.auth.tick();
        if let Some(client) = pending
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            break client;
        }
    };
    let foreign = Arc::new(sophia_portal::recipient_object::PortalObjectRecipient::new(
        NamespaceId::from_raw(99),
    ));
    assert!(
        running
            .serve_portal(&reference, foreign, f.wake.notifier())
            .is_err()
    );
    running
        .serve_portal(
            &reference,
            capture.as_ref().map_or_else(
                || streamed.clone().unwrap_or_else(|| objects.objects.clone()),
                |capture| capture.objects.clone(),
            ),
            f.wake.notifier(),
        )
        .unwrap();
    if boundary == "sdk-clipboard-v2-absent" {
        while std::fs::read_to_string(&report).ok().as_deref() != Some("absent\n") {
            assert!(Instant::now() < deadline, "missing v1 refusal");
            f.auth.tick();
        }
    } else if external && !sdk_v2 {
        let mut cancelled = false;
        while std::fs::read_to_string(&report).ok().as_deref()
            != Some(if sdk_session {
                "session-ready\n"
            } else if sdk_watch {
                if watch_absent {
                    "watch-done\n"
                } else {
                    "watch-ready\n"
                }
            } else if transfer_revoke {
                "transfer-partial\n"
            } else if sdk_transfer {
                "transfer-done\n"
            } else if refused_request {
                "request-refused\n"
            } else if cancelled_request {
                "request-cancelled\n"
            } else if revoke_frame {
                "partial\n"
            } else if sdk_frame {
                "frame\n"
            } else {
                "started\n"
            })
        {
            assert!(
                Instant::now() < deadline,
                "external portal startup deadline"
            );
            f.auth.tick();
            if cancelled_request && !cancelled {
                cancelled = capture
                    .as_ref()
                    .unwrap()
                    .cancel_request(boundary.ends_with("-active"));
            } else if sdk_request && !cancelled_request && !refused_request {
                capture.as_ref().unwrap().service();
            }
        }
        assert!(!cancelled_request || cancelled);
        if sdk_session {
            if boundary == "sdk-session-revoke" {
                objects.transfer(2);
            }
            std::fs::write(&report, b"continue\n").unwrap();
            while std::fs::read_to_string(&report).ok().as_deref() != Some("session-done\n") {
                assert!(Instant::now() < deadline, "shared session deadline");
                f.auth.tick();
                if session_capture {
                    capture.as_ref().unwrap().service();
                }
            }
        }
        if sdk_watch && !watch_absent {
            assert!(objects.objects.current().is_ok());
            match boundary {
                "sdk-watch-lock" => {
                    objects.fence.block();
                    objects.fence.unblock();
                }
                "sdk-watch-replacement" => objects.transfer(2),
                "sdk-watch-generation" => objects.source.0.store(10, Ordering::Release),
                "sdk-watch-cancel" | "sdk-watch-expire" => (),
                _ => unreachable!(),
            }
            std::fs::write(&report, b"continue\n").unwrap();
            while std::fs::read_to_string(&report).ok().as_deref() != Some("watch-done\n") {
                assert!(Instant::now() < deadline, "watch completion deadline");
                f.auth.tick();
            }
        }
        if transfer_revoke {
            objects.fence.block();
            objects.fence.unblock();
            std::fs::write(&report, b"continue\n").unwrap();
            while std::fs::read_to_string(&report).ok().as_deref() != Some("transfer-done\n") {
                assert!(Instant::now() < deadline, "transfer revocation deadline");
                f.auth.tick();
            }
        }
        if revoke_frame {
            capture.as_ref().unwrap().revoke_supplied_frame();
            std::fs::write(&report, b"continue\n").unwrap();
            while std::fs::read_to_string(&report).ok().as_deref() != Some("revoked\n") {
                assert!(Instant::now() < deadline, "frame revocation deadline");
                f.auth.tick();
            }
        }
    } else if let Some(streamed) = streamed {
        use sophia_portal::coordinator::PortalTransferCoordinator;
        use sophia_protocol::{
            PortalDecision, PortalTransfer, PortalTransferId, PortalTransferKind,
            portal_files::PortalFileLimits,
        };
        while std::fs::read_to_string(&report).ok().as_deref() != Some("reader\n") {
            assert!(Instant::now() < deadline, "reader did not open");
            f.auth.tick();
        }
        let reader = streamed.clipboard_reader().expect("profile open");
        let coordinator = PortalTransferCoordinator::start(
            Arc::new(objects::Policy),
            objects.source.clone(),
            reader.clone(),
            Arc::new(objects::mime::handler()),
            objects.fence.clone(),
            PortalFileLimits::defaults(1),
        )
        .unwrap();
        assert_eq!(
            coordinator
                .enqueue(PortalTransfer {
                    transfer: PortalTransferId::from_raw(1),
                    source_namespace: NamespaceId::from_raw(1),
                    target_namespace: NamespaceId::from_raw(2),
                    kind: PortalTransferKind::Clipboard,
                    mime_type: Some(objects::mime::BINARY.into()),
                    byte_size: match boundary {
                        "sdk-clipboard-v2-65536" => 65_536,
                        "sdk-clipboard-v2-65537" => 65_537,
                        _ => 1_048_576,
                    },
                    decision: PortalDecision::Pending,
                    generation: 9,
                })
                .recv_timeout(Duration::from_secs(3))
                .unwrap(),
            Ok(())
        );
        assert!(streamed.current().is_ok());
        if boundary == "clipboard-expiry" {
            // The child holds the open profile without reading or clunking.
            while streamed.current() != Err(sophia_9p::Errno::ENOENT) {
                assert!(
                    Instant::now() < deadline,
                    "idle reader retained the expired object"
                );
                f.auth.tick();
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(reader.live());
            std::fs::write(&report, b"expired\n").unwrap();
        } else {
            std::fs::write(&report, b"installed\n").unwrap();
        }
        let finished = if boundary == "sdk-clipboard-v2-revoke" {
            while std::fs::read_to_string(&report).ok().as_deref() != Some("partial\n") {
                assert!(Instant::now() < deadline, "no partial range");
                f.auth.tick();
            }
            assert!(streamed.current().is_ok());
            objects.fence.block();
            objects.fence.unblock();
            std::fs::write(&report, b"continue\n").unwrap();
            "revoked\n"
        } else if sdk_v2 {
            "received\n"
        } else {
            "clunked\n"
        };
        while std::fs::read_to_string(&report).ok().as_deref() != Some(finished) || reader.live() {
            assert!(Instant::now() < deadline, "recipient never finished");
            f.auth.tick();
        }
        assert!(!reader.live());
        assert!(streamed.clipboard_reader().is_none());
    } else if let Some(capture) = capture {
        while if standalone {
            !report.with_extension("pam").exists()
        } else {
            std::fs::read_to_string(&report).ok().as_deref() != Some("captured\n")
        } {
            assert!(Instant::now() < deadline, "capture CLI deadline");
            f.auth.tick();
            capture.service();
        }
    } else {
        for phase in ["ready\n", "waiting\n", "revoked\n"] {
            while std::fs::read_to_string(&report).ok().as_deref() != Some(phase) {
                assert!(Instant::now() < deadline, "portal SDK phase {phase}");
                f.auth.tick();
            }
            if phase == "ready\n" {
                objects.transfer(1);
            }
            if phase == "waiting\n" {
                assert!(
                    objects.objects.current().is_ok(),
                    "grant is live before source change"
                );
                match boundary {
                    "generation" => objects.source.0.store(10, Ordering::Release),
                    "lock" => {
                        objects.fence.block();
                        objects.fence.unblock();
                    }
                    "replacement" => objects.transfer(2),
                    _ => unreachable!(),
                }
            }
        }
    }
    loop {
        assert!(Instant::now() < deadline, "portal child exit deadline");
        f.auth.tick();
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(status.success());
            break;
        }
    }
    if is_capture && !external {
        let bytes = std::fs::read(report.with_extension("pam")).unwrap();
        assert_eq!(
            bytes,
            [
                format!("P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").as_bytes(),
                &vec![17; width as usize * height as usize * 4]
            ]
            .concat()
        );
    }
    drop(running);
    f.reclaimed();
}
fn reply(pipe: &mut Pipeline, tag: sophia_9p_client::records::Tag) -> Reply {
    pipe.wait(tag, Instant::now() + Duration::from_secs(3))
        .unwrap()
}
fn open(pipe: &mut Pipeline, root: Fid, name: &[u8]) -> Fid {
    let (tag, fid) = pipe.walk(root, &[name]).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Walk(qids) if qids.len() == 1));
    let tag = pipe.lopen(fid, 0).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Lopen { .. }));
    fid
}
#[test]
#[ignore = "parent launches the SDK child through the namespace scheduler"]
fn recipe_portal_child() {
    let report = std::env::var_os("SOPHIA_TEST_LOCK_REPORT").unwrap();
    if std::env::var("SOPHIA_TEST_PORTAL_BOUNDARY").unwrap() == "capture" {
        let path = PathBuf::from(&report).with_extension("pam");
        capture_cli::run(&[
            "--relay-stdin".into(),
            "7".into(),
            "--output".into(),
            path.to_string_lossy().into_owned(),
        ])
        .unwrap();
        std::fs::write(report, "captured\n").unwrap();
        return;
    }
    let directory = std::env::var_os(NAMESPACE_DIRECTORY_ENV).unwrap();
    let stdin = std::io::stdin();
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC).unwrap();
    let relay =
        std::os::unix::net::UnixStream::from(rustix::io::fcntl_dupfd_cloexec(&stdin, 3).unwrap());
    let names = sophia_namespace_client::Namespace::open(std::path::Path::new(&directory)).unwrap();
    let mut client = sophia_launch_client::Client::over(
        names.connect("roles/portal").unwrap(),
        relay,
        NAMESPACE_CLIENT_UNAME,
        b"portal-client",
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client.ready() {
        assert!(Instant::now() < deadline);
        client.poll().unwrap();
        client.wait_for_io(Duration::from_millis(20)).unwrap();
    }
    let mut admitted = client.into_authenticated().unwrap();
    let pipe = &mut admitted.role;
    let api = open(pipe, admitted.root, b"api");
    let tag = pipe.read(api, 0, 4096).unwrap();
    assert!(
        matches!(reply(pipe, tag), Reply::Read(bytes) if std::str::from_utf8(&bytes).unwrap().contains("request=unavailable"))
    );
    let (tag, _) = pipe.walk(admitted.root, &[b"upload"]).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Error(errno) if errno.0 == 2));
    let boundary = std::env::var("SOPHIA_TEST_PORTAL_BOUNDARY").unwrap();
    if boundary.starts_with("clipboard-") {
        let profile = open(pipe, admitted.root, b"clipboard-v2");
        let tag = pipe.read(profile, 0, 128).unwrap();
        assert!(
            matches!(reply(pipe, tag), Reply::Read(bytes) if bytes == b"clipboard-v2 max=1048576 range=16384 outstanding=1\n")
        );
        std::fs::write(&report, b"reader\n").unwrap();
        let expiry = boundary == "clipboard-expiry";
        let answer = if expiry { "expired\n" } else { "installed\n" };
        while std::fs::read_to_string(&report).ok().as_deref() != Some(answer) {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        let (tag, _) = pipe.walk(admitted.root, &[b"transfer"]).unwrap();
        assert!(matches!(reply(pipe, tag), Reply::Error(errno) if errno.0 == 2));
        if expiry {
            let (tag, _) = pipe.walk(admitted.root, &[b"transfer-v2"]).unwrap();
            assert!(matches!(reply(pipe, tag), Reply::Error(errno) if errno.0 == 2));
            let tag = pipe.clunk(profile).unwrap();
            assert!(matches!(reply(pipe, tag), Reply::Clunk));
            std::fs::write(&report, b"clunked\n").unwrap();
            return;
        }
        let fid = open(pipe, admitted.root, b"transfer-v2");
        let mut received = Vec::new();
        while received.len() < 1_048_576 {
            let tag = pipe.read(fid, received.len() as u64, 16_384).unwrap();
            let Reply::Read(bytes) = reply(pipe, tag) else {
                panic!("missing payload range")
            };
            assert!(!bytes.is_empty() && bytes.len() <= 16_384);
            received.extend(bytes);
        }
        assert!(received == objects::mime::bytes(1_048_576));
        let tag = pipe.clunk(profile).unwrap();
        assert!(matches!(reply(pipe, tag), Reply::Clunk));
        let tag = pipe.read(fid, 0, 1).unwrap();
        assert!(matches!(reply(pipe, tag), Reply::Error(errno) if errno.0 == 116));
        std::fs::write(&report, b"clunked\n").unwrap();
        return;
    }
    std::fs::write(&report, "ready\n").unwrap();
    let transfer = loop {
        assert!(Instant::now() < deadline);
        let (tag, fid) = pipe.walk(admitted.root, &[b"transfer"]).unwrap();
        match reply(pipe, tag) {
            Reply::Walk(qids) if qids.len() == 1 => break fid,
            Reply::Error(errno) if errno.0 == 2 => std::thread::sleep(Duration::from_millis(10)),
            other => panic!("transfer publication: {other:?}"),
        }
    };
    let tag = pipe.lopen(transfer, 0).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Lopen { .. }));
    let tag = pipe.read(transfer, 0, 4096).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Read(bytes) if bytes == b"granted"));
    let watch = open(pipe, admitted.root, b"watch");
    let pending = pipe.read(watch, 0, 1).unwrap();
    pipe.poll().unwrap();
    std::fs::write(&report, "waiting\n").unwrap();
    assert!(
        matches!(pipe.wait(pending, Instant::now() + Duration::from_secs(1)), Ok(Reply::Error(errno)) if errno.0 == 116),
        "transfer retirement must wake the retained watch with ESTALE"
    );
    let tag = pipe.read(transfer, 0, 4096).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Error(errno) if errno.0 == 116));
    let status = open(pipe, admitted.root, b"status");
    let tag = pipe.read(status, 0, 4096).unwrap();
    assert!(
        matches!(reply(pipe, tag), Reply::Read(_)),
        "object revocation must preserve the authenticated role"
    );
    if std::env::var("SOPHIA_TEST_PORTAL_BOUNDARY").unwrap() == "replacement" {
        let fresh = open(pipe, admitted.root, b"transfer");
        let tag = pipe.read(fresh, 0, 4096).unwrap();
        assert!(
            matches!(reply(pipe, tag), Reply::Read(bytes) if bytes == b"granted"),
            "fresh fid reaches the replacement while the retained fid remains stale"
        );
    }
    std::fs::write(report, "revoked\n").unwrap();
}
