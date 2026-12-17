//! Raw file records for Session services not exposed by the Rust SDK facade.
//! The 9P peer shares no runtime transport implementation with the server.
use super::component_files::{Harness, evidence};
use sophia_protocol::shell_files::*;
use sophia_protocol::*;
use sophia_runtime::{ShellContentAdmissionPolicy, ShellTransportConnection};
use sophia_session::shell_component_connections::ComponentConnectionKey;
use std::time::{Duration, Instant};

pub use super::shell_file_peer::Peer;

pub fn header(key: ComponentConnectionKey, kind: ShellFileKind, id: u64) -> ShellFileHeader {
    ShellFileHeader {
        kind,
        connection_epoch: key.grant.connection_epoch,
        submission_id: id,
        sequence: 0,
    }
}

pub fn connect(h: &mut Harness, key: ComponentConnectionKey, native: bool) -> Peer {
    h.owner
        .begin_negotiation(
            key,
            &evidence(),
            Duration::from_secs(2),
            ShellContentAdmissionPolicy::Granted {
                discrete_input: native,
            },
        )
        .unwrap();
    let socket = h.owner.socket_path(key.slot).unwrap().to_owned();
    let peer = std::thread::spawn(move || {
        let mut peer = Peer::connect(&socket);
        peer.setup();
        let hello = if native {
            ShellV1ClientHello {
                minimum_revision: 7,
                maximum_revision: 7,
                required_capabilities: SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG
                    | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                    | SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
                    | SOPHIA_SHELL_CAPABILITY_NATIVE_LAUNCHER,
            }
        } else {
            ShellV1ClientHello {
                minimum_revision: 5,
                maximum_revision: 6,
                required_capabilities: SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER
                    | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                    | SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS
                    | SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION,
            }
        };
        peer.submit_acknowledged(
            &encode_shell_file_negotiate(header(key, ShellFileKind::Negotiate, 1), hello).unwrap(),
            1,
        );
        let event = peer.next_event();
        let negotiated = decode_shell_file_negotiated(&event).unwrap();
        assert_eq!(negotiated.welcome.selected_revision, hello.maximum_revision);
        assert_eq!(
            negotiated.welcome.capabilities & hello.required_capabilities,
            hello.required_capabilities
        );
        if native {
            assert_eq!(negotiated.welcome.capabilities, hello.required_capabilities);
        }
        peer.ack(&event);
        peer.open(6, b"limits", 0);
        let limits = decode_shell_file_limits(&peer.read(6, 0)).unwrap();
        (peer, negotiated.welcome, limits)
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let welcome = loop {
        if let Some((received, result)) = h
            .owner
            .poll_negotiations(65536)
            .into_iter()
            .flatten()
            .next()
        {
            assert_eq!(received, key);
            break result.unwrap();
        }
        assert!(Instant::now() < deadline, "negotiation hung");
        std::thread::yield_now();
    };
    while !peer.is_finished() {
        h.owner
            .with_connection(key, |t| t.poll_io().unwrap())
            .unwrap();
        assert!(Instant::now() < deadline, "Limits fetch hung");
        std::thread::yield_now();
    }
    let (peer, received, limits) = peer.join().unwrap();
    assert_eq!(received, welcome);
    assert_eq!(welcome.connection_epoch, key.grant.connection_epoch);
    assert_eq!(limits.grant, key.grant);
    h.owner
        .with_connection(key, |t| assert_eq!(t.content_limits(), Some(&limits)))
        .unwrap();
    peer
}

pub fn drive<R: Send>(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut Peer,
    operation: impl FnOnce(&mut Peer) -> R + Send,
    mut service: impl FnMut(&mut ShellTransportConnection<'_>),
) -> R {
    std::thread::scope(|scope| {
        let operation = scope.spawn(move || operation(peer));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !operation.is_finished() {
            h.owner
                .with_connection(key, |t| {
                    service(t);
                    t.poll_io().unwrap();
                })
                .unwrap();
            assert!(Instant::now() < deadline, "file operation hung");
            std::thread::yield_now();
        }
        operation.join().unwrap()
    })
}

#[test]
fn a_neighbor_or_retired_launcher_cannot_ack_the_current_opening() {
    let mut h = Harness::new();
    let bar = h.owner.reserve_attempt(0).unwrap();
    let _bar_peer = connect(&mut h, bar, false);
    let mut previous = None;
    for _ in 0..2 {
        let key = h.owner.reserve_attempt(1).unwrap();
        let mut launcher = connect(&mut h, key, true);
        let opening = NativeLauncherOpening {
            grant: key.grant,
            opening: 1,
            output: ContentOutputId {
                id: 1,
                generation: 1,
            },
            catalog_generation: 1,
            state_revision: 1,
        };
        h.owner
            .with_connection(key, |t| {
                t.publish_native_launcher_opening(TransactionId::from_raw(1), opening)
                    .unwrap();
            })
            .unwrap();
        previous = Some(drive(
            &mut h,
            key,
            &mut launcher,
            |peer| {
                let offset = peer.event_offset();
                let event = peer.next_event();
                let header = decode_shell_file_record_at_revision(&event, ShellFileClass::Event, 7)
                    .unwrap()
                    .header;
                assert_eq!(header.kind, ShellFileKind::NativeOpening);
                let ack = ShellFileAck {
                    connection_epoch: key.grant.connection_epoch,
                    sequence: header.sequence,
                };
                let neighbor = ShellFileAck {
                    connection_epoch: bar.grant.connection_epoch,
                    ..ack
                };
                for foreign in [Some(neighbor), previous].into_iter().flatten() {
                    assert_eq!(foreign.sequence, ack.sequence);
                    assert_eq!(
                        peer.write(4, &encode_shell_file_ack(foreign).unwrap()),
                        (7, sophia_9p::Errno::ESTALE.0.to_le_bytes().to_vec())
                    );
                    assert_eq!(peer.read(2, offset), event);
                }
                peer.ack(&event);
                ack
            },
            |_| {},
        ));
        h.owner.close(key).unwrap();
        assert_eq!(
            h.owner.with_connection(bar, |t| t.content_grant()).unwrap(),
            Some(bar.grant)
        );
    }
    h.owner.close(bar).unwrap();
    assert!(h.owner.collect().quiescent());
}

#[test]
fn stalled_launcher_preserves_openings_while_bar_reads_its_own_limits() {
    use sophia_runtime::ShellTransportError;

    fn serve(h: &mut Harness, operation: impl FnOnce() + Send) {
        std::thread::scope(|scope| {
            let client = scope.spawn(operation);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !client.is_finished() {
                assert!(h.owner.turn_connected().iter().all(Option::is_none));
                assert!(
                    Instant::now() < deadline,
                    "component file operation stalled"
                );
                std::thread::yield_now();
            }
            client.join().unwrap();
        });
    }

    let mut h = Harness::new();
    let bar = h.owner.reserve_attempt(0).unwrap();
    let mut panel = connect(&mut h, bar, false);
    let key = h.owner.reserve_attempt(1).unwrap();
    let mut launcher = connect(&mut h, key, true);
    let opening = |id| NativeLauncherOpening {
        grant: key.grant,
        opening: id,
        output: ContentOutputId {
            id: 1,
            generation: 1,
        },
        catalog_generation: 1,
        state_revision: 1,
    };

    // Withhold reads until the launcher cannot reserve another opening and close.
    let refused = h
        .owner
        .with_connection(key, |t| {
            let pairs = u64::from(t.content_limits().unwrap().max_control_records) / 2;
            assert!(pairs > 0);
            for id in 1..=pairs {
                let tx = TransactionId::from_raw(id);
                t.publish_native_launcher_opening(tx, opening(id)).unwrap();
                t.close_native_launcher(opening(id), tx, ContentReason::Timeout)
                    .unwrap();
            }
            let next = pairs + 1;
            assert_eq!(
                t.publish_native_launcher_opening(TransactionId::from_raw(next), opening(next)),
                Err(ShellTransportError::ContentQueueSaturated)
            );
            next
        })
        .unwrap();

    serve(&mut h, || {
        assert_eq!(
            decode_shell_file_limits(&panel.read(6, 0)).unwrap().grant,
            bar.grant
        );
        for id in 1..refused {
            for kind in [ShellFileKind::NativeOpening, ShellFileKind::NativeClosed] {
                let bytes = launcher.next_event();
                let event = decode_shell_file_native_launcher_transaction(&bytes, kind).unwrap();
                assert_eq!(event.transaction, TransactionId::from_raw(id));
                launcher.ack(&bytes);
            }
        }
        launcher.no_event();
    });
    h.owner
        .with_connection(key, |t| {
            t.publish_native_launcher_opening(TransactionId::from_raw(refused), opening(refused))
                .unwrap();
        })
        .unwrap();
    serve(&mut h, || {
        let bytes = launcher.next_event();
        let event =
            decode_shell_file_native_launcher_transaction(&bytes, ShellFileKind::NativeOpening)
                .unwrap();
        assert_eq!(
            event.record,
            ShellNativeLauncherRecord::Opening(opening(refused))
        );
        launcher.ack(&bytes);
        launcher.no_event();
    });
    h.owner.close(key).unwrap();
    h.owner.close(bar).unwrap();
    assert!(h.owner.collect().quiescent());
}
