#![cfg(test)]
//! Exercise the real coordinator, with supplied identities and authority.
use super::*;
use sophia_protocol::{NamespaceCapabilities, NamespaceContext, NamespaceProfile};
use std::{
    sync::atomic::AtomicUsize,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Gate {
    cut: AtomicBool,
    blocked: AtomicBool,
    deny_commit: AtomicBool,
    effects: AtomicUsize,
    missing: AtomicUsize,
}
impl Lifetime for Gate {
    fn live(&self) -> bool {
        !self.cut.load(Ordering::Acquire)
    }
    fn commit(&self, action: &mut dyn FnMut() -> bool) -> bool {
        self.effects.fetch_add(1, Ordering::Relaxed);
        self.live() && !self.deny_commit.load(Ordering::Acquire) && action()
    }
}
impl PortalPolicy for Gate {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        let mut caps = NamespaceCapabilities::NONE;
        if id.raw() as usize != self.missing.load(Ordering::Acquire) {
            for kind in [PortalTransferKind::FileHandoff, PortalTransferKind::UriOpen] {
                caps = if id.raw() == 1 {
                    caps.with_publish(kind.capability())
                } else {
                    caps.with_request(kind.capability())
                };
            }
        }
        NamespaceContext::new(id, NamespaceProfile::Confined, caps)
    }
    fn allow(&self, r: &PortalRequest) -> bool {
        !self.blocked.load(Ordering::Acquire)
            && r.transfer.source_namespace.raw() == 1
            && r.transfer.target_namespace.raw() == 2
    }
}

fn approval(item: Item) -> Approval {
    Approval {
        source: NamespaceId::from_raw(1),
        destination: NamespaceId::from_raw(2),
        transfer: PortalTransferId::from_raw(17),
        generation: 7.try_into().unwrap(),
        types: if item.operation().file() {
            vec!["application/octet-stream".into(), "text/plain".into()]
        } else {
            vec!["text/uri-list".into()]
        },
        item,
    }
}
fn uri() -> Item {
    Item::uri(Operation::Https, "https://example.test/b".into()).unwrap()
}

#[test]
fn a_dedicated_root_checks_the_actual_grant_on_every_operation() {
    use crate::{
        client_files::PortalClientNode,
        notices::{Desk, Role},
    };
    let gate = Arc::new(Gate::default());
    let objects = Arc::new(
        approval(uri())
            .bind(
                11.try_into().unwrap(),
                gate.clone(),
                gate.clone(),
                PortalExecutionFence::default(),
                1,
            )
            .unwrap(),
    );
    check_dedicated_root(objects, PortalClientNode::Handoff, true);
    let desk = Desk::new(
        NamespaceId::from_raw(2),
        gate,
        PortalExecutionFence::default(),
        1.try_into().unwrap(),
    )
    .unwrap();
    for (role, ns) in [(Role::Sender, 1), (Role::Presenter, 2)] {
        let objects = desk
            .bind(
                role,
                NamespaceId::from_raw(ns),
                11.try_into().unwrap(),
                || true,
            )
            .unwrap();
        check_dedicated_root(
            Arc::new(objects),
            PortalClientNode::Notification(0),
            role == Role::Sender,
        );
    }
}

fn check_dedicated_root(
    objects: Arc<crate::recipient_object::PortalObjectRecipient>,
    node: crate::client_files::PortalClientNode,
    writable: bool,
) {
    use crate::client_files::PortalClientFiles;
    use sophia_9p::{ConnectionId, Fid, ReadOutcome, authentication::Attempt, export::*};
    use sophia_protocol::{
        ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    };
    use sophia_runtime::authenticated_files::{
        AuthenticatedFiles, AuthenticatedNode, FileAuthentication, PreparedFileRoot, ProtectedFiles,
    };

    // Supply an admitted owner to isolate the grant check from authentication.
    struct Owner(ClientAdmissionContext);
    impl FileAuthentication for Owner {
        fn admission_context(&self) -> Option<ClientAdmissionContext> {
            Some(self.0)
        }
        fn admitted(&self) -> bool {
            true
        }
        fn check(&mut self, _: ConnectionId, _: Instant) -> Result<(), Errno> {
            Ok(())
        }
        fn claims(&self, _: &AttachContext<'_>) -> Result<(), Errno> {
            unreachable!()
        }
        fn begin(&mut self, _: Fid, _: Instant) -> Result<Attempt, Errno> {
            unreachable!()
        }
        fn read(&mut self, _: Attempt, _: u64, _: u32, _: Instant) -> Result<ReadOutcome, Errno> {
            unreachable!()
        }
        fn commit(&mut self, _: Attempt, _: Instant) -> Result<(), Errno> {
            unreachable!()
        }
        fn release(&mut self, _: Attempt, _: Instant) {
            unreachable!()
        }
        fn reset(&mut self, _: Instant) -> Result<(), Errno> {
            unreachable!()
        }
        fn close(&mut self, _: Instant) {}
        fn poll(&mut self, _: Instant) -> Result<(), Errno> {
            unreachable!()
        }
        fn drained(&self) -> bool {
            false
        }
        fn wait(&self, _: Instant) -> Duration {
            Duration::MAX
        }
    }

    let connection = ConnectionId(3);
    let gate = Gate::default();
    let owner = objects.namespace().raw();
    for (ns, generation, allowed) in [
        (owner, 11, true),
        (owner + 1, 11, false),
        (owner, 12, false),
        (owner, 0, false),
    ] {
        let mut files = PortalClientFiles::new(objects.namespace(), objects.clone(), 1).unwrap();
        files.bind_connection(connection).unwrap();
        let root = files
            .prepare_authenticated_root(&AttachContext {
                connection,
                peer: None,
                uname: b"",
                aname: b"",
                n_uname: u32::MAX,
            })
            .unwrap()
            .publish();
        let method = if generation == 0 {
            ClientAuthenticationMethod::FactotumLaunch {
                principal: 1,
                launch_generation: 11,
            }
        } else {
            ClientAuthenticationMethod::FactotumGrant {
                principal: 1,
                grant_generation: generation,
            }
        };
        let context = ClientAdmissionContext::new(
            ClientAdmissionId::from_raw(3),
            gate.namespace(NamespaceId::from_raw(ns)).unwrap(),
            ClientAuthProvenance::new(method, 1).unwrap(),
        )
        .unwrap();
        let mut files = AuthenticatedFiles::pending(files);
        files.install(Box::new(Owner(context))).unwrap();
        for operation in [Operation::Walk, Operation::Read, Operation::Write] {
            assert_eq!(
                files.check(&Access {
                    connection,
                    epoch: root.epoch,
                    node: &AuthenticatedNode::File(node),
                    operation
                }),
                if allowed && (writable || !matches!(operation, Operation::Write)) {
                    Ok(())
                } else {
                    Err(Errno::EACCES)
                }
            );
        }
    }
}

fn setup(item: Item) -> (Arc<Gate>, Arc<Grant>, Opened, Offer) {
    let gate = Arc::new(Gate::default());
    let op = item.operation();
    let scoped = approval(item)
        .bind(
            11.try_into().unwrap(),
            gate.clone(),
            gate.clone(),
            PortalExecutionFence::default(),
            1,
        )
        .unwrap();
    let grant = scoped.handoff.unwrap();
    let mut session = grant.open().unwrap();
    assert!(matches!(grant.open(), Err(Errno::ESTALE)));
    assert_eq!(session.read(0, 32, false), Err(Errno::EINVAL));
    if op.file() {
        assert_eq!(session.read(0, READ_BYTES, false), Err(Errno::EAGAIN));
    }
    let offer = Offer::decode(&session.read(0, READ_BYTES, op.file()).unwrap(), op, 11).unwrap();
    assert_eq!(session.deliver(false, || 37), Ok(37));
    (gate, grant, session, offer)
}

fn receipt(session: &mut Opened) -> Result<Vec<u8>, Errno> {
    let end = Instant::now() + Duration::from_secs(4);
    loop {
        match session.read(0, READ_BYTES, true) {
            Err(Errno::EAGAIN) => {
                assert!(Instant::now() < end);
                std::thread::yield_now();
            }
            result => return result,
        }
    }
}

#[test]
fn admission_needs_both_directions_and_the_original_interval() {
    let gate = Arc::new(Gate::default());
    let fence = PortalExecutionFence::default();
    let bind = |a: Approval| {
        a.bind(
            11.try_into().unwrap(),
            gate.clone(),
            gate.clone(),
            fence.clone(),
            1,
        )
    };
    for missing in [1, 2] {
        gate.missing.store(missing, Ordering::Release);
        assert!(bind(approval(uri())).is_err());
    }
    gate.missing.store(0, Ordering::Release);
    gate.blocked.store(true, Ordering::Release);
    assert!(bind(approval(uri())).is_err());
    gate.blocked.store(false, Ordering::Release);
    let mut a = approval(uri());
    a.destination = a.source;
    assert!(bind(a).is_err());
    fence.block();
    fence.unblock();
    assert!(bind(approval(uri())).is_err());
    assert_eq!(gate.effects.load(Ordering::Relaxed), 0);
}

#[test]
fn a_foreign_selection_or_cancel_cannot_be_retried() {
    for field in [0, 4, 6, 8, 16, 24, 32, 40] {
        let (gate, _grant, mut session, offer) = setup(uri());
        let record = offer.select(1, 0).unwrap().encode();
        let mut bad = record.to_vec();
        if field == 40 {
            bad.push(0);
        } else {
            bad[field] ^= 4;
        }
        assert_eq!(session.select(0, &bad, None), Err(Errno::EINVAL));
        assert_eq!(session.select(0, &record, None), Err(Errno::ESTALE));
        assert_eq!(gate.effects.load(Ordering::Relaxed), 0);
    }
    let (gate, _grant, mut session, offer) = setup(uri());
    assert_eq!(
        session.select(0, &offer.select(0, 0).unwrap().encode(), None),
        Ok(40)
    );
    assert_eq!(
        session.select(0, &offer.select(1, 0).unwrap().encode(), None),
        Err(Errno::ESTALE)
    );
    assert_eq!(receipt(&mut session), Err(Errno::ESTALE));
    assert_eq!(gate.effects.load(Ordering::Relaxed), 0);
}

#[test]
fn the_uri_is_data_once_and_every_queued_fragment_remains_guarded() {
    for bad in [
        "file:///tmp/data",
        " /tmp/data",
        "https:",
        "https://?a",
        "https://test/\n",
        "https://test/a b",
        "tel:1",
    ] {
        assert!(Item::uri(Operation::Https, bad.into()).is_err());
    }
    for cut in ["lock", "policy", "grant", "direction"] {
        let (gate, grant, mut session, offer) = setup(uri());
        let selected = offer.select(1, 0).unwrap();
        assert_eq!(session.select(0, &selected.encode(), None), Ok(40));
        assert_eq!(
            session.select(0, &selected.encode(), None),
            Err(Errno::ESTALE)
        );
        assert_eq!(session.deliver(false, || ()), Err(Errno::ESTALE));
        let bytes = receipt(&mut session).unwrap();
        assert_eq!(
            selected.decode_receipt(&bytes).unwrap().1,
            b"https://example.test/b"
        );
        assert_eq!(session.deliver(true, || 17), Ok(17));
        assert_eq!(receipt(&mut session), Err(Errno::ESTALE));
        match cut {
            "lock" => {
                let fence = &grant.sink.source.fence;
                fence.block();
                fence.unblock();
            }
            "grant" => gate.cut.store(true, Ordering::Release),
            "direction" => gate.missing.store(2, Ordering::Release),
            _ => gate.blocked.store(true, Ordering::Release),
        }
        assert_eq!(
            session.deliver(true, || panic!("late fragment")),
            Err(Errno::ESTALE)
        );
        assert_eq!(gate.effects.load(Ordering::Relaxed), 1);
        drop(session);
        assert!(grant.open().is_err());
    }
}

#[cfg(all(
    feature = "portal-transport",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod local {
    use super::*;
    use rustix::{
        fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create},
        net::{AddressFamily, SocketFlags, SocketType, socketpair},
    };
    use sophia_ring_transport::packet;
    use std::{
        fs::{self, File},
        io::Write,
        os::{
            fd::AsFd,
            unix::fs::{FileExt, symlink},
        },
        path::PathBuf,
    };
    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            static ID: AtomicUsize = AtomicUsize::new(1);
            let root = std::env::temp_dir().join(format!(
                "handoff-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn pin(&self) -> File {
            File::open(&self.0).unwrap()
        }
        fn count(&self) -> usize {
            fs::read_dir(&self.0).unwrap().count()
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn pair() -> (OwnedFd, Arc<OwnedFd>) {
        let (a, b) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        (a, b.into())
    }

    fn sealed(bytes: &[u8], complete: bool) -> File {
        let mut f = File::from(
            memfd_create("test", MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING).unwrap(),
        );
        f.write_all(bytes).unwrap();
        let mut seals = SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
        seals |= if complete {
            SealFlags::WRITE
        } else {
            SealFlags::FUTURE_WRITE
        };
        fcntl_add_seals(&f, seals).unwrap();
        f
    }

    #[test]
    fn only_a_local_leaf_and_a_pinned_regular_source_are_eligible() {
        let dir = Dir::new();
        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "a\\b",
            "a:b",
            "x\n",
            "/tmp/out",
            "file:///input",
        ] {
            assert!(Item::save(dir.pin(), bad.into()).is_err());
            assert!(Item::open(&dir.pin(), bad).is_err());
        }
        fs::create_dir(dir.0.join("directory")).unwrap();
        let p = dir.0.join("item");
        fs::write(&p, b"ok").unwrap();
        symlink(&p, dir.0.join("link")).unwrap();
        fs::hard_link(&p, dir.0.join("another")).unwrap();
        for name in ["directory", "link", "another", "item"] {
            assert!(Item::open(&dir.pin(), name).is_err());
            assert!(Item::save(dir.pin(), name.into()).is_err());
        }
        fs::remove_file(dir.0.join("another")).unwrap();
        fs::write(&p, vec![1; 65537]).unwrap();
        assert!(Item::open(&dir.pin(), "item").is_err());
        fs::write(&p, b"input").unwrap();
        let (gate, _, mut session, offer) = setup(Item::open(&dir.pin(), "item").unwrap());
        fs::rename(&p, dir.0.join("old")).unwrap();
        fs::write(&p, b"other").unwrap();
        let (_peer, side) = pair();
        assert!(
            session
                .select(0, &offer.select(2, 0).unwrap().encode(), Some(&side))
                .is_err()
        );
        assert_eq!(gate.effects.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn descriptor_pairing_is_spent_once_for_the_grant() {
        let dir = Dir::new();
        let (_, grant, session, _) = setup(Item::save(dir.pin(), "one".into()).unwrap());
        assert!(grant.claim_side());
        drop(session);
        assert!(!grant.claim_side());
        let (_, grant, _session, _) = setup(Item::save(dir.pin(), "two".into()).unwrap());
        let fence = &grant.sink.source.fence;
        fence.block();
        fence.unblock();
        assert!(grant.expired());
        assert!(!grant.claim_side());
        let (_, grant, _session, _) = setup(uri());
        assert!(!grant.claim_side());
    }

    #[test]
    fn cancellation_keeps_the_channel_quiet_until_the_open_is_released() {
        use rustix::net::{RecvFlags, recv};

        let dir = Dir::new();
        let (gate, _grant, mut session, offer) =
            setup(Item::save(dir.pin(), "out".into()).unwrap());
        let (peer, side) = pair();
        let cancel = offer.select(0, 0).unwrap().encode();
        assert_eq!(session.select(0, &cancel, Some(&side)), Ok(40));
        drop(side);
        let receive = || recv(&peer, &mut [0u8; 1], RecvFlags::DONTWAIT);
        assert_eq!(receive(), Err(rustix::io::Errno::AGAIN));
        assert_eq!(session.select(0, &cancel, None), Err(Errno::ESTALE));
        assert_eq!(receipt(&mut session), Err(Errno::ESTALE));
        drop(session);
        assert_eq!(receive().unwrap().0, 0);
        assert_eq!(gate.effects.load(Ordering::Relaxed), 0);
        assert_eq!(dir.count(), 0);
    }

    #[test]
    fn a_file_selection_requires_the_right_packet_order() {
        let dir = Dir::new();
        fs::write(dir.0.join("source"), b"source").unwrap();
        for item in [
            Item::save(dir.pin(), "out".into()).unwrap(),
            Item::open(&dir.pin(), "source").unwrap(),
        ] {
            let (gate, _, mut session, offer) = setup(item);
            let (peer, side) = pair();
            let sel = offer.select(2, 0).unwrap();
            if offer.identity().operation == Operation::Open {
                packet::send_file(
                    peer.as_fd(),
                    &sel.descriptor(0).unwrap(),
                    &sealed(b"", true),
                )
                .unwrap();
            }
            assert_eq!(
                session.select(0, &sel.encode(), Some(&side)),
                Err(Errno::EINVAL)
            );
            assert_eq!(gate.effects.load(Ordering::Relaxed), 0);
        }
    }

    #[test]
    fn a_snapshot_and_a_save_cross_at_zero_and_at_the_cap() {
        for n in [0, 65536] {
            let dir = Dir::new();
            let payload = vec![b'a'; n];
            fs::write(dir.0.join("source"), &payload).unwrap();
            let (gate, _, mut session, offer) = setup(Item::open(&dir.pin(), "source").unwrap());
            let (peer, side) = pair();
            let sel = offer.select(2, 0).unwrap();
            assert_eq!(session.select(0, &sel.encode(), Some(&side)), Ok(40));
            let result = receipt(&mut session).unwrap();
            let size = sel.decode_receipt(&result).unwrap().0;
            assert_eq!(size, n as u64);
            let f = packet::receive_file(peer.as_fd(), &sel.descriptor(size).unwrap()).unwrap();
            assert!(f.write_at(b"x", 0).is_err());
            let mut out = vec![0; n];
            f.read_exact_at(&mut out, 0).unwrap();
            assert_eq!(out, payload);
            assert_eq!(gate.effects.load(Ordering::Relaxed), 1);

            let (gate, _, mut session, offer) = setup(Item::save(dir.pin(), "out".into()).unwrap());
            let (peer, side) = pair();
            let sel = offer.select(2, n as u64).unwrap();
            packet::send_file(
                peer.as_fd(),
                &sel.descriptor(n as u64).unwrap(),
                &sealed(&payload, true),
            )
            .unwrap();
            assert_eq!(session.select(0, &sel.encode(), Some(&side)), Ok(40));
            assert_eq!(
                sel.decode_receipt(&receipt(&mut session).unwrap())
                    .unwrap()
                    .0,
                n as u64
            );
            assert_eq!(fs::read(dir.0.join("out")).unwrap(), payload);
            assert_eq!(gate.effects.load(Ordering::Relaxed), 1);
            assert_eq!(
                session.select(0, &sel.encode(), Some(&side)),
                Err(Errno::ESTALE)
            );
        }
    }

    #[test]
    fn refusal_after_staging_does_not_publish_or_replace_anything() {
        for cut in [
            "lock",
            "revoke",
            "collision",
            "link",
            "invalid-text",
            "wrong-size",
            "wrong-id",
            "unsealed",
            "extra",
            "missing",
            "oversized",
        ] {
            let dir = Dir::new();
            let (gate, grant, mut session, offer) =
                setup(Item::save(dir.pin(), "result".into()).unwrap());
            let (peer, side) = pair();
            let sel = offer.select(2, 4).unwrap();
            let data: &[u8] = match cut {
                "wrong-size" => b"short",
                "invalid-text" => b"\x80abc",
                "oversized" => &[b'X'; 65537],
                _ => b"data",
            };
            let f = sealed(data, cut != "unsealed");
            let mut packet = sel.descriptor(4).unwrap();
            if cut == "wrong-id" {
                packet[8] ^= 1;
            }
            if cut != "missing" {
                packet::send_file(peer.as_fd(), &packet, &f).unwrap();
            }
            if cut == "extra" {
                packet::send_file(peer.as_fd(), &packet, &f).unwrap();
            }
            let dest = dir.0.join("result");
            match cut {
                "lock" => {
                    let fence = &grant.sink.source.fence;
                    fence.block();
                    fence.unblock();
                }
                "revoke" => gate.deny_commit.store(true, Ordering::Release),
                "collision" => fs::write(&dest, b"first").unwrap(),
                "link" => symlink("absent", &dest).unwrap(),
                _ => (),
            }
            let initial = dir.count();
            if session.select(0, &sel.encode(), Some(&side)).is_ok() {
                assert!(
                    receipt(&mut session).is_err(),
                    "unexpected success after {cut}"
                );
            }
            assert_eq!(dir.count(), initial, "{cut}");
            if cut == "collision" {
                assert_eq!(fs::read(dest).unwrap(), b"first");
            } else if cut == "link" {
                assert_eq!(fs::read_link(dest).unwrap(), std::path::Path::new("absent"));
            } else {
                assert!(!dest.exists(), "{cut}");
            }
            assert_eq!(
                gate.effects.load(Ordering::Relaxed),
                usize::from(matches!(cut, "collision" | "revoke" | "link")),
                "{cut}"
            );
            assert!(grant.sink.source.active.lock().unwrap().prepared.is_none());
        }
    }
}
