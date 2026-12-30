//! Actual colour subprocess, scripted Session endpoints, no desktop.
use super::*;
use sophia_shell_protocol::{shell_files::*, *};

fn packet(kind: u8, words: &[u64], ints: &[u32]) -> Vec<u8> {
    let mut bytes = b"SP1".to_vec();
    bytes.push(kind);
    bytes.extend((32u32 + 8 * words.len() as u32 + 4 * ints.len() as u32).to_le_bytes());
    for n in [101, 102, 103].iter().chain(words) {
        bytes.extend(n.to_le_bytes());
    }
    for n in ints {
        bytes.extend(n.to_le_bytes());
    }
    bytes
}

pub(super) fn exercise(
    mut role: Script,
    app: Fid,
    events: Fid,
    channel: &Handle,
    case: Case,
) -> Option<Owner> {
    let discovery = packet(b'D', &[1, WINDOW, 1, 103, 102, 540, 352], &[]);
    let file = Handle::from(
        fs::memfd_create("pull", MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING).unwrap(),
    );
    file.set_len(540 * 352 * 4 - u64::from(case == Case::TooLarge))
        .unwrap();
    fs::fcntl_add_seals(&file, SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL).unwrap();
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let handles = [file.as_fd()];
    assert!(control.push(SendAncillaryMessage::ScmRights(&handles)));
    assert_eq!(
        net::sendmsg(
            channel,
            &[IoSlice::new(&discovery)],
            &mut control,
            SendFlags::NOSIGNAL
        )
        .unwrap(),
        88
    );

    // C validates the backing on recvmsg, before opening the discovery file.
    if case == Case::TooLarge && std::env::var_os("SOPHIA_COLOUR_PEER").is_some() {
        return None;
    }
    let frames = role.open("windows/00000000000000a1/pixel-pull-v1", 2);
    let mut owner = Owner {
        ring: [0; 4],
        id: 0,
        sequence: 0,
        extent: 540 * 352 * 4,
        first_frame: 1,
        role,
        app,
        events,
        frames,
        pending: HashMap::new(),
        file,
        serial: 0,
        colour: RED,
        size: (540, 352),
    };
    // Reuse the four independent fixture launches. Refuse a mismatched
    // descriptor packet, a short backing, and a premature release.
    let mut from_file = discovery;
    if case == Case::Escape {
        from_file[24] ^= 1;
    }
    owner.reply(frames, &from_file);
    if matches!(case, Case::Escape | Case::TooLarge) {
        return Some(owner);
    }
    let mut earliest = None;
    for (n, serial, w, h) in [
        (1u64, 1, 540u32, 352u32),
        (2, 3, 300, 150),
        (3, 3, 300, 150),
    ] {
        let size = u64::from(w) * u64::from(h) * 4;
        let offer = packet(
            b'O',
            &[n, 1, n, WINDOW, 1, 103, 102, serial],
            &[w, h, w * 4, 1, 0, 0, w, h],
        );
        owner.write(frames, &offer, None);
        if let Some(at) = earliest.take() {
            assert!(std::time::Instant::now() >= at, "immediate retry");
        }
        let mut image = vec![0; size as usize];
        owner.file.read_exact_at(&mut image, 0).unwrap();
        assert!(image.chunks_exact(4).all(|p| p == RED));
        // The last cancellation gets no Q and no input to provoke another draw.
        let early = n == 2;
        let seq = n * 3 - u64::from(n >= 2);
        if !early {
            owner.reply(
                frames,
                &packet(
                    b'Q',
                    &[seq - 2, n, 1, n],
                    &[0, 0, w, h, size as u32, 0, 0, 0],
                ),
            );
        }
        if case == Case::Logout {
            owner.reply(frames, &packet(b'R', &[seq - 1, n, 1, n, 0, 0, 0, 0], &[]));
            return Some(owner);
        }
        let cancelled = n == 1;
        if cancelled {
            owner.event(
                2,
                0,
                Event::Configure {
                    width: 400,
                    height: 200,
                    scale: 120,
                },
            );
            owner.event(
                3,
                0,
                Event::Configure {
                    width: 200,
                    height: 100,
                    scale: 180,
                },
            );
        }
        let cancelled = cancelled || early;
        let reason = if cancelled { 11 } else { 0 };
        let status = encode_shell_file_resource_status(
            ShellFileHeader {
                kind: ShellFileKind::ResourceStatus,
                connection_epoch: 101,
                submission_id: 0,
                sequence: seq - 1,
            },
            &ShellFileTransactionRecord {
                transaction: TransactionId::from_raw(n),
                record: ShellContentRecord::ResourceStatus(ContentResourceStatus {
                    grant: ContentGrant {
                        connection_epoch: 101,
                        content_grant_epoch: 102,
                    },
                    resource: ContentResourceId {
                        id: 1,
                        generation: n,
                    },
                    reason,
                    status: if cancelled { 4 } else { 2 },
                    next_ordinal: 0,
                    admitted_bytes: if cancelled { 0 } else { size },
                }),
            },
        )
        .unwrap();
        owner.reply(frames, &status);
        if cancelled {
            earliest = Some(std::time::Instant::now() + Duration::from_millis(500));
        }
        owner.reply(
            frames,
            &packet(b'R', &[seq, n, 1, n, 0, 0, 0, reason.into()], &[]),
        );
    }
    owner.event(4, 0, Event::CloseRequested);
    owner.close();
    Some(owner)
}
