//! File custody uses the production export, journal and driver-issued permit.
//! Payloads in this fixture deliberately use a tiny test codec: these controls
//! are not scalar-schema interoperability or authenticated launch evidence.
#![cfg(test)]

use super::super::adapter::{PolicyAdapter, PolicyProfileAdmission};
use super::super::{PolicyTransportCommand, PolicyTransportEvent};
use super::owner::{Handle, Node};
use super::*;
use sophia_protocol::{PolicyConfiguration, TransactionId, WmChromePolicy};
use std::sync::mpsc::sync_channel;

impl<C: PolicyFileCodec> NinePReactor<C> {
    pub(in crate::live_session::policy_transport_worker::ninep) fn adopt_with_cancellation(
        stream: UnixStream,
        owner: WmFiles<C>,
        cancellation: Arc<NinePCancellation>,
    ) -> Result<Self, String> {
        Self::adopt_with_authentication(stream, owner, cancellation, None)
    }

    pub(in crate::live_session::policy_transport_worker) fn adopt(
        stream: UnixStream,
        owner: WmFiles<C>,
    ) -> Result<Self, String> {
        Self::adopt_with_cancellation(stream, owner, NinePCancellation::new())
    }
    pub(in crate::live_session::policy_transport_worker) fn stop_handle(
        &self,
    ) -> Box<dyn PolicyAdapterStop> {
        self._cancellation.handle()
    }
    pub(in crate::live_session::policy_transport_worker) fn send_event(
        &mut self,
        kind: WmFileKind,
        body: &[u8],
    ) -> Result<(), String> {
        self.send_encoded(kind, |header| {
            encode_wm_file_record(header, body).map_err(|_| Errno::EINVAL)
        })
    }
}

struct Codec;
impl PolicyFileCodec for Codec {
    fn decode_candidate(&self, bytes: &[u8], _: u64) -> Result<DecodedFileCandidate, Errno> {
        let record =
            decode_wm_file_record(bytes, WmFileClass::Candidate).map_err(|_| Errno::EINVAL)?;
        if record.header.kind != WmFileKind::Configuration || !matches!(record.body.len(), 1 | 9) {
            return Err(Errno::EINVAL);
        }
        Ok(DecodedFileCandidate {
            event: PolicyAdapterEvent::Configuration {
                transaction: TransactionId::from_raw(if record.body.len() == 9 {
                    u64::from_le_bytes(record.body[1..].try_into().unwrap())
                } else {
                    700
                }),
                configuration: PolicyConfiguration {
                    action_lifecycles: Vec::new(),
                    connection_epoch: record.header.connection_epoch,
                    generation: 3,
                    actions: Vec::new(),
                    chrome: WmChromePolicy::default(),
                },
            },
            required_capabilities: u64::from(record.body[0]),
        })
    }
    fn submitted_body(&self, id: u64, _: WmFileKind) -> Result<Vec<u8>, Errno> {
        Ok(id.to_le_bytes().to_vec())
    }
}

pub(super) fn record(epoch: u64, kind: WmFileKind, id: u64, body: &[u8]) -> Vec<u8> {
    encode_wm_file_record(
        WmFileHeader {
            kind,
            connection_epoch: epoch,
            submission_id: id,
            sequence: 0,
        },
        body,
    )
    .unwrap()
}
fn owner(epoch: u64, qids: WmQids) -> WmFiles<Codec> {
    WmFiles::new(
        epoch,
        1,
        record(epoch, WmFileKind::Limits, 0, &[]),
        qids,
        Codec,
    )
    .unwrap()
}
pub(super) fn submit(epoch: u64, id: u64, size: usize) -> Vec<u8> {
    let mut bytes = epoch.to_le_bytes().to_vec();
    bytes.extend(id.to_le_bytes());
    bytes.extend((size as u32).to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes
}

// Obtain a real permit from the driver's first wait site. The fixture refuses
// its scripted peer after extracting the permit; it adds no permit constructor.
pub(super) fn configuration_permit() -> PolicyReceivePermit {
    struct Capture(Option<PolicyReceivePermit>);
    impl PolicyAdapter for Capture {
        fn admit(
            &mut self,
            _: crate::live_session::policy_transport_worker::driver::PolicyAdmissionPermit,
            _: u64,
            _: Option<PolicyProfileAdmission>,
        ) -> Result<(), String> {
            Ok(())
        }
        fn selected_capabilities(&self) -> u64 {
            1
        }
        fn receive_within(
            &mut self,
            permit: PolicyReceivePermit,
            _: Duration,
        ) -> Result<PolicyAdapterEvent, String> {
            self.0 = Some(permit);
            Err("fixture ends after driver-issued permit".into())
        }
        fn try_receive(
            &mut self,
            _: PolicyReceivePermit,
        ) -> Result<Option<PolicyAdapterEvent>, String> {
            unreachable!()
        }
        fn send(&mut self, _: &PolicyTransportCommand) -> Result<(), String> {
            unreachable!()
        }
        fn disconnect(&mut self) {}
    }
    let mut capture = Capture(None);
    let (_commands, receive) = sync_channel(1);
    let (events, _audit) = sync_channel::<PolicyTransportEvent>(2);
    assert!(
        super::super::driver::run_policy_transport(&mut capture, 9, None, &receive, &events)
            .is_err()
    );
    capture.0.unwrap()
}

#[test]
fn staging_retries_preserve_prefix_and_do_not_renew_expiry() {
    let mut staging = Staging::new(1, STAGING);
    let now = Instant::now();
    let bytes = record(9, WmFileKind::Configuration, 1, &[0]);
    staging.write(0, &bytes[..3], now).unwrap();
    assert_eq!(staging.write(2, &bytes[2..5], now), Err(Errno::EINVAL));
    assert_eq!(staging.bytes, bytes[..3]);
    assert_eq!(staging.write(4, &[], now), Err(Errno::EINVAL));
    staging
        .write(0, &bytes[..3], now + Duration::from_secs(11))
        .unwrap();
    staging
        .write(3, &bytes[3..], now + Duration::from_secs(11))
        .unwrap();
    assert!(staging.expired(now + Duration::from_secs(12)));
    assert_eq!(
        staging.write(bytes.len() as u64, &[], now + Duration::from_secs(12)),
        Err(Errno::ESTALE)
    );
}

#[test]
fn complete_submit_requires_permit_and_duplicate_does_not_spend_the_next_one() {
    let mut files = owner(9, WmQids::new());
    let mut handle = files.open(&Node::Transaction, OpenFlags(2)).unwrap();
    let bytes = record(9, WmFileKind::Configuration, 5, &[1]);
    files
        .write(&Node::Transaction, &mut handle, 0, &bytes)
        .unwrap();
    let request = submit(9, 5, bytes.len());
    assert_eq!(
        files.write(&Node::Submit, &mut Handle::Plain, 0, &request),
        Err(Errno::EAGAIN)
    );
    assert!(files.take_delivery().is_none());
    files.offer(configuration_permit()).unwrap();
    files
        .write(&Node::Submit, &mut Handle::Plain, 0, &request)
        .unwrap();
    let Some(PolicyAdapterEvent::Configuration { transaction, .. }) = files.take_delivery() else {
        panic!("one complete value")
    };
    assert_eq!(transaction, TransactionId::from_raw(700));
    files.offer(configuration_permit()).unwrap();
    files
        .write(&Node::Submit, &mut Handle::Plain, 0, &request)
        .unwrap();
    assert!(files.take_delivery().is_none());
    // Transport ACK releases retained bytes, not the next permit or a domain outcome.
    let ack = [9u64.to_le_bytes(), 1u64.to_le_bytes()].concat();
    files
        .write(&Node::Ack, &mut Handle::Plain, 0, &ack)
        .unwrap();
    assert_eq!(
        files.write(&Node::Submit, &mut Handle::Plain, 0, &request),
        Err(EALREADY)
    );
    let mut next = files.open(&Node::Transaction, OpenFlags(2)).unwrap();
    let bytes = record(
        9,
        WmFileKind::Configuration,
        6,
        &[vec![1], 701u64.to_le_bytes().to_vec()].concat(),
    );
    files
        .write(&Node::Transaction, &mut next, 0, &bytes)
        .unwrap();
    files
        .write(
            &Node::Submit,
            &mut Handle::Plain,
            0,
            &submit(9, 6, bytes.len()),
        )
        .unwrap();
    assert!(matches!(
        files.take_delivery(),
        Some(PolicyAdapterEvent::Configuration { .. })
    ));
}

#[test]
fn unnegotiated_extension_is_refused_before_driver_delivery() {
    let mut files = owner(9, WmQids::new());
    files.offer(configuration_permit()).unwrap();
    let mut handle = files.open(&Node::Transaction, OpenFlags(2)).unwrap();
    let bytes = record(9, WmFileKind::Configuration, 1, &[2]);
    files
        .write(&Node::Transaction, &mut handle, 0, &bytes)
        .unwrap();
    assert_eq!(
        files.write(
            &Node::Submit,
            &mut Handle::Plain,
            0,
            &submit(9, 1, bytes.len())
        ),
        Err(Errno::EACCES)
    );
    assert!(files.take_delivery().is_none());
    assert_eq!(
        files.read(&Node::Transaction, &mut handle, 0, 100).unwrap(),
        ReadOutcome::Ready(bytes)
    );
}

#[test]
fn journal_capacity_ack_and_reread_preserve_whole_records() {
    let mut journal = Journal::new(9);
    for _ in 0..64 {
        journal.append(WmFileKind::Submitted, &[0; 8]).unwrap();
    }
    let old = journal.read(0, 100).unwrap();
    assert_eq!(journal.read(0, 100).unwrap(), old);
    assert_eq!(
        journal.append(WmFileKind::Submitted, &[0; 8]),
        Err(Errno::EAGAIN)
    );
    assert_eq!(
        journal.ack(WmFileAck {
            connection_epoch: 8,
            sequence: 1
        }),
        Err(Errno::ESTALE)
    );
    assert_eq!(
        journal.ack(WmFileAck {
            connection_epoch: 9,
            sequence: 65
        }),
        Err(Errno::EINVAL)
    );
    journal
        .ack(WmFileAck {
            connection_epoch: 9,
            sequence: 1,
        })
        .unwrap();
    journal
        .ack(WmFileAck {
            connection_epoch: 9,
            sequence: 1,
        })
        .unwrap();
    assert_eq!(journal.read(0, 1), Err(Errno::ESTALE));
    assert_eq!(journal.append(WmFileKind::Submitted, &[0; 8]), Ok(65));
    assert_eq!(
        journal.read(journal.size(), 1).unwrap(),
        ReadOutcome::Pending
    );
    assert_eq!(journal.read(journal.size() + 1, 1), Err(Errno::EINVAL));
}

#[test]
fn snapshots_pin_metadata_and_qids_continue_across_epochs() {
    let qids = WmQids::new();
    let mut first = owner(9, qids.clone());
    first
        .publish_snapshot(record(9, WmFileKind::Snapshot, 0, &[1]))
        .unwrap();
    let mut pinned = first.open(&Node::Snapshot, OpenFlags(0)).unwrap();
    let old = first.describe(&Node::Snapshot, Some(&pinned));
    first
        .publish_snapshot(record(9, WmFileKind::Snapshot, 0, &[2; 40]))
        .unwrap();
    assert_eq!(first.describe(&Node::Snapshot, Some(&pinned)), old);
    assert!(matches!(
        first.open(&Node::Snapshot, OpenFlags(0)),
        Err(EBUSY)
    ));
    assert_eq!(
        first.read(&Node::Snapshot, &mut pinned, 32, 100).unwrap(),
        ReadOutcome::Ready(vec![1])
    );
    first.release(Node::Snapshot, Some(pinned));
    let current = first.open(&Node::Snapshot, OpenFlags(0)).unwrap();
    assert_ne!(
        first.describe(&Node::Snapshot, Some(&current)).qid_path,
        old.qid_path
    );
    let second = owner(10, qids);
    assert!(
        second.describe(&Node::Root, None).qid_path
            > first.describe(&Node::Snapshot, Some(&current)).qid_path
    );
    let exhausted = WmQids(Arc::new(Mutex::new(u64::MAX - 3)));
    assert!(matches!(
        WmFiles::new(
            11,
            1,
            record(11, WmFileKind::Limits, 0, &[]),
            exhausted.clone(),
            Codec
        ),
        Err(Errno::ENOSPC)
    ));
    assert_eq!(*exhausted.0.lock().unwrap(), u64::MAX - 3);
}

// Minimal independently framed client for the actual adopted-stream reactor.
// It does not reuse the server codec or infer semantic outcomes from Rwrite.
fn rpc(stream: &mut UnixStream, kind: u8, tag: u16, body: &[u8]) -> (u8, Vec<u8>) {
    use std::io::{Read, Write};
    let mut request = ((7 + body.len()) as u32).to_le_bytes().to_vec();
    request.push(kind);
    request.extend(tag.to_le_bytes());
    request.extend(body);
    stream.write_all(&request).unwrap();
    let mut header = [0; 7];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(u16::from_le_bytes(header[5..].try_into().unwrap()), tag);
    let size = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((7..=65536).contains(&size));
    let mut body = vec![0; size - 7];
    stream.read_exact(&mut body).unwrap();
    (header[4], body)
}

#[test]
fn real_reactor_services_ack_to_release_a_blocked_whole_event_send() {
    let mut files = owner(9, WmQids::new());
    for _ in 0..64 {
        files.append_event(WmFileKind::Submitted, &[0; 8]).unwrap();
    }
    let (server, mut client) = UnixStream::pair().unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    client
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut reactor = NinePReactor::adopt(server, files).unwrap();
    let thread = std::thread::spawn(move || {
        reactor.send_event(WmFileKind::Submitted, &[99; 8]).unwrap();
        reactor
    });
    let mut version = 65536u32.to_le_bytes().to_vec();
    version.extend(8u16.to_le_bytes());
    version.extend(b"9P2000.L");
    assert_eq!(rpc(&mut client, 100, u16::MAX, &version).0, 101);
    let mut attach = 1u32.to_le_bytes().to_vec();
    attach.extend(u32::MAX.to_le_bytes());
    attach.extend([0; 4]); // empty uname/aname; neither is authority
    attach.extend(u32::MAX.to_le_bytes());
    assert_eq!(rpc(&mut client, 104, 1, &attach).0, 105);
    let mut walk = 1u32.to_le_bytes().to_vec();
    walk.extend(2u32.to_le_bytes());
    walk.extend(1u16.to_le_bytes());
    walk.extend(3u16.to_le_bytes());
    walk.extend(b"ack");
    assert_eq!(rpc(&mut client, 110, 2, &walk).0, 111);
    let open = [2u32.to_le_bytes(), 1u32.to_le_bytes()].concat();
    assert_eq!(rpc(&mut client, 12, 3, &open).0, 13);
    let mut write = 2u32.to_le_bytes().to_vec();
    write.extend(0u64.to_le_bytes());
    write.extend(16u32.to_le_bytes());
    write.extend(9u64.to_le_bytes());
    write.extend(1u64.to_le_bytes());
    assert_eq!(
        rpc(&mut client, 118, 4, &write),
        (119, 16u32.to_le_bytes().to_vec())
    );
    let mut reactor = thread.join().unwrap();
    assert!(reactor.owner_mut().take_delivery().is_none());
    // ACK released one transport record; the next send occupies it again.
    assert_eq!(
        reactor.owner_mut().append_event(WmFileKind::Submitted, &[]),
        Err(Errno::EAGAIN)
    );
}

#[test]
fn stop_wakes_actual_reactor_waiting_for_ack_credit() {
    let mut files = owner(9, WmQids::new());
    for _ in 0..64 {
        files.append_event(WmFileKind::Submitted, &[]).unwrap();
    }
    let (server, _client) = UnixStream::pair().unwrap();
    let mut reactor = NinePReactor::adopt(server, files).unwrap();
    let stop = reactor.stop_handle();
    let (began, waiting) = sync_channel(1);
    let (done, ended) = sync_channel(1);
    let thread = std::thread::spawn(move || {
        began.send(()).unwrap();
        done.send(reactor.send_event(WmFileKind::Submitted, &[]))
            .unwrap();
    });
    waiting.recv_timeout(Duration::from_secs(2)).unwrap();
    stop.stop();
    assert!(ended.recv_timeout(Duration::from_secs(1)).unwrap().is_err());
    thread.join().unwrap();
}

#[test]
fn stop_answers_a_waiting_events_read_estale_before_closing() {
    use std::io::{Read, Write};
    let (server, mut client) = UnixStream::pair().unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut reactor = NinePReactor::adopt(server, owner(9, WmQids::new())).unwrap();
    let stop = reactor.stop_handle();
    let thread = std::thread::spawn(move || {
        loop {
            match reactor.receive(configuration_permit(), Duration::from_millis(50)) {
                Ok(_) => {}
                Err(_) => return,
            }
        }
    });
    let mut version = 65536u32.to_le_bytes().to_vec();
    version.extend(8u16.to_le_bytes());
    version.extend(b"9P2000.L");
    assert_eq!(rpc(&mut client, 100, u16::MAX, &version).0, 101);
    let mut attach = 1u32.to_le_bytes().to_vec();
    attach.extend(u32::MAX.to_le_bytes());
    attach.extend([0; 4]);
    attach.extend(u32::MAX.to_le_bytes());
    assert_eq!(rpc(&mut client, 104, 1, &attach).0, 105);
    let walk = |fid: u32, newfid: u32, name: &[u8]| {
        let mut walk = fid.to_le_bytes().to_vec();
        walk.extend(newfid.to_le_bytes());
        walk.extend(1u16.to_le_bytes());
        walk.extend((name.len() as u16).to_le_bytes());
        walk.extend(name);
        walk
    };
    assert_eq!(rpc(&mut client, 110, 2, &walk(1, 2, b"events")).0, 111);
    let open = [2u32.to_le_bytes(), 0u32.to_le_bytes()].concat();
    assert_eq!(rpc(&mut client, 12, 3, &open).0, 13);
    // An empty journal: a read at offset 0 waits for the next event.
    let mut read = 2u32.to_le_bytes().to_vec();
    read.extend(0u64.to_le_bytes());
    read.extend(64u32.to_le_bytes());
    let mut frame = ((7 + read.len()) as u32).to_le_bytes().to_vec();
    frame.push(116);
    frame.extend(9u16.to_le_bytes());
    frame.extend(&read);
    client.write_all(&frame).unwrap();
    // Requests are served in order: once this walk answers, the read waits.
    assert_eq!(rpc(&mut client, 110, 4, &walk(1, 3, b"ack")).0, 111);
    stop.stop();
    let mut header = [0; 7];
    client.read_exact(&mut header).unwrap();
    assert_eq!(header[4], 7, "the waiting read is answered, not dropped");
    assert_eq!(u16::from_le_bytes([header[5], header[6]]), 9);
    let mut errno = [0; 4];
    client.read_exact(&mut errno).unwrap();
    assert_eq!(u32::from_le_bytes(errno), 116, "ESTALE");
    thread.join().unwrap();
    let mut rest = Vec::new();
    assert_eq!(
        client.read_to_end(&mut rest).unwrap(),
        0,
        "then the socket closes"
    );
}

struct ArrayCodec;
impl PolicyFileCodec for ArrayCodec {
    fn decode_candidate(&self, bytes: &[u8], selected: u64) -> Result<DecodedFileCandidate, Errno> {
        let value = decode_wm_file_configuration(bytes, selected).map_err(|e| match e {
            WmFilePayloadError::Capabilities { .. } => Errno::EACCES,
            _ => Errno::EINVAL,
        })?;
        Ok(DecodedFileCandidate {
            required_capabilities: 0,
            event: PolicyAdapterEvent::Configuration {
                transaction: value.transaction,
                configuration: value.configuration,
            },
        })
    }
    // Submitted scalar encoding is deliberately still a fixture until the
    // separately owned scalar schema lands. Configuration uses the real codec.
    fn submitted_body(&self, id: u64, _: WmFileKind) -> Result<Vec<u8>, Errno> {
        Ok(id.to_le_bytes().to_vec())
    }
}

#[test]
fn real_array_decoder_refuses_unnegotiated_chrome_before_semantic_delivery() {
    use sophia_protocol::SOPHIA_WM_CAPABILITY_CONFIGURATION;
    let mut files = WmFiles::new(
        9,
        SOPHIA_WM_CAPABILITY_CONFIGURATION,
        record(9, WmFileKind::Limits, 0, &[]),
        WmQids::new(),
        ArrayCodec,
    )
    .unwrap();
    files.offer(configuration_permit()).unwrap();
    let value = WmFileConfiguration {
        transaction: TransactionId::from_raw(700),
        configuration: PolicyConfiguration {
            action_lifecycles: Vec::new(),
            connection_epoch: 9,
            generation: 3,
            actions: Vec::new(),
            chrome: WmChromePolicy::default(),
        },
    };
    let bytes = encode_wm_file_configuration(
        WmFileHeader {
            kind: WmFileKind::Configuration,
            connection_epoch: 9,
            submission_id: 5,
            sequence: 0,
        },
        &value,
        u64::MAX,
    )
    .unwrap();
    let mut handle = files.open(&Node::Transaction, OpenFlags(2)).unwrap();
    files
        .write(&Node::Transaction, &mut handle, 0, &bytes)
        .unwrap();
    assert_eq!(
        files.write(
            &Node::Submit,
            &mut Handle::Plain,
            0,
            &submit(9, 5, bytes.len())
        ),
        Err(Errno::EACCES)
    );
    assert!(files.take_delivery().is_none());
    // Abandoning refused bytes leaves the same permit usable for an admitted candidate.
    files.release(Node::Transaction, Some(handle));
    let mut value = value;
    value.configuration.chrome.focus_ring.enabled = false;
    value.configuration.chrome.focus_ring.width = 0;
    value.configuration.chrome.frame.enabled = false;
    value.configuration.chrome.frame.width = 0;
    let bytes = encode_wm_file_configuration(
        WmFileHeader {
            kind: WmFileKind::Configuration,
            connection_epoch: 9,
            submission_id: 6,
            sequence: 0,
        },
        &value,
        SOPHIA_WM_CAPABILITY_CONFIGURATION,
    )
    .unwrap();
    let mut handle = files.open(&Node::Transaction, OpenFlags(2)).unwrap();
    files
        .write(&Node::Transaction, &mut handle, 0, &bytes)
        .unwrap();
    files
        .write(
            &Node::Submit,
            &mut Handle::Plain,
            0,
            &submit(9, 6, bytes.len()),
        )
        .unwrap();
    let Some(PolicyAdapterEvent::Configuration {
        transaction,
        configuration,
    }) = files.take_delivery()
    else {
        panic!("configuration")
    };
    assert_eq!(transaction, value.transaction);
    assert_eq!(configuration, value.configuration);
}

#[test]
fn reactor_receive_timeout_withdraws_permit_without_delivering_fragments() {
    let (server, _client) = UnixStream::pair().unwrap();
    let mut reactor = NinePReactor::adopt(server, owner(9, WmQids::new())).unwrap();
    assert!(
        reactor
            .receive(configuration_permit(), Duration::ZERO)
            .unwrap()
            .is_none()
    );
    // A fresh driver permit can be offered after the poll returned. No second
    // phase owner or orphaned grant remains inside the export.
    reactor.owner_mut().offer(configuration_permit()).unwrap();
}

#[test]
fn no_permit_never_decodes_and_accepted_replay_never_decodes_again() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Counted(Arc<AtomicUsize>);
    impl PolicyFileCodec for Counted {
        fn decode_candidate(
            &self,
            bytes: &[u8],
            selected: u64,
        ) -> Result<DecodedFileCandidate, Errno> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Codec.decode_candidate(bytes, selected)
        }
        fn submitted_body(&self, id: u64, kind: WmFileKind) -> Result<Vec<u8>, Errno> {
            Codec.submitted_body(id, kind)
        }
    }
    let count = Arc::new(AtomicUsize::new(0));
    let mut files = WmFiles::new(
        9,
        1,
        record(9, WmFileKind::Limits, 0, &[]),
        WmQids::new(),
        Counted(count.clone()),
    )
    .unwrap();
    let mut handle = files.open(&Node::Transaction, OpenFlags(2)).unwrap();
    let bytes = record(9, WmFileKind::Configuration, 1, &[1]);
    files
        .write(&Node::Transaction, &mut handle, 0, &bytes)
        .unwrap();
    let submit = submit(9, 1, bytes.len());
    assert_eq!(
        files.write(&Node::Submit, &mut Handle::Plain, 0, &submit),
        Err(Errno::EAGAIN)
    );
    assert_eq!(count.load(Ordering::SeqCst), 0);
    files.offer(configuration_permit()).unwrap();
    files
        .write(&Node::Submit, &mut Handle::Plain, 0, &submit)
        .unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 1);
    files
        .write(&Node::Submit, &mut Handle::Plain, 0, &submit)
        .unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[test]
fn transaction_open_metadata_names_each_staging_object_without_reusing_qids() {
    let mut files = owner(9, WmQids::new());
    let node = files.describe(&Node::Transaction, None);
    let first = files.open(&Node::Transaction, OpenFlags(2)).unwrap();
    let first_metadata = files.describe(&Node::Transaction, Some(&first));
    assert_ne!(node.qid_path, first_metadata.qid_path);
    files.release(Node::Transaction, Some(first));
    let second = files.open(&Node::Transaction, OpenFlags(2)).unwrap();
    assert_ne!(
        first_metadata.qid_path,
        files.describe(&Node::Transaction, Some(&second)).qid_path
    );
}

#[test]
fn actual_reactor_send_without_ack_has_a_bounded_deadline() {
    let mut files = owner(9, WmQids::new());
    for _ in 0..64 {
        files.append_event(WmFileKind::Submitted, &[]).unwrap();
    }
    let (server, _client) = UnixStream::pair().unwrap();
    let mut reactor = NinePReactor::adopt(server, files).unwrap();
    let started = Instant::now();
    let error = reactor.send_event(WmFileKind::Submitted, &[]).unwrap_err();
    assert!(error.contains("deadline"), "{error}");
    assert!(started.elapsed() >= SEND_DEADLINE);
    assert!(started.elapsed() < SEND_DEADLINE + Duration::from_secs(2));
}

/// One request through a core connection to the production owner, framed
/// from the specification; the reply's type and body.
fn exchange(
    connection: &mut sophia_9p::Connection<WmFiles<Codec>>,
    files: &mut WmFiles<Codec>,
    kind: u8,
    tag: u16,
    body: &[u8],
) -> (u8, Vec<u8>) {
    let mut frame = ((7 + body.len()) as u32).to_le_bytes().to_vec();
    frame.push(kind);
    frame.extend(tag.to_le_bytes());
    frame.extend(body);
    connection.receive(files, &frame).unwrap();
    let output = connection.output().to_vec();
    connection.sent(output.len());
    let size = u32::from_le_bytes(output[..4].try_into().unwrap()) as usize;
    assert_eq!(size, output.len(), "one reply");
    assert_eq!(u16::from_le_bytes([output[5], output[6]]), tag);
    (output[4], output[7..].to_vec())
}

/// One listed entry: qid type and path, next cookie, d_type and name.
type Listed = ((u8, u64), u64, u8, Vec<u8>);

/// Rreaddir count[4], then qid[13] offset[8] type[1] name[s] per entry.
fn dirents(body: &[u8]) -> Vec<Listed> {
    assert_eq!(
        u32::from_le_bytes(body[..4].try_into().unwrap()) as usize,
        body.len() - 4
    );
    let mut entries = Vec::new();
    let mut at = 4;
    while at < body.len() {
        let length = usize::from(u16::from_le_bytes([body[at + 22], body[at + 23]]));
        entries.push((
            (
                body[at],
                u64::from_le_bytes(body[at + 5..at + 13].try_into().unwrap()),
            ),
            u64::from_le_bytes(body[at + 13..at + 21].try_into().unwrap()),
            body[at + 21],
            body[at + 24..at + 24 + length].to_vec(),
        ));
        at += 24 + length;
    }
    entries
}

fn read_request(fid: u32, offset: u64, count: u32) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend(offset.to_le_bytes());
    body.extend(count.to_le_bytes());
    body
}

#[test]
fn status_pins_negotiation_and_retained_counts_without_consuming_events() {
    let limits = WmFileLimits {
        capability_ceiling: 3,
        profile_required: false,
    };
    let qids = WmQids::new();
    let mut files = WmFiles::awaiting_negotiation(9, limits, qids, Codec).unwrap();
    let node = Node::Status;
    let entry = files.describe(&node, None);
    assert_eq!((entry.permissions, entry.size), (0o400, 0));
    for mode in [1, 2, 0o1000, 0o2000] {
        assert!(matches!(
            files.open(&node, OpenFlags(mode)),
            Err(Errno::EACCES)
        ));
    }
    let mut before = files.open(&node, OpenFlags(0)).unwrap();
    assert_eq!(files.selected_capabilities(), None);
    files.bind_selected(0).unwrap();
    files.append_event(WmFileKind::Submitted, &[0; 8]).unwrap();
    let mut held = files.open(&node, OpenFlags(0)).unwrap();
    assert_eq!(files.describe(&Node::Events, None).size, 40);
    assert!(
        matches!(files.read(&Node::Events, &mut Handle::Plain, 0, 40), Ok(ReadOutcome::Ready(bytes)) if bytes.len() == 40)
    );
    let ack = [9u64.to_le_bytes(), 1u64.to_le_bytes()].concat();
    files
        .write(&Node::Ack, &mut Handle::Plain, 0, &ack)
        .unwrap();
    let mut after = files.open(&node, OpenFlags(0)).unwrap();
    let snapshot = files
        .publish_snapshot(record(9, WmFileKind::Snapshot, 0, &[1]))
        .unwrap();
    assert_ne!(entry.qid_path, snapshot);
    let scene = files.open(&Node::Snapshot, OpenFlags(0)).unwrap();
    for (handle, fields) in [
        (
            &mut before,
            "selected=none journal_records=0 journal_bytes=0",
        ),
        (&mut held, "selected=0 journal_records=1 journal_bytes=40"),
        (&mut after, "selected=0 journal_records=0 journal_bytes=0"),
    ] {
        let expected = format!("sophia-wm-status version=1 epoch=9 ceiling=3 {fields}\n");
        assert_eq!(
            files.describe(&node, Some(handle)).size,
            expected.len() as u64
        );
        for (i, bytes) in expected.as_bytes().chunks(5).enumerate() {
            assert_eq!(
                files.read(&node, handle, 5 * i as u64, 5),
                Ok(ReadOutcome::Ready(bytes.to_vec()))
            );
        }
        for offset in [expected.len() as u64, u64::MAX] {
            assert_eq!(
                files.read(&node, handle, offset, 1),
                Ok(ReadOutcome::Ready(vec![]))
            );
        }
    }
    files.release(Node::Snapshot, Some(scene));
    assert_eq!(files.describe(&Node::Events, None).size, 40);
    assert_eq!(
        files.read(&Node::Events, &mut Handle::Plain, 0, 1),
        Err(Errno::ESTALE)
    );
}

#[test]
fn root_lists_the_fixed_vocabulary_without_touching_role_state() {
    let qids = WmQids::new();
    let mut files = owner(9, qids.clone());
    files
        .publish_snapshot(record(9, WmFileKind::Snapshot, 0, &[1]))
        .unwrap();
    files.append_event(WmFileKind::Submitted, &[0; 8]).unwrap();
    let allocated = *qids.0.lock().unwrap();
    let events = files.describe(&Node::Events, None);
    let id = sophia_9p::ConnectionId(7);
    files.bind_connection(id);
    let mut connection = sophia_9p::Connection::new(id, None, Limits::default());

    let mut version = 8192u32.to_le_bytes().to_vec();
    version.extend(8u16.to_le_bytes());
    version.extend(b"9P2000.L");
    assert_eq!(
        exchange(&mut connection, &mut files, 100, u16::MAX, &version).0,
        101
    );
    let mut attach = 0u32.to_le_bytes().to_vec();
    attach.extend(u32::MAX.to_le_bytes());
    attach.extend([0; 4]);
    attach.extend(u32::MAX.to_le_bytes());
    assert_eq!(
        exchange(&mut connection, &mut files, 104, 1, &attach).0,
        105
    );
    let clone = [0u32.to_le_bytes(), 1u32.to_le_bytes()].concat();
    let mut walk = clone.clone();
    walk.extend(0u16.to_le_bytes());
    assert_eq!(exchange(&mut connection, &mut files, 110, 2, &walk).0, 111);
    let open = [1u32.to_le_bytes(), 0o200000u32.to_le_bytes()].concat();
    assert_eq!(exchange(&mut connection, &mut files, 12, 3, &open).0, 13);

    let (kind, body) = exchange(
        &mut connection,
        &mut files,
        40,
        4,
        &read_request(1, 0, 8192),
    );
    assert_eq!(kind, 41);
    let entries = dirents(&body);
    let nodes = [
        (&b"api"[..], Node::Api),
        (b"limits", Node::Limits),
        (b"snapshot", Node::Snapshot),
        (b"events", Node::Events),
        (b"transaction", Node::Transaction),
        (b"submit", Node::Submit),
        (b"ack", Node::Ack),
        (b"status", Node::Status),
    ];
    assert_eq!(entries.len(), nodes.len());
    for ((offset, (name, node)), (qid, next, dtype, listed)) in (1..).zip(nodes).zip(&entries) {
        let entry = files.describe(&node, None);
        assert_eq!(listed, name);
        assert_eq!(*qid, (0, entry.qid_path), "{name:?} as a walk reports it");
        assert_eq!(*next, offset);
        assert_eq!(*dtype, 8, "a regular file");
    }
    let (_, rest) = exchange(
        &mut connection,
        &mut files,
        40,
        5,
        &read_request(1, 5, 8192),
    );
    let rest: Vec<_> = dirents(&rest).into_iter().map(|entry| entry.3).collect();
    assert_eq!(
        rest,
        [b"submit".to_vec(), b"ack".to_vec(), b"status".to_vec()]
    );
    let (_, end) = exchange(
        &mut connection,
        &mut files,
        40,
        6,
        &read_request(1, 8, 8192),
    );
    assert!(dirents(&end).is_empty());

    // Listing opened, pinned, allocated and consumed nothing.
    assert_eq!(*qids.0.lock().unwrap(), allocated);
    assert_eq!(files.describe(&Node::Events, None), events);
    let pinned = files.open(&Node::Snapshot, OpenFlags(0)).unwrap();
    files.release(Node::Snapshot, Some(pinned));
    assert!(matches!(
        files.readdir(&Node::Api, &mut Handle::Plain, 0, 8),
        Err(Errno::ENOTDIR)
    ));

    let mut walk = [0u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
    walk.extend(b"\x01\x00\x06\x00status");
    assert_eq!(exchange(&mut connection, &mut files, 110, 7, &walk).0, 111);
    let open = [2u32.to_le_bytes(), 0u32.to_le_bytes()].concat();
    assert_eq!(exchange(&mut connection, &mut files, 12, 8, &open).0, 13);
    files.revoke();
    let (kind, errno) = exchange(
        &mut connection,
        &mut files,
        116,
        9,
        &read_request(2, 0, 160),
    );
    assert_eq!((kind, errno), (7, 116u32.to_le_bytes().to_vec()));
    let (kind, errno) = exchange(
        &mut connection,
        &mut files,
        40,
        10,
        &read_request(1, 0, 8192),
    );
    assert_eq!((kind, errno), (7, 116u32.to_le_bytes().to_vec()));
}
