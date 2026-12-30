use super::*;
use std::io::Read;

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 7,
    content_grant_epoch: 7,
};

fn request() -> [u8; 96] {
    let mut bytes = [0u8; 96];
    bytes[..8].copy_from_slice(b"ST1Q\x60\0\0\0");
    for (slot, value) in bytes[8..64]
        .chunks_exact_mut(8)
        .zip([7u64, 7, 7, 9, 3, 3, 1])
    {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    bytes[72..76].copy_from_slice(&1920u32.to_le_bytes());
    bytes[76..80].copy_from_slice(&24u32.to_le_bytes());
    bytes[80..88].copy_from_slice(&184320u64.to_le_bytes());
    bytes
}

fn status(state: u16, reason: u16, bytes: u64) -> Vec<u8> {
    encode_shell_file_resource_status(
        ShellFileHeader {
            kind: ShellFileKind::ResourceStatus,
            connection_epoch: 7,
            submission_id: 0,
            sequence: 10,
        },
        &ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(3),
            record: ShellContentRecord::ResourceStatus(ContentResourceStatus {
                grant: GRANT,
                resource: ContentResourceId {
                    id: 3,
                    generation: 1,
                },
                status: state,
                reason,
                next_ordinal: 0,
                admitted_bytes: bytes,
            }),
        },
    )
    .unwrap()
}

fn release() -> [u8; 96] {
    let mut b = request();
    b[3] = b'R';
    b[32] = 11;
    b[64..].fill(0);
    b
}

#[test]
fn every_request_identity_is_bound() {
    let check = |b: &[u8]| Expect::Request(3).verify(ST1, GRANT, 9, b);
    check(&request()).unwrap();
    for at in (8..64).step_by(8) {
        let mut b = request();
        b[at] ^= 1;
        assert!(check(&b).is_err(), "offset {at}");
    }
}

#[test]
fn rectangle_overflow_and_short_lengths_are_refused() {
    let check = |b: &[u8]| Expect::Request(3).verify(ST1, GRANT, 9, b);
    for at in [64, 68, 72, 76] {
        let mut b = request();
        b[at..at + 4].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(check(&b).is_err());
    }
    let mut b = request();
    assert!(check(&b[..95]).is_err());
    b[80..88].copy_from_slice(&184319u64.to_le_bytes());
    assert!(check(&b).is_err());
    assert!(
        Expect::Status(3)
            .verify(ST1, GRANT, 10, &status(2, 0, 184319))
            .is_err()
    );
}

#[test]
fn even_a_successful_release_cannot_stand_in_for_status() {
    let mut early = release();
    early[32] = 10;
    assert!(Expect::Status(3).verify(ST1, GRANT, 10, &early).is_err());
    Expect::Status(3)
        .verify(ST1, GRANT, 10, &status(2, 0, 184320))
        .unwrap();
    Expect::Release(3)
        .verify(ST1, GRANT, 11, &release())
        .unwrap();
}

#[test]
fn cancellation_and_refusal_are_not_success() {
    assert!(
        Expect::Status(3)
            .verify(ST1, GRANT, 10, &status(4, 11, 0))
            .is_err()
    );
    assert!(
        Expect::Status(3)
            .verify(ST1, GRANT, 10, &status(3, 1, 0))
            .is_err()
    );
    let mut b = release();
    b[88] = 11;
    assert!(Expect::Release(3).verify(ST1, GRANT, 11, &b).is_err());
}

#[test]
fn failed_stream_and_expired_deadline_do_not_complete() {
    let (mut tx, mut rx) = UnixStream::pair().unwrap();
    let pixels = vec![0x55; FRAME_BYTES];
    assert!(send(&mut tx, 3, &pixels, Instant::now()).is_err());
    rx.set_nonblocking(true).unwrap();
    assert_eq!(
        rx.read(&mut [0; 1]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    drop(rx);
    assert!(send(&mut tx, 3, &pixels, Instant::now() + WAIT).is_err());
}

#[test]
fn pinned_session_examples_match_every_control_byte() {
    let grant = ContentGrant {
        connection_epoch: 41,
        content_grant_epoch: 41,
    };
    let mut lines = include_str!("../../../../spec/golden/sophia-shell-transfer-v1.tsv").lines();
    #[cfg(feature = "experimental-panel-pull")]
    let mut pulls = include_str!("../../../../spec/golden/sophia-shell-pull-v1.tsv").lines();
    for tag in ["ST1D", "ST1O", "ST1Q", "ST1R"] {
        let (kind, hex) = lines.next().unwrap().split_once('\t').unwrap();
        assert_eq!(kind, tag);
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let accepts = |profile, record: &[u8]| match tag {
            "ST1D" => panel_binding(profile, grant).discovery(1) == record,
            "ST1O" => panel_binding(profile, grant).frame(1, resource(1)).offer(1) == record,
            "ST1Q" => Expect::Request(1).verify(profile, grant, 9, record).is_ok(),
            "ST1R" => Expect::Release(1)
                .verify(profile, grant, 11, record)
                .is_ok(),
            _ => unreachable!(),
        };
        assert!(accepts(ST1, &bytes));
        let mut legacy = bytes.clone();
        legacy[..3].copy_from_slice(b"PT3");
        assert!(!accepts(ST1, &legacy), "{tag} legacy magic");
        for i in 0..bytes.len() {
            let mut changed = bytes.clone();
            changed[i] ^= 1;
            assert!(!accepts(ST1, &changed), "{tag} at byte {i}");
        }
        #[cfg(feature = "experimental-panel-pull")]
        {
            let (name, hex) = pulls.next().unwrap().split_once('\t').unwrap();
            assert_eq!(name, tag.replace("ST1", "SP1"));
            let mut pull: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            assert!(accepts(SP1, &pull));
            assert!(!accepts(ST1, &pull));
            assert!(!accepts(SP1, &bytes));
            for i in 0..pull.len() {
                pull[i] ^= 1;
                assert!(!accepts(SP1, &pull), "{tag} pull at byte {i}");
                pull[i] ^= 1;
            }
        }
    }
    assert!(lines.next().is_none());
    #[cfg(feature = "experimental-panel-pull")]
    assert!(pulls.next().is_none());
}

#[test]
fn legacy_magic_cannot_authorize_a_transfer() {
    let mut old_request = request();
    old_request[..4].copy_from_slice(b"PT3Q");
    assert!(
        Expect::Request(3)
            .verify(ST1, GRANT, 9, &old_request)
            .is_err()
    );
    let mut old_release = release();
    old_release[..4].copy_from_slice(b"PT3R");
    assert!(
        Expect::Release(3)
            .verify(ST1, GRANT, 11, &old_release)
            .is_err()
    );
}

#[test]
fn negotiated_modes_never_downgrade_or_accept_extra_bits() {
    let welcome = |profile, mode, selected_revision, capabilities| {
        let bytes = encode_shell_file_negotiated(
            ShellFileHeader {
                kind: ShellFileKind::Negotiated,
                connection_epoch: 7,
                submission_id: 0,
                sequence: 2,
            },
            ShellFileNegotiated {
                welcome: ShellV1ServerWelcome {
                    selected_revision,
                    connection_epoch: 7,
                    capabilities,
                    max_descriptors: 16,
                    max_label_bytes: 128,
                    max_pending_activations: 16,
                },
                limits_published: true,
            },
        )
        .unwrap();
        Expect::Welcome(mode)
            .verify(profile, GRANT, 2, &bytes)
            .is_ok()
    };
    #[cfg(feature = "experimental-panel-pull")]
    for (mode, mask) in [
        (Mode::Transfers, 0x1000_0783),
        (Mode::RetainedPair, 0x1004_0783),
    ] {
        let hello = mode.hello(SP1);
        assert_eq!(
            (
                hello.minimum_revision,
                hello.maximum_revision,
                hello.required_capabilities
            ),
            (19, 19, mask - 2)
        );
        assert!(welcome(SP1, mode, 19, mask));
        assert!(!welcome(SP1, mode, 18, mask));
        assert!(!welcome(
            SP1,
            mode,
            18,
            mode.hello(ST1).required_capabilities | 2
        ));
        assert!(!welcome(ST1, mode, 19, mask));
        for bit in 0..64 {
            assert!(!welcome(SP1, mode, 19, mask ^ (1u64 << bit)));
        }
    }
    let accepts = |rev, mask| welcome(ST1, Mode::Transfers, rev, mask);
    assert!(!accepts(16, 0x0200_0783));
    assert!(!accepts(16, 0x0800_0783));
    assert!(!accepts(18, 0x0200_0783));
    assert!(!accepts(18, 0x0800_0781));
    assert!(!accepts(18, 0x0800_0783 | SHELL_FRAME_CAPABILITY));
    assert!(accepts(18, 0x0800_0783));
    let frames = |rev, mask| welcome(ST1, Mode::RetainedPair, rev, mask);
    assert!(frames(18, 0x0804_0783));
    assert!(!frames(13, 0x0804_0783));
    assert!(!frames(18, 0x0800_0783));
    for bit in 0..64 {
        assert!(!frames(18, 0x0804_0783 ^ (1u64 << bit)));
    }
}

#[test]
fn only_the_selected_profile_is_requested() {
    for (mode, mask) in [
        (Mode::Transfers, 0x0800_0781),
        (Mode::RetainedPair, 0x0804_0781),
    ] {
        let bytes =
            encode_shell_file_negotiate(header(7, 1, ShellFileKind::Negotiate), mode.hello(ST1))
                .unwrap();
        let hello = decode_shell_file_negotiate(&bytes).unwrap();
        assert_eq!((hello.minimum_revision, hello.maximum_revision), (18, 18));
        assert_eq!(hello.required_capabilities, mask);
    }
}

#[cfg(feature = "experimental-panel-pull")]
#[test]
fn pull_status_and_release_have_separate_ordered_checks() {
    assert_eq!(SP1.file, b"pixel-pull-v1");
    let mut r = release();
    r[..3].copy_from_slice(b"SP1");
    assert!(Expect::Status(3).verify(SP1, GRANT, 10, &r).is_err());
    assert!(
        Expect::Status(3)
            .verify(SP1, GRANT, 10, &status(3, 1, 0))
            .is_err()
    );
    Expect::Status(3)
        .verify(SP1, GRANT, 10, &status(2, 0, 184320))
        .unwrap();
    Expect::Release(3).verify(SP1, GRANT, 11, &r).unwrap();
}

#[cfg(feature = "experimental-panel-pull")]
#[path = "private_panel_window.rs"]
mod window;

#[cfg(all(feature = "experimental-panel-pull", target_arch = "x86_64"))]
#[test]
fn invalid_relay_refuses_before_version() {
    use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
    use std::{
        fs::File,
        os::{
            fd::AsRawFd,
            unix::net::{UnixDatagram, UnixListener},
        },
    };
    let source = File::from(memfd_create("panel", MemfdFlags::ALLOW_SEALING).unwrap());
    source.set_len(FRAME_BYTES as u64).unwrap();
    fcntl_add_seals(
        &source,
        SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL,
    )
    .unwrap();
    let (bad, _peer) = UnixDatagram::pair().unwrap();
    let path = std::env::temp_dir().join(format!("sp1-refusal-{}.sock", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let connect =
        |relay| PullPanel::connect_protected(&path, 1, Mode::Transfers, source.as_raw_fd(), relay);
    let alias = connect(source.as_raw_fd());
    let invalid = connect(bad.as_raw_fd());
    std::fs::remove_file(&path).unwrap();
    assert!(alias.is_err() && invalid.is_err());
    let (mut role, _) = listener.accept().unwrap();
    role.set_nonblocking(true).unwrap();
    assert_eq!(role.read(&mut [0]).unwrap(), 0);
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
