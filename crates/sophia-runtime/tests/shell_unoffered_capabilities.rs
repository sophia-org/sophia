//! What a server without optional shell features does with a client that knows
//! them. Each content role runs over its own authenticated socket at r10, with
//! content input granted: that grant alone must admit neither new bit.
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Duration;

use sophia_protocol::shell_files::*;
use sophia_protocol::*;
use sophia_runtime::*;

#[path = "support/shell_file_peer.rs"]
mod shell_file_peer;
use shell_file_peer::Peer;

#[allow(dead_code)] // Only admission and attach; no image is uploaded here.
#[path = "support/shell_required_image.rs"]
mod image;

const RLERROR: u8 = 7;
const ENOENT: u32 = 2;
const EPOCH: u64 = 1;
const REVISION: u16 = 10;
/// Unallocated bits that the bar's optional features are drafted to use.
const UNALLOCATED: [u64; 2] = [1 << 21, 1 << 22];
/// Drafted name of the file that would offer them.
const OFFER: &[u8] = b"offer";

struct Role {
    name: &'static str,
    profile: ContentStoreProfile,
    required: u64,
    granted: u64,
}

const ROLES: [Role; 4] = [
    // The server adds work-area reservation (bit 1) to a bar's own request.
    Role {
        name: "bar",
        profile: ContentStoreProfile::Legacy,
        required: 0x8781,
        granted: 0x8783,
    },
    Role {
        name: "launcher",
        profile: ContentStoreProfile::NativeLauncher,
        required: 0x89a0,
        granted: 0x89a0,
    },
    Role {
        name: "dock",
        profile: ContentStoreProfile::PersistentCatalog,
        required: 0x91a2,
        granted: 0x91a2,
    },
    Role {
        name: "edge",
        profile: ContentStoreProfile::Edge,
        required: 0x8182,
        granted: 0x8182,
    },
];

struct Server {
    transport: ShellComponentTransport,
    epochs: ContentEpochRegistry,
    directory: PathBuf,
    // Keeps the configured image workers for the life of the connection.
    _images: ShellIsbImageOwner,
}

impl Server {
    fn new(role: &Role, case: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "shell-unoffered-{}-{}-{case}",
            std::process::id(),
            role.name
        ));
        let mut transport = ShellComponentTransport::bind_for_supervised_uid(
            &directory,
            rustix::process::geteuid().as_raw(),
        )
        .unwrap();
        let limits = ContentLimits::prototype(ContentGrant {
            connection_epoch: EPOCH,
            content_grant_epoch: 1,
        });
        let images = image::configure(&mut transport, &limits);
        let mut epochs = ContentEpochRegistry::new(64 << 20).unwrap();
        transport
            .reserve_content_with_profile(&mut epochs, limits, role.profile)
            .unwrap();
        transport
            .begin_file_negotiation(
                &epochs,
                EPOCH,
                Duration::from_secs(3),
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true,
                },
            )
            .unwrap();
        Self {
            transport,
            epochs,
            directory,
            _images: images,
        }
    }

    /// Serves the handshake to its end. A peer that gave up is reported by its
    /// own panic, not by this side's deadline.
    fn negotiate(
        &mut self,
        peer: &JoinHandle<()>,
    ) -> Option<Result<ShellV1ServerWelcome, ShellTransportError>> {
        loop {
            match self.transport.poll_negotiation(&mut self.epochs, 64 * 1024) {
                Ok(Some(welcome)) => return Some(Ok(welcome)),
                Err(error) => return Some(Err(error)),
                Ok(None) if peer.is_finished() => return None,
                Ok(None) => std::thread::yield_now(),
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn negotiate_record(required_capabilities: u64) -> Vec<u8> {
    encode_shell_file_negotiate(
        ShellFileHeader {
            kind: ShellFileKind::Negotiate,
            connection_epoch: EPOCH,
            submission_id: 1,
            sequence: 0,
        },
        ShellV1ClientHello {
            minimum_revision: REVISION,
            maximum_revision: REVISION,
            required_capabilities,
        },
    )
    .unwrap()
}

fn assert_absent(peer: &mut Peer, fid: u32, name: &[u8]) {
    let (kind, body) = peer.walk_reply(fid, name);
    assert_eq!(kind, RLERROR);
    assert_eq!(u32::from_le_bytes(body[..4].try_into().unwrap()), ENOENT);
}

fn assert_closed(error: std::io::Error) {
    assert!(
        matches!(
            error.kind(),
            std::io::ErrorKind::UnexpectedEof
                | std::io::ErrorKind::BrokenPipe
                | std::io::ErrorKind::ConnectionReset
        ),
        "{error}"
    );
}

/// A client that looks for the file, does not find it and carries on with
/// today's request, on one connection.
#[test]
fn every_role_negotiates_after_a_failed_offer_walk() {
    for role in &ROLES {
        let mut server = Server::new(role, "walk");
        let socket = server.transport.socket_path().to_owned();
        let (required, granted) = (role.required, role.granted);
        let peer = std::thread::spawn(move || {
            let mut peer = Peer::connect(&socket);
            image::setup(&mut peer);
            assert_absent(&mut peer, 6, OFFER);
            // The failed walk left its fid unused, and an ordinary file opens
            // before negotiation.
            peer.open(6, b"status", 0);
            assert_eq!(
                String::from_utf8(peer.read(6, 0)).unwrap(),
                format!(
                    "sophia-shell-status version=1 epoch={EPOCH} selected=none journal_records=0 journal_bytes=0\n"
                )
            );
            peer.clunk(6);

            peer.submit_acknowledged(&negotiate_record(required), 1);
            let negotiated = peer.next_event();
            let welcome = decode_shell_file_negotiated(&negotiated).unwrap().welcome;
            assert_eq!(
                (welcome.selected_revision, welcome.capabilities),
                (REVISION, granted)
            );
            peer.ack(&negotiated);
            // Still a working connection, and the name never appears.
            peer.open(6, b"limits", 0);
            assert_eq!(
                decode_shell_file_limits(&peer.read(6, 0))
                    .unwrap()
                    .grant
                    .connection_epoch,
                EPOCH
            );
            assert_absent(&mut peer, 7, OFFER);
        });
        let welcome = server.negotiate(&peer);
        while !peer.is_finished() {
            if server.transport.poll_io(&mut server.epochs).is_err() {
                break;
            }
            std::thread::yield_now();
        }
        if let Err(panic) = peer.join() {
            eprintln!("{}: owner result {welcome:?}", role.name);
            std::panic::resume_unwind(panic);
        }
        let welcome = welcome.expect("negotiation ended").unwrap();
        assert_eq!(
            (welcome.selected_revision, welcome.capabilities),
            (REVISION, granted),
            "{}",
            role.name
        );
    }
}

/// Each new bit is refused on its own, beside an otherwise valid request.
#[test]
fn every_role_refuses_each_unallocated_bit() {
    for role in &ROLES {
        for extra in UNALLOCATED {
            let mut server = Server::new(role, &format!("{extra:x}"));
            let socket = server.transport.socket_path().to_owned();
            let required = role.required | extra;
            let peer = std::thread::spawn(move || {
                let mut peer = Peer::connect(&socket);
                image::setup(&mut peer);
                let record = negotiate_record(required);
                peer.open(5, b"transaction", 2);
                assert_eq!(peer.write(5, &record).0, 119);
                let submit = encode_shell_file_submit(ShellFileSubmit {
                    connection_epoch: EPOCH,
                    submission_id: 1,
                    candidate_bytes: record.len() as u32,
                })
                .unwrap();
                let reply = peer.rpc(
                    118,
                    &[
                        3u32.to_le_bytes().as_slice(),
                        &0u64.to_le_bytes(),
                        &(submit.len() as u32).to_le_bytes(),
                        &submit,
                    ]
                    .concat(),
                );
                // The close may overtake the submit reply or the custody
                // record. No answer to the request itself may arrive.
                match reply {
                    Err(error) => assert_closed(error),
                    Ok(reply) => {
                        assert_eq!(reply.0, 119);
                        match peer.try_next_event() {
                            Err(error) => assert_closed(error),
                            Ok(event) => {
                                assert_eq!(
                                    decode_shell_file_submitted(&event).unwrap().submission_id,
                                    1
                                );
                                assert_closed(peer.try_next_event().unwrap_err());
                            }
                        }
                    }
                }
            });
            let outcome = server.negotiate(&peer);
            peer.join().unwrap();
            assert_eq!(
                outcome,
                Some(Err(ShellTransportError::MissingCapability)),
                "{} with {extra:#x}",
                role.name
            );
            assert!(server.transport.content_grant().is_none(), "{}", role.name);
            server.epochs.collect();
            let accounting = server.epochs.accounting();
            assert_eq!(
                (accounting.active_epochs, accounting.reserved_bytes),
                (0, 0),
                "{} with {extra:#x}",
                role.name
            );
        }
    }
}
