#![cfg(test)]
//! Real protected role socket with a supplied afid verdict.
use super::*;
use crate::live_session::tests::shell_file_peer as raw;
use sophia_protocol::{ShellV1ClientHello, shell_files::*};
use sophia_runtime::{ProtectionBackendKind, ProtectionDomainRole};
use std::time::Instant;

const WAIT: Duration = Duration::from_secs(5);
const GRANTED: ShellContentAdmissionPolicy = ShellContentAdmissionPolicy::Granted {
    discrete_input: true,
};

fn evidence() -> ProtectionDomainEvidence {
    ProtectionDomainEvidence {
        backend: ProtectionBackendKind::LinuxNamespace,
        supervisor_pid: std::process::id(),
        peer_pid: std::process::id(),
        roles: [ProtectionDomainRole::MetadataShell].into_iter().collect(),
    }
}

fn fixture(name: &str, run: impl FnOnce(&mut ShellComponentConnections, usize)) {
    let root = std::env::temp_dir().join(format!("sheet78-{name}-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut owner = ShellComponentConnections::new().unwrap();
    let uid = rustix::process::geteuid().as_raw();
    let bar = owner
        .add("panel", ShellComponentRole::Bar, &root.join("p"), uid)
        .unwrap();
    #[cfg(feature = "experimental-native-frame-transaction")]
    owner.enable_lean_frame_transactions().unwrap();
    run(&mut owner, bar);
    drop(owner);
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn selection_requires_prepared_bar_and_exact_reservation() {
    fixture("selection", |o, b| {
        let d = o
            .add(
                "dock",
                ShellComponentRole::Dock,
                &o.socket_path(b)
                    .unwrap()
                    .parent()
                    .unwrap()
                    .with_file_name("d"),
                rustix::process::geteuid().as_raw(),
            )
            .unwrap();
        assert!(o.prepare_sheet_listener(d).is_err());
        o.prepare_sheet_listener(b).unwrap();
        o.cancel_sheet_listener(b);
        assert!(o.socket_path(b).unwrap().ends_with("shell.sock"));
        let old = o.reserve_attempt(b).unwrap();
        assert!(o.select_sheet(old).is_err());
        o.close(old).unwrap();
        o.prepare_sheet_listener(b).unwrap();
        let k = o.reserve_attempt(b).unwrap();
        assert!(o.select_sheet(old).is_err());
        assert!(!o.sheet_selected(k));
        o.select_sheet(k).unwrap();
        assert!(o.sheet_selected(k));
        assert!(!o.sheet_selected(old));
        assert!(o.connected_sheet(k).is_err());
        assert!(o.select_sheet(k).is_err());
        #[cfg(feature = "experimental-panel-transfer")]
        assert!(o.select_trial(k).is_err());
        assert!(o.begin_negotiation(k, &evidence(), WAIT, GRANTED).is_err());
        assert_eq!(o.phase(k), Ok(ComponentConnectionPhase::Revoked));
        assert!(!o.sheet_selected(k));
        assert!(o.socket_path(b).unwrap().ends_with("shell.sock"));
    });
}

fn negotiate(
    o: &mut ShellComponentConnections,
    k: ComponentConnectionKey,
    revision: u16,
) -> Result<ShellV1ServerWelcome, ShellTransportError> {
    let path = o.socket_path(k.slot).unwrap().to_owned();
    o.begin_authenticated_negotiation(
        k,
        &evidence(),
        WAIT,
        GRANTED,
        Box::new(crate::test_image_authority::Factory),
    )
    .unwrap();
    let peer = std::thread::spawn(move || {
        let mut p = raw::Peer::connect(&path);
        assert_eq!(p.rpc(100, b"\0\0\x01\0\x08\x009P2000.L").unwrap().0, 101);
        let auth = b"\x09\0\0\0\x05\0shell\x03\0bar\xff\xff\xff\xff";
        assert_eq!(p.rpc(102, auth).unwrap().0, 103);
        assert_eq!(
            p.rpc(104, &[1u32.to_le_bytes().as_slice(), auth].concat())
                .unwrap()
                .0,
            105
        );
        p.clunk(9);
        p.open(3, b"submit", 1);
        p.open(5, b"transaction", 2);
        let hello = ShellV1ClientHello {
            minimum_revision: revision,
            maximum_revision: revision,
            required_capabilities: 0x781
                | match revision {
                    17 => 1 << 26,
                    16 => 1 << 25,
                    13 => {
                        sophia_shell_client::IMAGE_CAPABILITY_OWNED_RING
                            | SHELL_FRAME_CAPABILITY
                            | SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
                            | SHELL_FRAME_LEAN_CAPABILITY
                    }
                    _ => unreachable!(),
                },
        };
        let connection_epoch = k.grant.connection_epoch;
        let record = encode_shell_file_negotiate(
            ShellFileHeader {
                kind: ShellFileKind::Negotiate,
                connection_epoch,
                submission_id: 1,
                sequence: 0,
            },
            hello,
        )
        .unwrap();
        assert_eq!(p.write(5, &record).0, 119);
        let submit = encode_shell_file_submit(ShellFileSubmit {
            connection_epoch,
            submission_id: 1,
            candidate_bytes: record.len() as u32,
        })
        .unwrap();
        p.write_unanswered(3, &submit);
        p
    });
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some((got, result)) = o.poll_negotiations(65536).into_iter().flatten().next() {
            assert_eq!(got, k);
            peer.join().unwrap();
            return result;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
}

fn selected(o: &mut ShellComponentConnections, b: usize) -> ComponentConnectionKey {
    o.prepare_sheet_listener(b).unwrap();
    let k = o.reserve_attempt(b).unwrap();
    o.select_sheet(k).unwrap();
    assert!(o.socket_path(b).unwrap().ends_with("t533.9p"));
    k
}

#[test]
fn sheet_arms_before_connected_and_retires_to_ordinary_bar() {
    fixture("success", |o, b| {
        let k = selected(o, b);
        let sibling = o.socket_path(b).unwrap().with_file_name("t533.sheet");
        assert!(o.connected_sheet(k).is_err());
        let welcome = negotiate(o, k, 17).unwrap();
        assert!(o.connected_sheet(k).unwrap());
        assert_eq!(
            (welcome.selected_revision, welcome.capabilities),
            (17, 0x04000783)
        );
        assert!(sibling.exists());
        assert!(o.connections[b].images.is_none());
        assert_eq!(o.epochs.allocations(k.grant).unwrap().facts_generation(), 0);
        o.close(k).unwrap();
        assert!(!sibling.exists());
        assert!(o.connected_sheet(k).is_err());
        assert!(o.socket_path(b).unwrap().ends_with("shell.sock"));
        #[cfg(feature = "experimental-native-frame-transaction")]
        {
            let next = o.reserve_attempt(b).unwrap();
            assert_ne!(k, next);
            assert_eq!(negotiate(o, next, 13).unwrap().selected_revision, 13);
            assert!(!o.connected_sheet(next).unwrap());
            assert!(o.connected_sheet(k).is_err());
            o.close(next).unwrap();
        }
    });
}

#[test]
fn sheet_refuses_lean_and_byte_hellos() {
    fixture("refusal", |o, b| {
        for revision in [13, 16] {
            let k = selected(o, b);
            assert_eq!(
                negotiate(o, k, revision),
                Err(ShellTransportError::UnsupportedRevision)
            );
            assert_eq!(o.phase(k), Ok(ComponentConnectionPhase::Revoked));
            assert!(o.socket_path(b).unwrap().ends_with("shell.sock"));
        }
    });
}

#[test]
fn sibling_bind_failure_revokes_the_whole_connection() {
    fixture("collision", |o, b| {
        let k = selected(o, b);
        let sibling = o.socket_path(b).unwrap().with_file_name("t533.sheet");
        std::fs::write(&sibling, b"occupied").unwrap();
        assert!(matches!(
            negotiate(o, k, 17),
            Err(ShellTransportError::Io(_))
        ));
        assert_eq!(o.phase(k), Ok(ComponentConnectionPhase::Revoked));
        assert!(o.socket_path(b).unwrap().ends_with("shell.sock"));
        std::fs::remove_file(sibling).unwrap();
    });
}

#[test]
fn unselected_or_missing_input_grant_never_opens_sheet() {
    fixture("policy", |o, b| {
        for select in [false, true] {
            o.prepare_sheet_listener(b).unwrap();
            let k = o.reserve_attempt(b).unwrap();
            if select {
                o.select_sheet(k).unwrap();
            }
            let policy = ShellContentAdmissionPolicy::Granted {
                discrete_input: !select,
            };
            assert!(
                o.begin_authenticated_negotiation(
                    k,
                    &evidence(),
                    WAIT,
                    policy,
                    Box::new(crate::test_image_authority::Factory)
                )
                .is_err()
            );
            assert_eq!(o.phase(k), Ok(ComponentConnectionPhase::Revoked));
            assert!(o.socket_path(b).unwrap().ends_with("shell.sock"));
            assert!(o.connections[b].images.is_none());
        }
    });
}

impl ShellComponentConnections {
    pub(crate) fn hold_sheet_predecessor_source(
        &mut self,
        key: ComponentConnectionKey,
    ) -> sophia_runtime::OwnedRingSourceReservation {
        let geometry = sophia_runtime::OwnedRingGeometry::new(3, 4 * 1024 * 1024).unwrap();
        self.epochs
            .reserve_owned_ring_source(key.grant, geometry)
            .unwrap()
    }
}
