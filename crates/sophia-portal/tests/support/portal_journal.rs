//! Exercise the production requester wire with a deliberately withheld ACK.
use super::*;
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
    atomic::{AtomicU64, Ordering},
};

struct Owner {
    pool: Option<Pool>,
    clock: Arc<AtomicU64>,
}

impl PortalFileAuthority for Owner {
    fn transport_pool(&self) -> Option<&Pool> {
        self.pool.as_ref()
    }
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        NamespaceContext::new(id, NamespaceProfile::Confined, NamespaceCapabilities::ALL)
    }
    fn source_generation(&self, _: &PortalRequest) -> Option<u64> {
        Some(1)
    }
    fn now_msec(&self) -> u64 {
        self.clock.load(Ordering::Acquire)
    }
    fn live(&self) -> bool {
        self.now_msec() < 200
    }
    fn allow(&self, _: &PortalRequest) -> bool {
        true
    }
}

// Keep the transaction open across EAGAIN so the retry uses the identical
// bytes, transfer ID and submission ID. The normal client eagerly ACKs.
fn stage(c: &mut PortalFileClient, id: u64) -> (Fid, [u8; PORTAL_FILE_SUBMIT_BYTES]) {
    let request = PortalFileCandidate::TransferRequest(PortalRequest {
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
    });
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
) -> (SessionPortalFileService, PortalFileClient, Arc<AtomicU64>) {
    let clock = Arc::new(AtomicU64::new(1));
    let owner = Owner {
        pool: rings.then(Pool::default),
        clock: clock.clone(),
    };
    let service = SessionPortalFileService::spawn(owner, limits, |_| panic!("no upload")).unwrap();
    let c = service
        .connect(NamespaceId::from_raw(1), NamespaceId::from_raw(2), 1)
        .unwrap()
        .into_client(Duration::from_secs(3))
        .unwrap();
    assert_eq!(c.uses_local_ring(), rings);
    (service, c, clock)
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
    let (_service, mut c, clock) = connect(rings, limits);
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
        clock.store(100, Ordering::Release);
        pause.finish(true);
        assert_eq!(poll(&mut fds, Some(&bound.try_into().unwrap())).unwrap(), 1);
        assert!(fds[0].revents().contains(PollFlags::IN));
    } else {
        clock.store(100, Ordering::Release);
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
        let (_service, mut c, clock) = connect(rings, PortalFileLimits::defaults(1));
        let writer = c.open(&[b"ack"], 1).unwrap();
        let pending = c.pipeline.read(c.journal, c.offset, 512).unwrap();
        c.close(writer).unwrap();
        assert_eq!(c.pipeline.outstanding(), 1);
        clock.store(200, Ordering::Release);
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
fn reserved_outcome_wakes_a_pending_reader_and_credit_allows_retry() {
    for rings in [true, false] {
        for records in [false, true] {
            for arm_first in [true, false] {
                pressure(rings, records, arm_first);
            }
        }
    }
}
