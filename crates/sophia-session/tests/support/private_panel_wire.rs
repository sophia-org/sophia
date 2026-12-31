//! Same 9P hello and supplied admission on both connections. The owner alone
//! chooses which connection can negotiate the ordinary lean frame profile.
use super::*;
use sophia_protocol::shell_files::{
    SHELL_FRAME_CAPABILITY, SHELL_FRAME_LEAN_CAPABILITY, SHELL_FRAME_TERMINAL_ONLY_CAPABILITY,
};
use sophia_runtime::{ProtectionBackendKind, ProtectionDomainRole};
use sophia_shell_client::ShellClientOptions;

use crate::{test_image_authority as authority, test_sdk_image as client};

#[test]
fn panel_default_wire_refuses_lean_then_negotiates_it_on_recovery() {
    let root = std::env::temp_dir().join(format!("lean-wire-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut owner = ShellComponentConnections::new().unwrap();
    let bar = owner
        .add(
            "panel",
            ShellComponentRole::Bar,
            &root.join("p"),
            rustix::process::geteuid().as_raw(),
        )
        .unwrap();
    owner.enable_lean_frame_transactions().unwrap();
    let evidence = ProtectionDomainEvidence {
        backend: ProtectionBackendKind::LinuxNamespace,
        supervisor_pid: std::process::id(),
        peer_pid: std::process::id(),
        roles: [ProtectionDomainRole::MetadataShell].into_iter().collect(),
    };
    let wait = Duration::from_secs(5);
    // The five ordinary bar capabilities, owned ring and all lean options.
    let mask = 0x781
        | sophia_shell_client::IMAGE_CAPABILITY_OWNED_RING
        | SHELL_FRAME_CAPABILITY
        | SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
        | SHELL_FRAME_LEAN_CAPABILITY;
    let mut refused = None;
    for trial in [true, false] {
        if trial {
            owner.prepare_panel_listener(bar).unwrap();
        }
        let key = owner.reserve_attempt(bar).unwrap();
        if trial {
            owner.select_trial(key).unwrap();
        } else {
            assert_ne!(Some(key.grant), refused);
        }
        let socket = owner.socket_path(bar).unwrap().to_owned();
        assert!(socket.ends_with(if trial { "t533.9p" } else { "shell.sock" }));
        owner
            .begin_authenticated_negotiation(
                key,
                &evidence,
                wait,
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true,
                },
                Box::new(authority::Factory),
            )
            .unwrap();
        let deadline = Instant::now() + wait;
        let peer = std::thread::spawn(move || {
            client::authenticated_client(
                &socket,
                ShellClientOptions {
                    minimum_revision: 13,
                    maximum_revision: 13,
                    required_capabilities: mask,
                    handshake_timeout: wait,
                },
            )
        });
        let result = loop {
            if let Some((got, result)) = owner.poll_negotiations(65536).into_iter().flatten().next()
            {
                assert_eq!(got, key);
                break result;
            }
            assert!(
                Instant::now() < deadline,
                "lean negotiation stalled, trial={trial}"
            );
            std::thread::yield_now();
        };
        if trial {
            assert_eq!(result, Err(ShellTransportError::UnsupportedRevision));
            assert_eq!(owner.phase(key), Ok(ComponentConnectionPhase::Revoked));
            assert!(peer.join().unwrap().is_err());
            refused = Some(key.grant);
        } else {
            let welcome = result.unwrap();
            assert_eq!(welcome.selected_revision, 13);
            assert_eq!(welcome.capabilities & mask, mask);
            assert_eq!(welcome.capabilities & ((1 << 25) | (1 << 27)), 0);
            while !peer.is_finished() {
                owner
                    .with_connection(key, |transport| transport.poll_io().unwrap())
                    .unwrap();
                assert!(Instant::now() < deadline, "lean peer missed its welcome");
                std::thread::yield_now();
            }
            let peer = peer.join().unwrap().unwrap();
            assert_eq!(peer.welcome(), welcome);
            owner.close(key).unwrap();
        }
    }
    drop(owner);
    std::fs::remove_dir(root).unwrap();
}
