//! Keep a provider read outstanding across an unrelated 9P upload.
use super::*;
use sophia_portal::{
    client_files::PortalClientHandle as Handle,
    coordinator::{PortalPolicy, PortalPrompts, PortalTransferFailure as Failure},
    handlers::ClipboardPayloadHandler,
    recipient_object::PortalObjectRecipient,
};
use sophia_protocol::*;
use std::{
    num::NonZeroU64,
    sync::{Arc, atomic::AtomicBool, mpsc::Receiver},
    time::{Duration, Instant},
};

struct Rules(Arc<PortalPrompts>);
impl PortalPolicy for Rules {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        (1..=3).contains(&id.raw()).then(|| {
            NamespaceContext::new(id, NamespaceProfile::Confined, NamespaceCapabilities::ALL)
                .unwrap()
        })
    }
    fn allow(&self, request: &PortalRequest) -> bool {
        let t = &request.transfer;
        matches!(t.source_namespace.raw(), 1 | 3) && t.target_namespace.raw() == 2
    }
    fn prompts(&self, transfer: &PortalTransfer) -> Option<&PortalPrompts> {
        (transfer.source_namespace.raw() == 1).then_some(&self.0)
    }
}

fn request(id: u64) -> PortalTransfer {
    PortalTransfer {
        transfer: PortalTransferId::from_raw(id),
        source_namespace: NamespaceId::from_raw(1),
        target_namespace: NamespaceId::from_raw(2),
        kind: PortalTransferKind::Clipboard,
        mime_type: Some("UTF8_STRING".into()),
        byte_size: 7,
        decision: PortalDecision::Pending,
        generation: 9,
    }
}

struct Provider {
    files: PortalClientFiles,
    live: Arc<AtomicBool>,
    handle: Handle,
}

impl Provider {
    fn open(desk: Arc<PortalPrompts>, grant: u64) -> Result<Self, Errno> {
        let live = Arc::new(AtomicBool::new(true));
        let active = live.clone();
        let ns = NamespaceId::from_raw(4);
        let objects = PortalObjectRecipient::policy_provider(
            ns,
            NonZeroU64::new(grant).unwrap(),
            desk,
            move || active.load(Ordering::Acquire),
        );
        let mut files = PortalClientFiles::new(ns, Arc::new(objects), 7)?;
        files.bind_connection(ConnectionId(1))?;
        files.prepare_authenticated_root(&context(1))?.publish();
        assert_eq!(
            files.lookup(&Node::Root, WalkName::Child(b"policy-v1")),
            Ok(Node::Policy)
        );
        assert_eq!(
            files.open(&Node::Policy, OpenFlags(0)).err(),
            Some(Errno::EACCES)
        );
        let handle = files.open(&Node::Policy, OpenFlags(2))?;
        assert_eq!(
            files.open(&Node::Policy, OpenFlags(2)).err(),
            Some(Errno::EAGAIN)
        );
        Ok(Self {
            files,
            handle,
            live,
        })
    }

    fn read(&mut self) -> Result<Vec<u8>, Errno> {
        let ReadOutcome::Ready(b) = self.files.read(&Node::Policy, &mut self.handle, 0, 64)? else {
            panic!()
        };
        assert_eq!(b.len(), 64);
        assert_eq!(&b[..8], b"SPQ1\x01\0\0\0");
        assert_eq!(&b[24..32], &1u64.to_le_bytes());
        assert_eq!(&b[32..40], &2u64.to_le_bytes());
        assert_eq!(&b[48..56], &7u64.to_le_bytes());
        assert!((1..=30_000).contains(&u64::from_le_bytes(b[56..].try_into().unwrap())));
        Ok(b)
    }

    fn deliver(&mut self, guard: &Node) -> Result<(), Errno> {
        self.files.with_delivery(
            &Access {
                connection: ConnectionId(1),
                epoch: Epoch(7),
                node: guard,
                operation: Operation::Read,
            },
            || (),
        )
    }

    fn write(&mut self, bytes: &[u8]) -> Result<u32, Errno> {
        self.files.write(&Node::Policy, &mut self.handle, 0, bytes)
    }
}

fn fixture(budget: Duration) -> (support::Fixture, Arc<PortalPrompts>, Provider) {
    let desk = Arc::new(PortalPrompts::new(budget).unwrap());
    let f = support::Fixture::with_handler(
        Arc::new(Rules(desk.clone())),
        NamespaceId::from_raw(1),
        Arc::new(ClipboardPayloadHandler),
    );
    let peer = Provider::open(desk.clone(), 55).unwrap();
    (f, desk, peer)
}

fn answer(q: &[u8], decision: u8) -> Vec<u8> {
    let mut bytes = b"SPA1\0\0\0\0".to_vec();
    bytes[4] = decision;
    bytes.extend_from_slice(&q[8..24]);
    bytes
}

fn result(r: Receiver<Result<(), Failure>>) -> Result<(), Failure> {
    r.recv_timeout(Duration::from_secs(4))
        .expect("missing terminal result")
}

#[test]
fn one_answer_releases_only_one_held_upload_and_unrelated_work_passes() {
    let (f, desk, mut p) = fixture(Duration::from_secs(30));
    assert_eq!(Provider::open(desk, 56).err(), Some(Errno::EAGAIN));
    assert_eq!(p.read(), Err(Errno::EAGAIN));
    let c = &f.coordinator;
    let pending = c.enqueue(request(1));
    assert_eq!(p.write(&answer(&[0; 64], 2)), Err(Errno::ESTALE));
    assert_eq!(
        p.files.read(&Node::Policy, &mut p.handle, 0, 63).err(),
        Some(Errno::EINVAL)
    );
    let q = p.read().unwrap();
    let queued = p.files.read_delivery_node(&Node::Policy);
    assert_eq!(p.deliver(&queued), Ok(()));
    assert_eq!(&q[8..16], &55u64.to_le_bytes());
    assert_eq!(&q[40..48], &9u64.to_le_bytes());
    assert_eq!(&q[..56], &p.read().unwrap()[..56]);
    assert_eq!(result(c.enqueue(request(2))), Err(Failure::Pressure));
    assert_eq!(f.source.1.load(Ordering::Relaxed), 0);
    let mut other = request(3);
    other.source_namespace = NamespaceId::from_raw(3);
    assert_eq!(result(c.enqueue(other)), Ok(()));
    assert_eq!(f.source.1.load(Ordering::Relaxed), 1);
    assert!(pending.try_recv().is_err());
    let permit = answer(&q, 2);
    for index in [0, 4, 5, 6, 7, 8, 16] {
        let mut bad = permit.clone();
        bad[index] ^= 255;
        assert_eq!(
            p.write(&bad),
            Err(if index < 8 {
                Errno::EINVAL
            } else {
                Errno::ESTALE
            })
        );
    }
    assert_eq!(p.write(&permit[..23]), Err(Errno::EINVAL));
    assert_eq!(p.write(&permit), Ok(24));
    assert_eq!(result(pending), Ok(()));
    assert_eq!(p.write(&permit), Err(Errno::ESTALE));
    let object = f.objects.current().unwrap();
    assert_eq!(f.objects.read(object, 0, 100).unwrap(), b"granted");
    let next = c.enqueue(request(4));
    let q2 = p.read().unwrap();
    assert_ne!(&q[16..24], &q2[16..24]);
    assert_eq!(
        p.deliver(&queued),
        Err(Errno::ESTALE),
        "a queued first read must not borrow the next question"
    );
    assert_eq!(p.write(&permit), Err(Errno::ESTALE));
    assert_eq!(p.write(&answer(&q2, 1)), Ok(24));
    assert_eq!(result(next), Err(Failure::Denied));
    assert_eq!(f.source.1.load(Ordering::Relaxed), 2);
    assert_eq!(f.objects.read(object, 0, 100).unwrap(), b"granted");
}

#[test]
fn no_answer_survives_replacement_revocation_or_disconnect() {
    for cut in 0..7 {
        let (f, desk, mut p) = fixture(Duration::from_secs(30));
        let r = f.coordinator.enqueue(request(1));
        let permit = answer(&p.read().unwrap(), 2);
        let queued = p.files.read_delivery_node(&Node::Policy);
        match cut {
            0 => {
                f.fence.block();
                f.fence.unblock();
            }
            1 => f.source.0.store(10, Ordering::Release),
            2 => p.live.store(false, Ordering::Release),
            3 => p.files.reset_authenticated_root(ConnectionId(1)),
            4 => {
                assert!(!f.coordinator.cancel_prompt(&request(2)));
                assert!(f.coordinator.cancel_prompt(&request(1)));
                assert!(!f.coordinator.cancel_prompt(&request(1)));
            }
            5 => p.files.release(Node::Policy, Some(Handle::Plain)),
            _ => {}
        }
        if cut != 6 {
            assert_eq!(p.write(&permit), Err(Errno::ESTALE));
            assert!(p.deliver(&queued).is_err());
            p.files.expire_policy();
            assert_eq!(result(r), Err(Failure::Denied));
            drop(p);
        } else {
            drop(p);
            assert_eq!(result(r), Err(Failure::Denied));
        }
        assert_eq!(
            result(f.coordinator.enqueue(request(2))),
            Err(Failure::Denied)
        );
        assert_eq!(f.source.1.load(Ordering::Relaxed), 0);
        let mut successor = Provider::open(desk, 56).unwrap();
        assert_eq!(successor.read(), Err(Errno::EAGAIN));
        let mut transfer = request(3);
        transfer.generation = f.source.0.load(Ordering::Acquire);
        let fresh = f.coordinator.enqueue(transfer);
        let q = successor.read().unwrap();
        assert_eq!(
            &q[40..48],
            &f.source.0.load(Ordering::Acquire).to_le_bytes()
        );
        assert_eq!(successor.write(&permit), Err(Errno::ESTALE));
        assert_eq!(successor.write(&answer(&q, 2)), Ok(24));
        assert_eq!(result(fresh), Ok(()));
    }
}

#[test]
fn an_idle_provider_cannot_keep_a_question_past_its_deadline() {
    assert!(PortalPrompts::new(Duration::ZERO).is_none());
    assert!(PortalPrompts::new(Duration::from_secs(31)).is_none());
    let (f, _, mut p) = fixture(Duration::from_millis(50));
    let start = Instant::now();
    let r = f.coordinator.enqueue(request(1));
    loop {
        p.files.expire_policy();
        if let Ok(end) = r.try_recv() {
            assert_eq!(end, Err(Failure::Denied));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(start.elapsed() >= Duration::from_millis(49));
    assert_eq!(p.read(), Err(Errno::EAGAIN));
    assert_eq!(f.source.1.load(Ordering::Relaxed), 0);
}
