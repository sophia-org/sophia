use super::*;
use sophia_portal::file_service::SessionPortalFileService;
use sophia_runtime::local_transport::Pool;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

struct Owner {
    pool: Option<Pool>,
    revision: Arc<AtomicU64>,
}

impl PortalFileAuthority for Owner {
    fn transport_pool(&self) -> Option<&Pool> {
        self.pool.as_ref()
    }
    fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        NamespaceContext::new(id, NamespaceProfile::Confined, NamespaceCapabilities::ALL)
    }
    fn source_generation(&self, _: &PortalRequest) -> Option<u64> {
        Some(9)
    }
    fn now_msec(&self) -> u64 {
        1
    }
    fn live(&self) -> bool {
        true
    }
    fn allow(&self, request: &PortalRequest) -> bool {
        request.transfer.transfer != PortalTransferId::from_raw(2)
    }
}

#[test]
fn one_private_grant_per_connection_on_both_transports() {
    for rings in [false, true] {
        let pool = Pool::default();
        let revision = Arc::new(AtomicU64::new(1));
        let (tx, rx) = mpsc::channel();
        let service = SessionPortalFileService::spawn(
            Owner {
                pool: rings.then(|| pool.clone()),
                revision: revision.clone(),
            },
            PortalFileLimits::defaults(1),
            move |work| {
                tx.send(work.payload).unwrap();
                work.grant.transfer != PortalTransferId::from_raw(3)
            },
        )
        .unwrap();
        for id in 1..=6 {
            let start = Instant::now();
            let connection = service
                .connect(
                    NamespaceId::from_raw(1),
                    NamespaceId::from_raw(2),
                    revision.load(Ordering::Acquire),
                )
                .unwrap();
            assert_eq!(connection.epoch, id);
            assert_eq!(pool.reservations(), usize::from(rings));
            if id == 5 {
                revision.fetch_add(1, Ordering::Release);
                assert!(connection.into_client(Duration::from_secs(2)).is_err());
                continue;
            }
            let mut client = connection.into_client(Duration::from_secs(2)).unwrap();
            assert_eq!(client.uses_local_ring(), rings);
            let PortalFileCandidate::TransferRequest(request) = request(id) else {
                unreachable!()
            };
            let decision = client.request(request).unwrap();
            if id == 2 {
                assert_eq!(decision, PortalBrokerResponseDecision::Denied);
                assert!(client.upload(b"denied").is_err());
                continue;
            }
            assert!(matches!(decision, PortalBrokerResponseDecision::Allowed(_)));
            if id == 4 {
                revision.fetch_add(1, Ordering::Release);
                assert!(client.upload(b"revoked").is_err());
                continue;
            }
            let payload = vec![id as u8; if id == 1 { 65536 } else { 32 }];
            assert_eq!(
                client.upload(&payload).unwrap(),
                if id == 3 {
                    PortalGrantState::Revoked
                } else {
                    PortalGrantState::Completed
                }
            );
            assert_eq!(rx.try_recv().unwrap(), payload);
            assert!(client.upload(b"duplicate").is_err());
            if id == 1 || id == 6 {
                eprintln!(
                    "rings={rings} bytes={} ns={}",
                    payload.len(),
                    start.elapsed().as_nanos()
                );
            }
        }
        drop(service);
        assert!(rx.try_recv().is_err());
        assert_eq!(pool.reservations(), 0);
    }
}

#[test]
fn stalled_prepare_retires_the_requester_and_releases_its_reservation() {
    use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
    use std::io::ErrorKind;
    let pool = Pool::default();
    let service = SessionPortalFileService::spawn(
        Owner {
            pool: Some(pool.clone()),
            revision: Arc::new(AtomicU64::new(1)),
        },
        PortalFileLimits::defaults(1),
        |_| panic!("no transfer was submitted"),
    )
    .unwrap();
    let connect = || {
        service
            .connect(NamespaceId::from_raw(1), NamespaceId::from_raw(2), 1)
            .unwrap()
    };
    let start = Instant::now();
    // Leave the side channel open without sending Offer. A peer close
    // would release the reservation without exercising the setup deadline.
    let first = connect();
    let end = start + Duration::from_secs(5);
    let mut p = Pipeline::over(
        first.stream,
        PipelineLimits::default(),
        Duration::from_secs(2),
    )
    .unwrap();
    let (tag, root) = p.attach(b"", b"").unwrap();
    assert!(matches!(p.wait(tag, end), Ok(Reply::Attach(_))));
    let (tag, fid) = p.walk(root, &[b"transport-ring-v1"]).unwrap();
    assert!(matches!(p.wait(tag, end), Ok(Reply::Walk(_))));
    let tag = p.lopen(fid, 0).unwrap();
    assert!(matches!(p.wait(tag, end), Ok(Reply::Lopen { .. })));
    let tag = p.read(fid, 0, 72).unwrap();
    assert!(matches!(
        p.wait(tag, end),
        Ok(Reply::Read(bytes)) if bytes.len() == 72 && &bytes[4..8] == b"T1PR"
    ));
    assert_eq!(pool.reservations(), 1);
    while pool.reservations() != 0 {
        assert!(Instant::now() < end, "stalled Prepare retained its mapping");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(start.elapsed() >= Duration::from_secs(2));
    let stale = p
        .walk(root, &[b"limits"])
        .and_then(|(tag, _)| p.wait(tag, end));
    assert!(
        matches!(
            stale,
            Err(PipelineError::Io(
                ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe | ErrorKind::ConnectionReset
            ))
        ),
        "expired requester returned {stale:?}"
    );
    let fresh = connect().into_client(Duration::from_secs(2)).unwrap();
    assert!(fresh.uses_local_ring());
}

#[test]
fn exhaustion_keeps_the_admitted_socket_then_recovers() {
    use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
    use std::os::unix::net::UnixStream;
    let pool = Pool::default();
    let holds: Vec<_> = (1..=32)
        .map(|grant| {
            let (stream, other) = UnixStream::pair().unwrap();
            let (side, peer) = socketpair(
                AddressFamily::UNIX,
                SocketType::SEQPACKET,
                SocketFlags::CLOEXEC,
                None,
            )
            .unwrap();
            (
                pool.prebind(&stream, side, grant).unwrap().unwrap(),
                other,
                peer,
            )
        })
        .collect();
    let service = SessionPortalFileService::spawn(
        Owner {
            pool: Some(pool.clone()),
            revision: Arc::new(AtomicU64::new(1)),
        },
        PortalFileLimits::defaults(1),
        |_| true,
    )
    .unwrap();
    let open = || {
        service
            .connect(NamespaceId::from_raw(1), NamespaceId::from_raw(2), 1)
            .unwrap()
            .into_client(Duration::from_secs(2))
            .unwrap()
    };
    let mut socket = open();
    assert!(!socket.uses_local_ring());
    let PortalFileCandidate::TransferRequest(req) = request(1) else {
        unreachable!()
    };
    socket.request(req).unwrap();
    assert_eq!(
        socket.upload(b"socket").unwrap(),
        PortalGrantState::Completed
    );
    drop(socket);
    drop(holds);
    let mut ring = open();
    assert!(ring.uses_local_ring());
    let PortalFileCandidate::TransferRequest(req) = request(1) else {
        unreachable!()
    };
    assert!(!matches!(
        ring.request(req),
        Ok(PortalBrokerResponseDecision::Allowed(_))
    ));
    drop(ring);
    drop(service);
    assert_eq!(pool.reservations(), 0);
}

#[test]
fn an_unclaimed_side_does_not_require_a_legacy_requester_to_switch() {
    use sophia_portal::file_client::PortalFileClient;
    let pool = Pool::default();
    let service = SessionPortalFileService::spawn(
        Owner {
            pool: Some(pool.clone()),
            revision: Arc::new(AtomicU64::new(1)),
        },
        PortalFileLimits::defaults(1),
        |_| true,
    )
    .unwrap();
    let connect = || {
        service
            .connect(NamespaceId::from_raw(1), NamespaceId::from_raw(2), 1)
            .unwrap()
    };
    let first = connect();
    assert_eq!(pool.reservations(), 1);
    let mut client =
        PortalFileClient::over(first.stream, first.epoch, Duration::from_secs(2)).unwrap();
    assert!(!client.uses_local_ring());
    let PortalFileCandidate::TransferRequest(req) = request(1) else {
        unreachable!()
    };
    client.request(req).unwrap();
    assert_eq!(
        client.upload(b"legacy").unwrap(),
        PortalGrantState::Completed
    );
    drop(client);
    drop(connect());
    let fresh = connect().into_client(Duration::from_secs(2)).unwrap();
    assert!(fresh.uses_local_ring());
    drop(service);
    assert_eq!(pool.reservations(), 0);
}
