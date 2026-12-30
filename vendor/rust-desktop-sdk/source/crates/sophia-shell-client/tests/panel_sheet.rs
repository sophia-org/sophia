#![cfg(feature = "experimental-panel-sheet")]
#[allow(dead_code)]
#[path = "support/file_wire_peer.rs"]
mod peer;

use peer::{Peer, Profile, WAIT};
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_shell_client::{ShellClientOptions, ShellConnection};
use sophia_shell_protocol::{ShellContentRecord, shell_files::decode_shell_file_negotiate};
use std::os::{
    fd::{AsFd, AsRawFd},
    unix::net::{UnixListener, UnixStream},
};
use std::time::Instant;

fn options(revision: u16, required_capabilities: u64) -> ShellClientOptions {
    ShellClientOptions {
        minimum_revision: revision,
        maximum_revision: revision,
        required_capabilities,
        handshake_timeout: WAIT,
    }
}

#[test]
fn only_sheet_hello_selects_the_sheet_peer_and_keeps_the_attached_socket() {
    let path = std::env::temp_dir().join(format!("sheet-hello-{}", std::process::id()));
    let sheet = sophia_shell_client::panel_sheet::options(WAIT);
    for (hello, revision, capabilities, limits_published, accepted) in [
        (options(10, 0x8781), 17, 0x0400_0783, true, false),
        (options(16, 0x0200_0781), 17, 0x0400_0783, true, false),
        (options(6, 0x81), 6, 0x0400_0783, true, false),
        (options(16, 0x0200_0781), 16, 0x0600_0783, true, false),
        (sheet, 16, 0x0200_0783, true, false),
        (sheet, 17, 0x0400_0783, false, false),
        (sheet, 17, 0x0400_0783, true, true),
    ] {
        let listener = UnixListener::bind(&path).unwrap();
        let profile = Profile {
            role: "bar",
            revision,
            capabilities,
            limits_published,
        };
        let thread = std::thread::spawn(move || Peer::handshake(listener, profile));
        let stream = UnixStream::connect(&path).unwrap();
        let fd = stream.as_raw_fd();
        let mut pipeline = Pipeline::over(stream, PipelineLimits::default(), WAIT).unwrap();
        let (tag, root) = pipeline.attach(b"supplied", b"bar").unwrap();
        assert!(matches!(
            pipeline.wait(tag, Instant::now() + WAIT).unwrap(),
            Reply::Attach(_)
        ));
        let result = ShellConnection::from_attached(pipeline, root, hello);
        let mut peer = thread.join().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            result.is_ok(),
            accepted,
            "{hello:?} -> {revision} {capabilities}"
        );
        if let Ok(mut connection) = result {
            let sent = decode_shell_file_negotiate(peer.negotiate.as_ref().unwrap()).unwrap();
            assert_eq!(
                (
                    sent.minimum_revision,
                    sent.maximum_revision,
                    sent.required_capabilities
                ),
                (17, 17, 0x0400_0781)
            );
            assert_eq!(connection.welcome(), profile.welcome());
            assert!(matches!(
                connection.take_content().unwrap(),
                Some((_, ShellContentRecord::Limits(_)))
            ));
            connection.set_automatic_event_delivery(false).unwrap();
            let event = peer.published(
                sophia_shell_protocol::shell_files::ShellFileKind::Indicators,
                1,
                5,
            );
            peer.push(event);
            let until = Instant::now() + WAIT;
            while connection.journal_event().is_none() {
                assert!(Instant::now() < until);
                connection.poll_io().unwrap();
                peer.pump();
            }
            assert_eq!(connection.journal_event().unwrap().sequence, 3);
            assert!(!connection.uses_control_ring());
            assert_eq!(connection.as_fd().as_raw_fd(), fd);
        }
    }
}

#[test]
fn caller_driven_startup_accepts_only_exact_sheet_metadata_on_bar() {
    use sophia_shell_client::Connecting;
    let path = std::env::temp_dir().join(format!("sheet-direct-{}", std::process::id()));
    for (role, capabilities, accepted) in [
        ("bar", 0x0400_0783, true),
        ("bar", 0x0600_0783, false),
        ("bar", 0x0410_0783, false),
        ("dock", 0x0400_0783, false),
    ] {
        let listener = UnixListener::bind(&path).unwrap();
        let profile = Profile {
            role,
            revision: 17,
            capabilities,
            limits_published: true,
        };
        let thread = std::thread::spawn(move || Peer::handshake(listener, profile));
        let stream = UnixStream::connect(&path).unwrap();
        let fd = stream.as_raw_fd();
        let mut connecting = Connecting::direct(
            stream,
            PipelineLimits::default(),
            sophia_shell_client::panel_sheet::options(WAIT),
            0,
            2000,
        )
        .unwrap();
        let start = Instant::now();
        while !connecting.ready() {
            assert!(start.elapsed() < WAIT);
            if connecting
                .dispatch(start.elapsed().as_millis() as u64, 4096)
                .is_err()
            {
                break;
            }
            std::thread::yield_now();
        }
        let result = connecting.take_connection();
        drop(connecting);
        let peer = thread.join().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(result.is_some(), accepted);
        if let Some(connection) = result {
            assert_eq!(connection.as_fd().as_raw_fd(), fd);
            assert!(!connection.uses_control_ring());
            assert_eq!(peer.walk_count("control-ring-v1"), 0);
        }
    }
}

#[path = "support/sheet_discovery.rs"]
mod discovery;

#[path = "support/sheet_offers.rs"]
mod offers;
