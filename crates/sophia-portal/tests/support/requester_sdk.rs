//! Independent SDK executable over a privately admitted production export.
use super::*;
use sophia_9p::unix::Server;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
#[path = "mime_offer.rs"]
mod mime;

#[test]
#[ignore = "requires SOPHIA_REQUESTER_SDK_PEER naming an independently built executable"]
fn external_sdk_requester_production_lifecycle() {
    run_cases(false);
}

#[test]
#[ignore = "requires SOPHIA_REQUESTER_SDK_PEER with MIME selection"]
fn external_sdk_requester_selects_second_binary_type() {
    run_cases(true);
}

#[test]
#[ignore = "requires a revision 2 requester peer"]
fn external_sdk_clipboard_v2() {
    let peer = std::path::PathBuf::from(std::env::var_os("SOPHIA_REQUESTER_SDK_PEER").unwrap());
    assert!(peer.is_absolute() && peer.is_file());
    for length in [0, 65_536, 65_537, 1_048_576] {
        run(&peer, "v2-completed", length, Some(mime::BINARY));
    }
    run(&peer, "v2-denied", 1_048_577, Some(mime::BINARY));
    run(&peer, "v2-denied", 65_537, Some("image/jpeg"));
    for mode in [
        "v2-revoked",
        "v2-cancel",
        "v2-cancel-partial",
        "v2-disconnect",
        "v2-lost-outcome",
    ] {
        run(&peer, mode, 65_537, Some(mime::BINARY));
    }
}
fn run_cases(typed: bool) {
    let executable =
        std::path::PathBuf::from(std::env::var_os("SOPHIA_REQUESTER_SDK_PEER").expect("SDK peer"));
    assert!(executable.is_absolute() && executable.is_file());
    if typed {
        run(&executable, "refuse-v2", 0, None);
        run(&executable, "denied", 65537, Some(mime::BINARY));
    }
    for mode in [
        "completed",
        "revoked",
        "denied",
        "cancel",
        "disconnect",
        "lost-outcome",
        "cancel-partial",
    ] {
        for length in [0usize, 65536] {
            if mode == "cancel-partial" && length == 0 {
                continue;
            }
            let selected = typed.then_some(if mode == "denied" {
                "image/jpeg"
            } else {
                mime::BINARY
            });
            run(&executable, mode, length, selected);
        }
    }
}

fn run(executable: &std::path::Path, mode: &str, length: usize, selected: Option<&str>) {
    let argv = mode;
    let v2 = mode.starts_with("v2-");
    let mode = mode.strip_prefix("v2-").unwrap_or(mode);
    let typed = selected.is_some();
    let export = PortalFileExport::new(
        Authority {
            // A v1 requester must keep its own limit even on a capable host.
            streaming: typed.then(PortalExecutionFence::default),
            handler: if typed {
                Box::new(mime::handler())
            } else {
                Box::new(sophia_portal::handlers::ClipboardPayloadHandler)
            },
            revision: 1,
            rights: true,
            // Typed refusals must come from the offer or size check.
            allow: typed || mode != "denied",
            live: true,
            now: 100,
            generation: 9,
        },
        PortalFileLimits::defaults(1),
    )
    .unwrap();
    let mut server = Server::new(export, sophia_9p::Limits::default()).unwrap();
    let (owner, stream) = UnixStream::pair().unwrap();
    let disconnect = owner.try_clone().unwrap();
    let connection = server.adopt(owner).unwrap_or_else(|_| panic!("adopt"));
    let mut admitted = admission(1);
    admitted.connection = connection;
    admitted.custody = PortalRequesterCustody::SessionAuthority {
        registration: std::num::NonZeroU64::new(1).unwrap(),
    };
    server.export_mut().admit(admitted).unwrap();
    // Only this socket is admitted. Stdin is a transport, not a credential.
    let mut child = Command::new(executable)
        .args([argv, &length.to_string()])
        .args(selected)
        .stdin(Stdio::from(OwnedFd::from(stream)))
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut executions = 0;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("SDK peer timed out: {mode}/{length}");
        }
        server.export_mut().expire(Instant::now());
        server.turn(Some(Duration::from_millis(1))).unwrap();
        if let Some(work) = server.export_mut().take_execution() {
            executions += 1;
            assert_eq!(work.payload_limit, if v2 { 1_048_576 } else { 65_536 });
            assert!(matches!(mode, "completed" | "revoked" | "lost-outcome"));
            if typed {
                assert_eq!(work.request.transfer.mime_type.as_deref(), selected);
                assert_eq!(work.offered_types.as_deref().unwrap(), mime::TYPES);
                assert!(work.payload == mime::bytes(length), "binary upload changed");
            } else {
                assert!(work.offered_types.is_none());
                assert_eq!(work.payload, vec![17; length]);
            }
            if mode == "lost-outcome" {
                disconnect.shutdown(std::net::Shutdown::Both).unwrap();
            }
            server
                .export_mut()
                .settle_execution(work.grant.transfer, mode != "revoked")
                .unwrap();
        }
    };
    assert!(status.success(), "SDK peer failed: {mode}/{length}");
    while server.connection_count() != 0 {
        assert!(Instant::now() < deadline, "transport did not retire");
        server.turn(Some(Duration::from_millis(1))).unwrap();
        assert!(
            server.export_mut().take_execution().is_none(),
            "execution appeared after peer exit"
        );
    }
    assert!(server.export_mut().take_execution().is_none());
    assert_eq!(
        executions,
        usize::from(matches!(mode, "completed" | "revoked" | "lost-outcome"))
    );
}
