//! Mapped control handshake and paired journal reads on the real 9P ring.
use super::*;

pub(super) fn check_control_ring(
    mut peer: raw::Peer,
    side: std::os::fd::BorrowedFd<'_>,
    case: ReadCase,
    receipt_seen: std::sync::mpsc::Sender<()>,
) -> Vec<(u64, usize)> {
    use sophia_ring_transport::{Local, Notification, RingStream, packet::Direction};
    use std::io::{Read, Write};
    peer.open(5, b"transaction-reuse", 2);
    let kind = if case.retiring() {
        ShellFileKind::ResourceRetire
    } else {
        ShellFileKind::FrameDemand
    };
    let data = if case.retiring() {
        resource_record(
            kind,
            42,
            113,
            ShellContentRecord::ResourceRetire(ContentResourceRetire {
                grant: GRANT,
                resource: RESOURCE_TWO,
            }),
        )
    } else {
        encode_shell_file_transaction(
            ShellFileHeader {
                kind: ShellFileKind::FrameDemand,
                connection_epoch: 1,
                submission_id: 42,
                sequence: 0,
            },
            &ShellFileTransactionRecord {
                transaction: TransactionId::from_raw(113),
                record: ShellContentRecord::FrameDemand(ContentFrameDemand {
                    grant: GRANT,
                    output: OUTPUT,
                    allocation: ContentAllocationId::default(),
                    demand_id: 17,
                    reason: 1,
                }),
            },
        )
        .unwrap()
    };
    let submit = encode_shell_file_submit(ShellFileSubmit {
        connection_epoch: 1,
        submission_id: 42,
        candidate_bytes: data.len() as u32,
    })
    .unwrap();

    let journal_offset = peer.event_offset();
    peer.open(81, b"control-ring-v1", 0);
    let read = |offset: u64| {
        [
            81_u32.to_le_bytes().as_slice(),
            &offset.to_le_bytes(),
            &1_u32.to_le_bytes(),
        ]
        .concat()
    };
    assert_eq!(
        peer.rpc(116, &read(0)).unwrap(),
        (117, vec![1, 0, 0, 0, b'P'])
    );
    let (local, file) = Local::create().unwrap();
    let id = identity();
    let words = [
        id.grant.connection_epoch,
        id.grant.content_grant_epoch,
        id.channel,
        id.ring,
        id.generation,
    ];
    Direction::Offer.send(side, words, &file).unwrap();
    let timeout = rustix::event::Timespec {
        tv_sec: 2,
        tv_nsec: 0,
    };
    let wait = |fd| {
        assert_eq!(
            rustix::event::poll(
                &mut [rustix::event::PollFd::from_borrowed_fd(
                    fd,
                    rustix::event::PollFlags::IN
                )],
                Some(&timeout)
            )
            .unwrap(),
            1
        )
    };
    wait(side);
    let mut msg = crate::image_channel::receive_image_datagram(side)
        .unwrap()
        .unwrap();
    assert_eq!(msg.bytes(), Direction::Ready.packet(words).unwrap());
    assert_eq!(msg.descriptor_count(), 1);
    let endpoint = local
        .connect(&msg.take_descriptor(0).unwrap().into())
        .unwrap();
    assert_eq!(
        peer.rpc(116, &read(1)).unwrap(),
        (117, vec![1, 0, 0, 0, b'R'])
    );
    let mut ring =
        RingStream::new(endpoint, peer.into_stream(), Notification::WaitingPeer).unwrap();
    ring.write_all(&[11, 0, 0, 0, 120, 1, 0, 81, 0, 0, 0])
        .unwrap();
    let read_exact = |ring: &mut RingStream, reply: &mut [u8]| {
        let mut read = 0;
        let end = Instant::now() + Duration::from_secs(3);
        while read < reply.len() {
            assert!(Instant::now() < end);
            if !ring.prepare_wait(true, false).unwrap() {
                assert_eq!(
                    rustix::event::poll(
                        &mut [rustix::event::PollFd::new(
                            &*ring,
                            rustix::event::PollFlags::IN
                        )],
                        Some(&timeout)
                    )
                    .unwrap(),
                    1
                );
                ring.consume_notification().unwrap();
            }
            match ring.read(&mut reply[read..]) {
                Ok(0) => panic!("EOF before ring reply"),
                Ok(n) => read += n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                Err(e) => panic!("{e}"),
            }
        }
    };
    let reply = |ring: &mut RingStream, kind, tag| {
        let mut header = [0; 7];
        read_exact(ring, &mut header);
        let size = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
        assert!((7..=65536).contains(&size));
        assert_eq!(&header[4..], &[kind, tag, 0]);
        let mut body = vec![0; size - 7];
        read_exact(ring, &mut body);
        body
    };
    assert!(reply(&mut ring, 121, 1).is_empty());
    let request = |kind, tag, body: &[u8]| {
        [
            &((7 + body.len()) as u32).to_le_bytes()[..],
            &[kind, tag, 0],
            body,
        ]
        .concat()
    };
    let write = |fid: u32, bytes: &[u8]| {
        [
            &fid.to_le_bytes()[..],
            &0u64.to_le_bytes(),
            &(bytes.len() as u32).to_le_bytes(),
            bytes,
        ]
        .concat()
    };
    let read = |offset: u64, count: u32| {
        [
            &2u32.to_le_bytes()[..],
            &offset.to_le_bytes(),
            &count.to_le_bytes(),
        ]
        .concat()
    };

    // Rgetattr fences the first Tread so it is pending before either Twrite.
    ring.write_all(&request(
        116,
        2,
        &read(
            journal_offset,
            if matches!(case, ReadCase::Short | ReadCase::ShortRetire) {
                48
            } else {
                65500
            },
        ),
    ))
    .unwrap();
    ring.write_all(&request(
        24,
        3,
        &[&1u32.to_le_bytes()[..], &0x7ffu64.to_le_bytes()].concat(),
    ))
    .unwrap();
    reply(&mut ring, 25, 3);
    let batch = [
        request(118, 4, &write(5, &data)),
        request(118, 5, &write(3, &submit)),
    ]
    .concat();
    ring.write_all(&batch).unwrap();
    assert_eq!(reply(&mut ring, 119, 4), (data.len() as u32).to_le_bytes());
    assert_eq!(
        reply(&mut ring, 119, 5),
        (submit.len() as u32).to_le_bytes()
    );
    let mut deliveries = Vec::new();
    let mut offset = journal_offset;
    let mut count = 0;
    let mut prev = None;
    for tag in [2, 6] {
        if tag == 6 {
            ring.write_all(&request(116, tag, &read(offset, 65500)))
                .unwrap();
        }
        let bytes = reply(&mut ring, 117, tag);
        let n = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert!(n > 0);
        assert_eq!(bytes.len(), n + 4);
        deliveries.push((offset, n));
        let mut records = &bytes[4..];
        while !records.is_empty() {
            let len = u32::from_le_bytes(records[..4].try_into().unwrap()) as usize;
            let (first, rest) = records.split_at(len);
            let hdr = decode_shell_file_record_at_revision(first, ShellFileClass::Event, 10)
                .unwrap()
                .header;
            if let Some(seq) = prev {
                assert_eq!(hdr.sequence, seq + 1);
            }
            prev = Some(hdr.sequence);
            match count {
                0 => {
                    let s = decode_shell_file_submitted_at_revision(first, 10).unwrap();
                    assert_eq!(s.submission_id, 42);
                    assert_eq!(s.candidate_kind, kind);
                }
                1 if case.retiring() => {
                    let release = decode_shell_file_resource_released(first).unwrap();
                    assert_eq!(release.transaction.raw(), 113);
                    let ShellContentRecord::ResourceReleased(release) = release.record else {
                        panic!("expected resource release");
                    };
                    assert_eq!(release.grant, GRANT);
                    assert_eq!(release.resource, RESOURCE_TWO);
                }
                1 => {
                    let permit =
                        decode_shell_file_transaction(first, ShellFileKind::FramePermit).unwrap();
                    assert_eq!(permit.transaction.raw(), 113);
                    let ShellContentRecord::FramePermit(permit) = permit.record else {
                        panic!("expected FramePermit");
                    };
                    assert_eq!(permit.grant, GRANT);
                    assert_eq!(permit.output, OUTPUT);
                    assert_eq!(permit.demand_id, 17);
                    assert_eq!(permit.permit_id, 37);
                    assert_eq!(permit.state, 1);
                }
                _ => panic!("extra record"),
            }

            offset += len as u64;
            count += 1;
            records = rest;
        }
        let ack = encode_shell_file_ack(ShellFileAck {
            connection_epoch: 1,
            sequence: prev.unwrap(),
        })
        .unwrap();
        ring.write_all(&request(118, 7, &write(4, &ack))).unwrap();
        assert_eq!(reply(&mut ring, 119, 7), (ack.len() as u32).to_le_bytes());

        if matches!(case, ReadCase::Withheld | ReadCase::HeldLease) && tag == 2 {
            assert_eq!(count, 1);
            receipt_seen.send(()).unwrap();
        }
        if count == 2 {
            break;
        }
    }
    assert_eq!(count, 2);
    deliveries
}
