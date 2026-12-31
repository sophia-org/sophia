//! Session-owned configuration and real sockets, with supplied afid authority.
//! This does not test Factotum or protected process launch.
use sophia_config::ShellComponentRole;
use sophia_protocol::{shell_files::*, *};
use sophia_runtime::*;
use sophia_session::shell_component_connections::*;
use std::time::{Duration, Instant};
#[path = "../../sophia-runtime/tests/support/image_test_authority.rs"]
mod authority;
#[path = "support/component_image_custody.rs"]
mod image_custody;
#[path = "../../sophia-runtime/tests/support/shell_file_peer.rs"]
mod raw;

fn attach(peer: &mut raw::Peer) {
    assert_eq!(
        peer.rpc(
            100,
            &[
                65536u32.to_le_bytes().as_slice(),
                &8u16.to_le_bytes(),
                b"9P2000.L"
            ]
            .concat()
        )
        .unwrap()
        .0,
        101
    );
    assert_eq!(
        peer.rpc(
            102,
            &[
                10u32.to_le_bytes().as_slice(),
                &[0; 4],
                &u32::MAX.to_le_bytes()
            ]
            .concat()
        )
        .unwrap()
        .0,
        103
    );
    assert_eq!(
        peer.rpc(
            104,
            &[
                1u32.to_le_bytes().as_slice(),
                &10u32.to_le_bytes(),
                &[0; 4],
                &u32::MAX.to_le_bytes()
            ]
            .concat()
        )
        .unwrap()
        .0,
        105
    );
    peer.set_revision(10);
    peer.open(2, b"events", 0);
    peer.open(3, b"submit", 1);
    peer.open(4, b"ack", 1);
}

#[test]
fn session_configures_each_authenticated_epoch_and_joins_the_image_socket() {
    joined_epochs(false, false, &[(10, false), (6, false), (10, false)]);
}

#[cfg(feature = "experimental-native-frame-transaction")]
#[test]
fn sft_opt_in_joins_the_image_socket_and_keeps_ordinary_epochs_ordinary() {
    joined_epochs(true, false, &[(13, false), (10, false), (13, false)]);
}

#[cfg(feature = "experimental-native-frame-transaction")]
#[test]
fn terminal_permission_keeps_unrequested_and_ordinary_epochs_ordinary() {
    joined_epochs(
        true,
        true,
        &[(13, true), (13, false), (10, false), (13, true)],
    );
}

fn joined_epochs(frame_transactions: bool, terminal_only: bool, revisions: &[(u16, bool)]) {
    let directory = std::env::temp_dir().join(format!(
        "session-image-{}-{frame_transactions}-{terminal_only}",
        std::process::id()
    ));
    let mut owner = ShellComponentConnections::new().unwrap();
    let slot = owner
        .add(
            "bar",
            ShellComponentRole::Bar,
            &directory,
            rustix::process::geteuid().as_raw(),
        )
        .unwrap();
    if frame_transactions {
        #[cfg(feature = "experimental-native-frame-transaction")]
        if terminal_only {
            owner.enable_terminal_frame_transactions().unwrap();
        } else {
            owner.enable_frame_transactions().unwrap();
        }
        #[cfg(not(feature = "experimental-native-frame-transaction"))]
        panic!("SFT not built");
    }
    for &(revision, terminal_requested) in revisions {
        let key = owner.reserve_attempt(slot).unwrap();
        owner
            .begin_authenticated_negotiation(
                key,
                &ProtectionDomainEvidence {
                    backend: ProtectionBackendKind::LinuxNamespace,
                    supervisor_pid: std::process::id(),
                    peer_pid: std::process::id(),
                    roles: [ProtectionDomainRole::MetadataShell].into_iter().collect(),
                },
                Duration::from_secs(2),
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: false,
                },
                Box::new(authority::Factory),
            )
            .unwrap();
        let path = owner.socket_path(slot).unwrap().to_owned();
        let image_path = directory.join("image.sock");
        let (admitted, admission) = std::sync::mpsc::channel();
        let (close_source, await_close) = std::sync::mpsc::channel();
        let (change_topology, topology) = std::sync::mpsc::channel();
        let (completed, completion) = std::sync::mpsc::channel();
        let (finish, finished) = std::sync::mpsc::channel();
        let peer = std::thread::spawn(move || {
            let mut peer = raw::Peer::connect(&path);
            attach(&mut peer);
            let negotiate = encode_shell_file_negotiate(
                ShellFileHeader {
                    kind: ShellFileKind::Negotiate,
                    connection_epoch: key.grant.connection_epoch,
                    submission_id: 1,
                    sequence: 0,
                },
                ShellV1ClientHello {
                    minimum_revision: revision,
                    maximum_revision: revision,
                    required_capabilities: SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER
                        | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                        | if matches!(revision, 10 | 13) {
                            1 << 15
                        } else {
                            0
                        }
                        | if revision == 13 { 1 << 18 } else { 0 }
                        | if terminal_requested { 1 << 19 } else { 0 },
                },
            )
            .unwrap();
            peer.submit_acknowledged(&negotiate, 1);
            let event = peer.next_event();
            let welcome = decode_shell_file_negotiated(&event).unwrap().welcome;
            assert_eq!(welcome.selected_revision, revision);
            assert_eq!(welcome.capabilities & (1 << 19) != 0, terminal_requested);
            peer.ack(&event);
            peer.set_revision(revision);
            if !matches!(revision, 10 | 13) {
                let reply = peer
                    .rpc(
                        110,
                        &[
                            1u32.to_le_bytes().as_slice(),
                            &6u32.to_le_bytes(),
                            &1u16.to_le_bytes(),
                            &13u16.to_le_bytes(),
                            b"image-channel",
                        ]
                        .concat(),
                    )
                    .unwrap();
                assert_eq!(reply.0, 7);
                assert_eq!(u32::from_le_bytes(reply.1.try_into().unwrap()), 2);
                completed.send(()).unwrap();
                finished.recv_timeout(Duration::from_secs(2)).unwrap();
                return;
            }
            peer.open(6, b"image-channel", 0);
            let discovery =
                ShellImageDiscovery::decode(std::str::from_utf8(&peer.read(6, 0)).unwrap())
                    .unwrap();
            assert_eq!(discovery.connection_epoch, key.grant.connection_epoch);
            assert_eq!(discovery.channel_generation, key.grant.connection_epoch);
            assert_eq!(discovery.source_kinds, 4);
            peer.open(7, b"image-limits", 0);
            let bytes = peer.read(7, 0);
            let record =
                decode_shell_file_record_at_revision(&bytes, ShellFileClass::Object, 10).unwrap();
            let limits = ShellImageLimits::decode(record.body).unwrap();
            peer.open(18, b"limits", 0);
            let role = decode_shell_file_limits(&peer.read(18, 0)).unwrap();
            let source_bytes = OwnedRingGeometry::new(1, role.max_resource_bytes as usize)
                .unwrap()
                .source_bytes() as u64;
            assert_eq!(limits.max_resource_bytes, role.max_resource_bytes);
            assert_eq!(
                limits.max_sealed_backing_bytes,
                role.max_resident_bytes + role.max_retiring_bytes + source_bytes
            );
            assert_eq!(limits.max_offers, role.max_open_transfers.min(4));
            let socket = rustix::net::socket_with(
                rustix::net::AddressFamily::UNIX,
                rustix::net::SocketType::SEQPACKET,
                rustix::net::SocketFlags::CLOEXEC,
                None,
            )
            .unwrap();
            rustix::net::connect(
                &socket,
                &rustix::net::SocketAddrUnix::new(image_path).unwrap(),
            )
            .unwrap();
            let hello = ShellImagePacket::Hello {
                connection_epoch: discovery.connection_epoch,
                channel_generation: discovery.channel_generation,
            }
            .encode()
            .unwrap();
            rustix::net::send(&socket, &hello, rustix::net::SendFlags::NOSIGNAL).unwrap();
            let event = image_custody::next_kind(&mut peer, ShellFileKind::ChannelReady);
            let record =
                decode_shell_file_record_at_revision(&event, ShellFileClass::Event, 10).unwrap();
            assert_eq!(
                ShellChannelReady::decode(record.body)
                    .unwrap()
                    .channel_generation,
                discovery.channel_generation
            );
            let ack = encode_shell_file_ack(ShellFileAck {
                connection_epoch: record.header.connection_epoch,
                sequence: record.header.sequence,
            })
            .unwrap();
            assert_eq!(peer.write(4, &ack).0, 119);
            peer.open(9, b"image-formats", 0);
            let old_formats = peer.read(9, 0);
            change_topology.send(()).unwrap();
            let changed = image_custody::next_kind(&mut peer, ShellFileKind::ObjectPublished);
            image_custody::ack(&mut peer, &changed);
            // The topology announcement follows both replacements; open fids
            // still read the exact bytes they pinned before that publication.
            assert_eq!(peer.read(9, 0), old_formats);
            assert_eq!(
                ShellImageDiscovery::decode(std::str::from_utf8(&peer.read(6, 0)).unwrap())
                    .unwrap(),
                discovery
            );
            peer.open(8, b"image-channel", 0);
            let current =
                ShellImageDiscovery::decode(std::str::from_utf8(&peer.read(8, 0)).unwrap())
                    .unwrap();
            assert_eq!(current.formats_generation, 2);
            assert_eq!(peer.rpc(120, &9u32.to_le_bytes()).unwrap().0, 121);
            peer.open(11, b"image-formats", 0);
            let bytes = peer.read(11, 0);
            let record =
                decode_shell_file_record_at_revision(&bytes, ShellFileClass::Object, 10).unwrap();
            assert_eq!(
                ShellImageFormats::decode(record.body)
                    .unwrap()
                    .formats_generation,
                2
            );
            let metadata = image_custody::admit_unsent(&mut peer, key.grant);
            admitted.send(()).unwrap();
            await_close.recv_timeout(Duration::from_secs(2)).unwrap();
            if key.grant.connection_epoch == 3 {
                let (kind, body) = peer.walk_reply(81, b"control-ring-v1");
                assert_eq!((kind, body.as_slice()), (7, 2_u32.to_le_bytes().as_slice()));
                image_custody::complete_source(
                    &mut peer,
                    &socket,
                    key.grant,
                    metadata,
                    discovery.channel_generation,
                );
                if cfg!(all(
                    feature = "panel-control-ring",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                )) {
                    peer.open(81, b"control-ring-v1", 0);
                }
            }
            completed.send(()).unwrap();
            finished.recv_timeout(Duration::from_secs(2)).unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut published = false;
        let mut ready_fds = None;
        while !peer.is_finished() {
            if completion.try_recv().is_ok() {
                finish.send(()).unwrap();
                break;
            }
            assert!(Instant::now() < deadline);
            for (_, result) in owner.poll_negotiations(65536).into_iter().flatten() {
                result.unwrap();
            }
            assert!(owner.turn_connected().iter().all(Option::is_none));
            if topology.try_recv().is_ok() {
                ready_fds = Some(owner.poll_fds().len());
                owner
                    .with_connection(key, |transport| image_custody::publish(transport, 2))
                    .unwrap();
            }
            if matches!(revision, 10 | 13)
                && owner.phase(key) == Ok(ComponentConnectionPhase::Connected)
            {
                let now = owner.content_clock_msec();
                owner
                    .with_connection(key, |transport| {
                        image_custody::service(transport, now, &mut published);
                    })
                    .unwrap();
            }
            if admission.try_recv().is_ok() {
                assert_eq!(owner.accounting().memory.staging, 0);
                assert_eq!(owner.accounting().source_bytes, 8192);
                assert_eq!(
                    owner.poll_fds().len(),
                    ready_fds.unwrap(),
                    "registration holds storage, not a worker job"
                );
                close_source.send(()).unwrap();
            }
            let mut fds = owner.poll_fds();
            rustix::event::poll(
                &mut fds,
                Some(&rustix::event::Timespec {
                    tv_sec: 0,
                    tv_nsec: 1_000_000,
                }),
            )
            .unwrap();
        }
        peer.join().unwrap();
        owner.close(key).unwrap();
        assert!(owner.turn_connected().iter().all(Option::is_none));
        assert!(owner.poll_fds().is_empty());
        assert!(owner.collect().quiescent());
    }
    owner.finish_after_backend_drop(()).unwrap();
    drop(owner);
    assert!(
        !directory.exists(),
        "image listener drops before its endpoint"
    );
}
