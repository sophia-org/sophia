//! Supplied admission over a real SDK pipeline, not a Factotum verdict.
#[allow(dead_code)]
#[path = "support/file_wire_peer.rs"]
mod file_wire_peer;

use file_wire_peer::{EPOCH, Peer, Profile, WAIT};
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_shell_client::{ShellClientOptions, ShellConnection};
use std::{os::unix::net::UnixListener, time::Instant};

#[test]
fn shell_profiles_continue_on_the_exact_attached_pipeline() {
    for (role, revision, capabilities) in [
        ("bar", 6, 0x83),
        ("launcher", 7, 0x9a0),
        ("dock", 8, 0x11a2),
        ("edge", 10, 0x8182),
        ("descriptor", 8, 3),
    ] {
        let path =
            std::env::temp_dir().join(format!("shell-attached-{role}-{}", std::process::id()));
        let listener = UnixListener::bind(&path).unwrap();
        let profile = Profile {
            role,
            revision,
            capabilities,
            limits_published: role != "descriptor",
        };
        let peer = std::thread::spawn(move || Peer::handshake(listener, profile));
        let mut pipeline = Pipeline::connect(&path, PipelineLimits::default(), WAIT).unwrap();
        let (tag, root) = pipeline.attach(b"supplied", role.as_bytes()).unwrap();
        assert!(matches!(
            pipeline.wait(tag, Instant::now() + WAIT).unwrap(),
            Reply::Attach(_)
        ));
        let connection = ShellConnection::from_attached(
            pipeline,
            root,
            ShellClientOptions {
                minimum_revision: revision,
                maximum_revision: revision,
                required_capabilities: capabilities,
                handshake_timeout: WAIT,
            },
        )
        .unwrap();
        let peer = peer.join().unwrap();
        assert_eq!(
            peer.attaches, 1,
            "shell handoff preserves the existing attach"
        );
        assert_eq!(connection.connection_epoch(), EPOCH);
        assert_eq!(connection.welcome().selected_revision, revision);
        assert_eq!(
            peer.acks.iter().map(|ack| ack.sequence).collect::<Vec<_>>(),
            [1, 2]
        );
        std::fs::remove_file(path).unwrap();
    }
}

/// Only the explicit experimental feature may offer the bar-only pull profile.
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "panel-pull",
    not(feature = "experimental-panel-pull")
))]
#[test]
fn the_default_build_refuses_the_bar_only_pull_profile() {
    let path = std::env::temp_dir().join(format!("shell-bar-only-{}", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let profile = Profile {
        role: "bar",
        revision: 19,
        capabilities: 0x1004_0783,
        limits_published: true,
    };
    let peer = std::thread::spawn(move || Peer::handshake(listener, profile));
    let mut pipeline = Pipeline::connect(&path, PipelineLimits::default(), WAIT).unwrap();
    let (tag, root) = pipeline.attach(b"supplied", b"bar").unwrap();
    pipeline.wait(tag, Instant::now() + WAIT).unwrap();
    let mut options = ShellClientOptions::panel_pull(WAIT);
    options.required_capabilities = 0x1004_0781;
    assert!(matches!(
        ShellConnection::from_attached(pipeline, root, options),
        Err(sophia_shell_client::ShellClientError::MissingCapability)
    ));
    let peer = peer.join().unwrap();
    assert_eq!(peer.attaches, 1);
    assert!(peer.transactions.is_empty(), "nothing was offered");
    std::fs::remove_file(path).unwrap();
}
