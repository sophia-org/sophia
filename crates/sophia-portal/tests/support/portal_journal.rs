//! Exercise the production requester wire across journal and upload boundaries.
use super::*;
use crate::execution_fence::PortalExecutionFence;
use crate::file_service::{SessionPortalFileService, tests::fixture::Observer};
use crate::files::PortalFileAuthority;
use rustix::event::{PollFd, PollFlags, poll};
use sophia_protocol::{
    NamespaceCapabilities, NamespaceContext, NamespaceId, NamespaceProfile, PortalDecision,
    PortalTransfer, PortalTransferId, PortalTransferKind,
};
use sophia_runtime::local_transport::Pool;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

const BINARY: &str = "application/octet-stream";
struct Owner {
    handler: Box<dyn crate::handlers::PortalPayloadHandler>,
    pool: Option<Pool>,
    streaming: bool,
    facts: Arc<Facts>,
}

struct Facts {
    clock: AtomicU64,
    generation: AtomicU64,
    allowed: AtomicBool,
    fence: PortalExecutionFence,
}

impl PortalFileAuthority for Owner {
    fn payload_handler(&self) -> &dyn crate::handlers::PortalPayloadHandler {
        self.handler.as_ref()
    }
    fn clipboard_streaming(&self) -> bool {
        self.streaming
    }
    fn delivery_fence(&self) -> Option<&PortalExecutionFence> {
        Some(&self.facts.fence)
    }
    fn transport_pool(&self) -> Option<&Pool> {
        self.pool.as_ref()
    }
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        NamespaceContext::new(id, NamespaceProfile::Confined, NamespaceCapabilities::ALL)
    }
    fn source_generation(&self, _: &PortalRequest) -> Option<u64> {
        Some(self.facts.generation.load(Ordering::Acquire))
    }
    fn now_msec(&self) -> u64 {
        self.facts.clock.load(Ordering::Acquire)
    }
    fn revision(&self) -> u64 {
        self.facts.fence.revision()
    }
    fn live(&self) -> bool {
        self.now_msec() < 200 && self.facts.fence.live()
    }
    fn allow(&self, _: &PortalRequest) -> bool {
        self.facts.allowed.load(Ordering::Acquire)
    }
}

fn request(id: u64) -> PortalRequest {
    PortalRequest {
        transfer: PortalTransfer {
            transfer: PortalTransferId::from_raw(id),
            source_namespace: NamespaceId::from_raw(1),
            target_namespace: NamespaceId::from_raw(2),
            kind: PortalTransferKind::Clipboard,
            mime_type: Some("UTF8_STRING".into()),
            byte_size: 0,
            decision: PortalDecision::Pending,
            generation: 1,
        },
        deadline_msec: id * 100,
    }
}

// Keep the transaction open across EAGAIN so the retry uses the identical
// bytes, transfer ID and submission ID. The normal client eagerly ACKs.
fn stage(c: &mut PortalFileClient, id: u64) -> (Fid, [u8; PORTAL_FILE_SUBMIT_BYTES]) {
    let request = PortalFileCandidate::TransferRequest(request(id));
    let bytes = encode_portal_file_candidate(c.epoch, id + 1, &request).unwrap();
    let tx = c.open(&[b"transaction"], 2).unwrap();
    c.write(tx, 0, &bytes).unwrap();
    let control = encode_portal_file_submit(PortalFileSubmit {
        connection_epoch: c.epoch,
        submission_id: id + 1,
        candidate_bytes: bytes.len() as u32,
    })
    .unwrap();
    (tx, control)
}

fn connect(
    rings: bool,
    limits: PortalFileLimits,
) -> (SessionPortalFileService, PortalFileClient, Arc<Facts>) {
    connect_revision(rings, limits, PortalFileRevision::V1)
}

fn connect_revision(
    rings: bool,
    limits: PortalFileLimits,
    revision: PortalFileRevision,
) -> (SessionPortalFileService, PortalFileClient, Arc<Facts>) {
    let facts = Arc::new(Facts {
        clock: AtomicU64::new(1),
        generation: AtomicU64::new(1),
        allowed: AtomicBool::new(true),
        fence: PortalExecutionFence::default(),
    });
    let owner = Owner {
        handler: Box::new(crate::handlers::ClipboardPayloadHandler),
        pool: rings.then(Pool::default),
        streaming: revision == PortalFileRevision::ClipboardV2,
        facts: facts.clone(),
    };
    let service = SessionPortalFileService::spawn(owner, limits, |_| panic!("no upload")).unwrap();
    let c = service
        .connect(NamespaceId::from_raw(1), NamespaceId::from_raw(2), 1)
        .unwrap()
        .into_revision(Duration::from_secs(3), revision)
        .unwrap();
    assert_eq!(c.uses_local_ring(), rings);
    (service, c, facts)
}

fn ack(c: &mut PortalFileClient, fid: Fid, sequence: u64) {
    let bytes = encode_portal_file_ack(PortalFileAck {
        connection_epoch: c.epoch,
        sequence,
    })
    .unwrap();
    c.write(fid, 0, &bytes).unwrap();
}

fn pressure(rings: bool, records: bool, arm_first: bool) {
    let observer = Observer::install();
    let mut limits = PortalFileLimits::defaults(1);
    if records {
        limits.journal_records = 4;
    } else {
        limits.journal_bytes = 280;
    }
    let (_service, mut c, facts) = connect(rings, limits);
    let submit = c.open(&[b"submit"], 1).unwrap();
    let (tx, first) = stage(&mut c, 1);
    c.write(submit, 0, &first).unwrap();
    c.close(tx).unwrap();

    // Retain Decision but ACK Submitted. The second transfer would use the
    // credit reserved for the first transfer's terminal outcome.
    let tag = c.pipeline.read(c.journal, c.offset, 512).unwrap();
    let Reply::Read(bytes) = c.reply(tag).unwrap() else {
        panic!("missing decision")
    };
    c.offset += bytes.len() as u64;
    let size = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    let (receipt, event) = decode_portal_file_event(&bytes[..size], c.epoch).unwrap();
    assert_eq!(receipt.sequence, c.sequence + 1);
    assert!(matches!(event, PortalFileEvent::Submitted(_)));
    let (decision, event) = decode_portal_file_event(&bytes[size..], c.epoch).unwrap();
    assert_eq!(decision.sequence, receipt.sequence + 1);
    assert!(
        matches!(event, PortalFileEvent::Decision(p) if matches!(p.decision, PortalBrokerResponseDecision::Allowed(_)))
    );
    c.sequence = decision.sequence;
    let writer = c.open(&[b"ack"], 1).unwrap();
    ack(&mut c, writer, receipt.sequence);
    let (tx, second) = stage(&mut c, 2);
    assert!(matches!(
        c.write(submit, 0, &second),
        Err(PortalFileClientError::Remote(Errno::EAGAIN))
    ));

    // An unrelated round trip proves that the server has received the
    // journal read. No further request can wake it before the expiry.
    let pending = c.pipeline.read(c.journal, c.offset, 512).unwrap();
    c.close(writer).unwrap();
    assert_eq!(c.pipeline.outstanding(), 1);
    let pause = observer.pause("portal-files");
    let bound = Duration::from_secs(1);
    pause.entered.recv_timeout(bound).unwrap();
    if arm_first {
        assert!(!c.pipeline.io_interest().unwrap().immediate);
        let mut fds = [PollFd::new(&c.pipeline, PollFlags::IN)];
        assert_eq!(
            poll(&mut fds, Some(&Duration::ZERO.try_into().unwrap())).unwrap(),
            0
        );
        facts.clock.store(100, Ordering::Release);
        pause.finish(true);
        assert_eq!(poll(&mut fds, Some(&bound.try_into().unwrap())).unwrap(), 1);
        assert!(fds[0].revents().contains(PollFlags::IN));
    } else {
        facts.clock.store(100, Ordering::Release);
        // Let the worker publish the outcome before the first interest check.
        let gate = observer.pause("portal-files");
        pause.finish(true);
        gate.entered.recv_timeout(bound).unwrap();
        if rings {
            assert!(c.pipeline.io_interest().unwrap().immediate);
        } else {
            let mut fds = [PollFd::new(&c.pipeline, PollFlags::IN)];
            assert_eq!(
                poll(&mut fds, Some(&Duration::ZERO.try_into().unwrap())).unwrap(),
                1
            );
        }
        gate.finish(true);
    }
    let Reply::Read(bytes) = c.reply(pending).unwrap() else {
        panic!("missing terminal outcome")
    };
    let (end, event) = decode_portal_file_event(&bytes, c.epoch).unwrap();
    assert_eq!(end.sequence, c.sequence + 1);
    assert!(matches!(event, PortalFileEvent::TransferOutcome(outcome)
        if outcome.transfer.raw() == 1 && outcome.state == PortalGrantState::Expired));
    c.offset += bytes.len() as u64;
    c.sequence = end.sequence;
    let writer = c.open(&[b"ack"], 1).unwrap();
    ack(&mut c, writer, end.sequence);
    c.close(writer).unwrap();
    c.write(submit, 0, &second).unwrap();
    c.close(tx).unwrap();
    assert!(matches!(c.event().unwrap(), PortalFileEvent::Submitted(s) if s.submission_id == 3));
    assert!(matches!(c.event().unwrap(), PortalFileEvent::Decision(p)
        if p.transfer.raw() == 2 && matches!(p.decision, PortalBrokerResponseDecision::Allowed(_))));
}

#[test]
fn revocation_ends_an_empty_journal_read_without_another_request() {
    for rings in [false, true] {
        let (_service, mut c, facts) = connect(rings, PortalFileLimits::defaults(1));
        let writer = c.open(&[b"ack"], 1).unwrap();
        let pending = c.pipeline.read(c.journal, c.offset, 512).unwrap();
        c.close(writer).unwrap();
        assert_eq!(c.pipeline.outstanding(), 1);
        facts.clock.store(200, Ordering::Release);
        match c.reply(pending) {
            Err(PortalFileClientError::Remote(Errno::ESTALE)) => {}
            // Ring progress can retire the connection on the same liveness check.
            Err(PortalFileClientError::Transport(PipelineError::Io(
                std::io::ErrorKind::UnexpectedEof,
            ))) if rings => {}
            other => panic!(
                "pending read survived revocation or failed unexpectedly (rings={rings}): {other:?}"
            ),
        }
    }
}

#[test]
fn final_ack_preserves_explicit_refusal_before_transport_selection() {
    for offer_rings in [false, true] {
        let (service, first, _) = connect(offer_rings, PortalFileLimits::defaults(1));
        drop(first);
        let connection = service
            .connect(NamespaceId::from_raw(1), NamespaceId::from_raw(2), 1)
            .unwrap();
        let mut c =
            PortalFileClient::attach(connection.stream, connection.epoch, Duration::from_secs(2))
                .unwrap();
        c.submit(PortalFileCandidate::Negotiate(PortalNegotiate {
            minimum_revision: 2,
            maximum_revision: 2,
        }))
        .unwrap();
        assert_eq!(c.event().unwrap(), PortalFileEvent::Refused);
    }
}

#[test]
fn upload_chunk_fits_the_message_the_writer_and_one_credit() {
    assert_eq!(upload_chunk_bytes(512, 0), 489);
    assert_eq!(upload_chunk_bytes(512, 490), 489);
    assert_eq!(upload_chunk_bytes(65_536, 127), 127);
    assert_eq!(upload_chunk_bytes(65_536, 0), 16_384);
}

#[test]
fn interrupted_upload_retires_the_writer_and_releases_the_only_slot() {
    for rings in [false, true] {
        for revision in [PortalFileRevision::V1, PortalFileRevision::ClipboardV2] {
            for cause in ["lock", "expiry", "disconnect", "replacement", "policy"] {
                let (service, mut c, facts) =
                    connect_revision(rings, PortalFileLimits::defaults(1), revision);
                let begin = |c: &mut PortalFileClient, mut request: PortalRequest| {
                    request.transfer.generation = facts.generation.load(Ordering::Acquire);
                    let transfer = request.transfer.transfer;
                    assert!(matches!(
                        c.request(request).unwrap(),
                        PortalBrokerResponseDecision::Allowed(_)
                    ));
                    c.submit(PortalFileCandidate::PayloadBegin(PortalPayloadBegin {
                        transfer,
                        total_bytes: revision.payload_limit(),
                    }))
                    .unwrap();
                    let (writer, iounit) = c.open_with_iounit(&[b"upload", b"0"], 1).unwrap();
                    assert_eq!(upload_chunk_bytes(c.pipeline.msize(), iounit), 16_384);
                    c.write(writer, 0, &[1; 16_384]).unwrap();
                    writer
                };
                let writer = begin(&mut c, request(1));
                match cause {
                    "lock" => {
                        facts.fence.block();
                        facts.fence.unblock();
                    }
                    "expiry" => facts.clock.store(100, Ordering::Release),
                    "replacement" => facts.generation.store(2, Ordering::Release),
                    "policy" => facts.allowed.store(false, Ordering::Release),
                    "disconnect" => {}
                    _ => unreachable!(),
                }
                if cause != "disconnect" {
                    match c.write(writer, 16_384, b"x") {
                        Err(PortalFileClientError::Remote(Errno::ESTALE)) => {}
                        Err(PortalFileClientError::Transport(PipelineError::Io(
                            std::io::ErrorKind::UnexpectedEof,
                        ))) if rings && cause == "lock" => {}
                        result => panic!("{cause} rings={rings}: {result:?}"),
                    }
                    if cause != "lock" {
                        let state = if cause == "expiry" {
                            PortalGrantState::Expired
                        } else {
                            PortalGrantState::Revoked
                        };
                        assert_eq!(
                            c.event().unwrap(),
                            PortalFileEvent::TransferOutcome(PortalTransferOutcome {
                                transfer: PortalTransferId::from_raw(1),
                                state,
                            })
                        );
                    }
                }
                drop(c);
                facts.allowed.store(true, Ordering::Release);
                let mut next = service
                    .connect(
                        NamespaceId::from_raw(1),
                        NamespaceId::from_raw(2),
                        facts.fence.revision(),
                    )
                    .unwrap()
                    .into_revision(Duration::from_secs(3), revision)
                    .unwrap();
                assert_eq!(next.epoch, 2);
                assert_eq!(next.uses_local_ring(), rings);
                begin(&mut next, request(2));
            }
        }
    }
}

#[test]
fn reserved_outcome_wakes_a_pending_reader_and_credit_allows_retry() {
    for rings in [true, false] {
        for records in [false, true] {
            for arm_first in [true, false] {
                pressure(rings, records, arm_first);
            }
        }
    }
}

#[test]
fn clipboard_stream_trial() {
    use PortalFileRevision::{ClipboardV2, V1};
    for rings in [false, true] {
        for streaming in [false, true] {
            let facts = Arc::new(Facts {
                clock: AtomicU64::new(1),
                generation: AtomicU64::new(1),
                allowed: AtomicBool::new(true),
                fence: PortalExecutionFence::default(),
            });
            let owner = Owner {
                handler: Box::new(crate::handlers::OfferedPayloadHandler {
                    kind: PortalTransferKind::Clipboard,
                    lookup: |_: &PortalRequest| {
                        Some(Arc::<[String]>::from(["text/plain".into(), BINARY.into()]))
                    },
                }),
                pool: rings.then(Pool::default),
                streaming,
                facts: facts.clone(),
            };
            let (tx, rx) = std::sync::mpsc::channel();
            let service = SessionPortalFileService::spawn(
                owner,
                PortalFileLimits::defaults(1),
                move |work| {
                    assert_eq!(
                        work.offered_types.as_deref().unwrap(),
                        ["text/plain", BINARY]
                    );
                    assert_eq!(work.request.transfer.mime_type.as_deref(), Some(BINARY));
                    tx.send(work.payload).unwrap();
                    true
                },
            )
            .unwrap();
            let connect = |revision| {
                service
                    .connect(
                        NamespaceId::from_raw(1),
                        NamespaceId::from_raw(2),
                        facts.fence.revision(),
                    )
                    .unwrap()
                    .into_revision(Duration::from_secs(2), revision)
            };
            if !streaming {
                match connect(ClipboardV2) {
                    Err(Protocol("negotiation refused")) => (),
                    Err(e) => panic!("expected refusal, got {e:?}"),
                    Ok(_) => panic!("unsupported profile selected"),
                }
            }
            for (id, revision, n) in [
                (1, V1, 65536),
                (2, V1, 65537),
                (3, ClipboardV2, 65537),
                (4, ClipboardV2, 1048576),
                (5, ClipboardV2, 1048577),
                (6, ClipboardV2, 16385),
                (7, V1, 65536),
            ] {
                if !streaming && revision == ClipboardV2 {
                    continue;
                }
                let mut c = connect(revision).unwrap();
                assert_eq!(c.uses_local_ring(), rings);
                let mut req = request(id);
                req.transfer.byte_size = n;
                req.transfer.mime_type = Some(BINARY.into());
                let decision = c.request(req).unwrap();
                if n > revision.payload_limit() {
                    assert_eq!(decision, PortalBrokerResponseDecision::Denied);
                } else {
                    assert!(matches!(decision, PortalBrokerResponseDecision::Allowed(_)));
                    let bytes = (0..n).map(|i| (i ^ (i >> 8)) as u8).collect::<Vec<_>>();
                    assert_eq!(c.upload(&bytes).unwrap(), PortalGrantState::Completed);
                    assert!(rx.try_recv().unwrap() == bytes);
                    assert!(c.upload(&bytes).is_err());
                }
                assert!(rx.try_recv().is_err());
                eprintln!(
                    "rings={rings} host_v2={streaming} profile={revision:?} bytes={n} checked"
                );
            }
            if streaming {
                let mut c = connect(ClipboardV2).unwrap();
                let mut req = request(8);
                req.transfer.mime_type = Some(BINARY.into());
                req.transfer.byte_size = 1048576;
                let transfer = req.transfer.transfer;
                assert!(matches!(
                    c.request(req).unwrap(),
                    PortalBrokerResponseDecision::Allowed(_)
                ));
                c.submit(PortalFileCandidate::PayloadBegin(PortalPayloadBegin {
                    transfer,
                    total_bytes: 1048576,
                }))
                .unwrap();
                let writer = c.open(&[b"upload", b"0"], 1).unwrap();
                assert!(matches!(
                    c.write(writer, 0, &[1; 16385]),
                    Err(PortalFileClientError::Remote(Errno::EINVAL))
                ));
                c.write(writer, 0, &[1; 16384]).unwrap();
                facts.allowed.store(false, Ordering::Release);
                assert!(matches!(
                    c.write(writer, 16384, b"x"),
                    Err(PortalFileClientError::Remote(Errno::ESTALE))
                ));
                assert_eq!(
                    c.event().unwrap(),
                    PortalFileEvent::TransferOutcome(PortalTransferOutcome {
                        transfer,
                        state: PortalGrantState::Revoked
                    })
                );
                assert!(rx.try_recv().is_err());
            }
        }
    }
}
