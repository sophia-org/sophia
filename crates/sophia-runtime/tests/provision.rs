#![cfg(target_os = "linux")]
#[path = "support/inspection_wire.rs"]
mod wire;
use sophia_runtime::{
    GRANT_ISSUER_FD_ENV, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole,
    ProtectionDomainSpec, SupervisedProcessKind,
    provision::{IssuerListener, IssuerReservation},
};
use std::{
    io::{Read, Write},
    num::NonZeroU64,
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::UnixStream,
    },
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use wire::*;

#[test]
#[ignore = "subprocess for the protected issuer fixture"]
fn issuer_child() {
    let mut auth = sophia_runtime::inherited_launch_channel().unwrap();
    let raw = std::env::var(GRANT_ISSUER_FD_ENV).unwrap().parse().unwrap();
    let sender = sophia_linux_peer::duplicate_inherited_fd(raw).unwrap();
    auth.write_all(b"R").unwrap();
    loop {
        let mut size = [0; 2];
        if auth.read_exact(&mut size).is_err() {
            break;
        }
        if u16::from_le_bytes(size) == u16::MAX {
            let mut queued = 0u32;
            loop {
                match rustix::net::send(
                    &sender,
                    &[0; 48],
                    rustix::net::SendFlags::NOSIGNAL | rustix::net::SendFlags::DONTWAIT,
                ) {
                    Ok(48) if queued < 65536 => queued += 1,
                    Err(rustix::io::Errno::AGAIN) => break,
                    res => panic!("issuer socket did not apply backpressure: {res:?}"),
                }
            }
            auth.write_all(&queued.to_le_bytes()).unwrap();
            continue;
        }
        let mut data = vec![0; u16::from_le_bytes(size) as usize];
        auth.read_exact(&mut data).unwrap();
        rustix::net::send(&sender, &data, rustix::net::SendFlags::NOSIGNAL).unwrap();
        auth.write_all(b"S").unwrap();
    }
}
struct Fixture {
    server: IssuerListener,
    auth: UnixStream,
    supervisor: ProcessSupervisor,
    path: PathBuf,
    parent: PathBuf,
}
const VIEW: Option<NonZeroU64> = NonZeroU64::new(7);
impl Fixture {
    fn new() -> Self {
        Self::with_issuer(None)
    }
    fn with_issuer(issuer_owner: Option<Box<dyn sophia_runtime::provision::Issuer>>) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let parent = std::env::temp_dir().join(format!(
            "provision-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&parent)
            .unwrap();
        let namespace = sophia_protocol::NamespaceId::from_raw(1);
        let mut publisher =
            sophia_runtime::namespace_publication::NamespacePublisher::new(&parent, namespace, 1)
                .unwrap();
        let prepare =
            |publisher: &mut sophia_runtime::namespace_publication::NamespacePublisher,
             revision| {
                use sophia_protocol::namespace_view::{CompiledNamespace, NamespaceDiscovery};
                publisher
                    .prepare(
                        CompiledNamespace {
                            revision,
                            namespace,
                            principal: 1,
                            endpoints: vec![],
                        },
                        NamespaceDiscovery {
                            revision,
                            endpoints: vec![],
                        },
                    )
                    .unwrap()
            };
        let ordinary = prepare(&mut publisher, 1);
        let ordinary = publisher.publish(ordinary).unwrap();
        assert!(!ordinary.lease.directory().join("provision").exists());
        let (issuer, mut auth, child) = IssuerReservation::reserve(1).unwrap();
        let prepared = prepare(&mut publisher, VIEW.unwrap().get());
        let (published, issuer) = issuer.publish(&mut publisher, prepared).unwrap();
        let path = published.lease.directory().join("provision");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        auth.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let spec = ProcessLaunchSpec::new(std::env::current_exe().unwrap())
            .arg("--ignored")
            .arg("--exact")
            .arg("issuer_child")
            .protection_domain(
                ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])
                    .unwrap(),
            );
        let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::NamespaceClient, spec);
        supervisor.start_with_launch_channel(child).unwrap();
        let mut b = [0];
        auth.read_exact(&mut b).unwrap();
        assert_eq!(b, *b"R");
        let server = match issuer_owner {
            None => issuer.start(&mut supervisor),
            Some(owner) => issuer.start_with(&mut supervisor, owner),
        }
        .unwrap();
        Self {
            server,
            auth,
            supervisor,
            path,
            parent,
        }
    }
    fn turn(&mut self) {
        assert!(self.server.service(VIEW).unwrap());
    }
    fn packet(&mut self, data: &[u8]) {
        self.auth
            .write_all(&(data.len() as u16).to_le_bytes())
            .unwrap();
        self.auth.write_all(data).unwrap();
        let mut ack = [0];
        self.auth.read_exact(&mut ack).unwrap();
        assert_eq!(ack, *b"S");
        self.turn();
    }
    fn rpc(&mut self, s: &mut UnixStream, msg: &[u8]) -> Vec<u8> {
        s.write_all(msg).unwrap();
        for _ in 0..3 {
            self.turn();
        }
        receive(s).unwrap()
    }
    fn connect(&mut self) -> UnixStream {
        let mut s = UnixStream::connect(&self.path).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        self.attach_files(&mut s);
        s
    }
    fn attach_files(&mut self, s: &mut UnixStream) {
        assert_eq!(self.rpc(s, &version())[4], 101);
        let mut b = 0u32.to_le_bytes().to_vec();
        b.extend(u32::MAX.to_le_bytes());
        string(&mut b, b"");
        string(&mut b, b"sophia-provision-v1");
        b.extend(u32::MAX.to_le_bytes());
        assert_eq!(self.rpc(s, &frame(104, 1, &b))[4], 105);
        for (id, name, mode) in [
            (1, b"request".as_slice(), 1),
            (2, b"ticket", 0),
            (3, b"result", 0),
        ] {
            assert_eq!(self.rpc(s, &walk(2, id, name))[4], 111);
            assert_eq!(self.rpc(s, &open(3, id, mode))[4], 13);
        }
    }
    fn request(&mut self, s: &mut UnixStream, data: &[u8]) -> Vec<u8> {
        let mut b = 1u32.to_le_bytes().to_vec();
        b.extend(0u64.to_le_bytes());
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        self.rpc(s, &frame(118, 4, &b))
    }
    fn list(&mut self) -> (UnixStream, Vec<u8>) {
        let mut s = self.connect();
        assert_eq!(
            self.request(
                &mut s,
                br#"{"version":1,"operation":"list","recipe":null,"grant":null}"#
            )[4],
            119
        );
        let r = self.rpc(&mut s, &read(5, 2, 0, 32));
        assert_eq!(r.len(), 43);
        let mut d = 1u32.to_le_bytes().to_vec();
        d.extend(5u32.to_le_bytes());
        d.extend(&r[11..]);
        d.extend(0u64.to_le_bytes());
        (s, d)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.supervisor.terminate();
        let _ = std::fs::remove_dir_all(&self.parent);
    }
}

#[test]
fn recipient_observes_channel_and_issuer_loss_without_another_service_turn() {
    use sophia_protocol::provision::Request;
    use sophia_runtime::provision::{Issuer, Recipient, RecipientEnd, Settlement};
    use std::sync::mpsc;

    struct Capture(mpsc::Sender<Recipient>);
    impl Issuer for Capture {
        fn settle(&mut self, _: &Request, peer: Recipient, _: std::time::Instant) -> Settlement {
            self.0.send(peer).unwrap();
            Settlement::List(Vec::new())
        }
    }

    let (tx, rx) = mpsc::channel();
    let mut f = Fixture::with_issuer(Some(Box::new(Capture(tx))));
    let (channel, ticket) = f.list();
    f.packet(&ticket);
    let first = rx.try_recv().unwrap();
    let (other, ticket) = f.list();
    f.packet(&ticket);
    let second = rx.try_recv().unwrap();
    assert!(first.live() && second.live());
    channel.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(first.end(), Some(RecipientEnd::Channel));
    assert!(second.live());
    f.supervisor.terminate().unwrap();
    other.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(second.end(), Some(RecipientEnd::Issuer));
    assert_eq!(first.end(), Some(RecipientEnd::Channel));
}

#[test]
fn settlement_requires_the_original_issuer_ticket_request_and_view() {
    let mut a = Fixture::new();
    let mut b = Fixture::new();
    let (mut peer, packet) = a.list();
    let (_other, _) = b.list();
    b.packet(&packet);
    assert_eq!(b.server.dropped_datagrams(), 1);
    for idx in [0, 4, 8, 40] {
        let mut changed = packet.clone();
        changed[idx] ^= 1;
        a.packet(&changed);
    }
    a.packet(&[0; 150]);
    assert_eq!(a.server.dropped_datagrams(), 5);
    assert_eq!(errno(&a.rpc(&mut peer, &read(6, 3, 0, 512))), 11);
    a.packet(&packet);
    a.packet(&packet);
    assert_eq!(a.server.dropped_datagrams(), 6);
    let r = a.rpc(&mut peer, &read(6, 3, 0, 512));
    assert_eq!(r[4], 117);
    let obj: serde_json::Value = serde_json::from_slice(&r[11..]).unwrap();
    assert_eq!(obj["status"], "done");
    assert_eq!(obj["grants"], serde_json::json!([]));
    for id in [1, 2, 3, 0] {
        assert_eq!(a.rpc(&mut peer, &clunk(7, id))[4], 121);
    }
    assert_eq!(a.server.connections(), 0);
    assert!(!b.server.service(NonZeroU64::new(8)).unwrap());
    assert!(!b.server.service(VIEW).unwrap());
    assert_eq!(b.server.connections(), 0);
}

#[test]
fn settled_unread_results_hold_slots_until_deadline() {
    let mut f = Fixture::new();
    let mut clients = Vec::new();
    for _ in 0..8 {
        let (s, p) = f.list();
        f.packet(&p);
        clients.push(s);
    }
    assert_eq!(f.server.connections(), 8);
    let mut extra = UnixStream::connect(&f.path).unwrap();
    f.turn();
    assert_eq!(extra.read(&mut [0]).unwrap(), 0);
    std::thread::sleep(Duration::from_millis(5050));
    f.turn();
    assert_eq!(f.server.connections(), 0);
    for mut s in clients {
        assert_eq!(s.read(&mut [0]).unwrap(), 0);
    }
    let (_s, _ticket) = f.list();
    assert_eq!(f.server.connections(), 1);
}

#[test]
fn renegotiation_preserves_the_request_and_a_closed_recipient_cannot_settle() {
    let mut f = Fixture::new();
    let (mut s, packet) = f.list();
    f.attach_files(&mut s);
    assert_eq!(body(&f.rpc(&mut s, &read(6, 2, 0, 32))), &packet[8..40]);
    assert_eq!(
        errno(&f.request(
            &mut s,
            br#"{"version":1,"operation":"revoke-all","recipe":null,"grant":null}"#
        )),
        16
    );
    // Dropping a descriptor alone does not close the socket if a concurrent
    // fork still has a copy. Hold one deliberately and require RDHUP to
    // invalidate the ticket while that copy is still open.
    let retained = s.try_clone().unwrap();
    drop(s);
    f.turn();
    assert_eq!(f.server.connections(), 1);
    retained.shutdown(std::net::Shutdown::Write).unwrap();
    f.packet(&packet);
    assert_eq!(f.server.dropped_datagrams(), 1);
    assert_eq!(f.server.connections(), 0);
    let (_peer, _ticket) = f.list();
    f.supervisor.terminate().unwrap();
    assert!(!f.server.service(VIEW).unwrap());
    assert_eq!(f.server.connections(), 0);
}

#[test]
fn full_datagram_queue_does_not_consume_an_unsettled_ticket() {
    let mut f = Fixture::new();
    let (mut peer, packet) = f.list();
    f.auth.write_all(&u16::MAX.to_le_bytes()).unwrap();
    let mut bytes = [0; 4];
    f.auth.read_exact(&mut bytes).unwrap();
    let queued = u64::from(u32::from_le_bytes(bytes));
    assert!(queued > 0);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while f.server.dropped_datagrams() < queued {
        assert!(std::time::Instant::now() < deadline);
        f.turn();
    }
    assert_eq!(errno(&f.rpc(&mut peer, &read(6, 3, 0, 512))), 11);
    f.packet(&packet);
    assert_eq!(f.rpc(&mut peer, &read(7, 3, 0, 512))[4], 117);
}

#[test]
fn malformed_requests_never_take_the_only_request_slot() {
    let mut f = Fixture::new();
    let mut peer = f.connect();
    for data in [
        r#"{"version":1,"operation":"list","recipe":null,"grant":null,"extra":0}"#,
        r#"{"version":1,"operation":"list","operation":"list","recipe":null,"grant":null}"#,
        r#"{"version":1,"operation":"issue","recipe":"../inspect","grant":null}"#,
        r#"{"version":1,"operation":"renew","recipe":null,"grant":0}"#,
        r#"{"version":1,"operation":"issue","recipe":"inspect","grant":1}"#,
        r#"{"version":2,"operation":"list","recipe":null,"grant":null}"#,
    ] {
        assert_eq!(errno(&f.request(&mut peer, data.as_bytes())), 22);
        assert_eq!(errno(&f.rpc(&mut peer, &read(5, 2, 0, 32))), 11);
    }
    let valid = br#"{"version":1,"operation":"list","recipe":null,"grant":null}"#;
    assert_eq!(f.request(&mut peer, valid)[4], 119);
    assert_eq!(errno(&f.request(&mut peer, valid)), 16);
    assert_eq!(body(&f.rpc(&mut peer, &read(5, 2, 0, 32))).len(), 32);
}

#[test]
fn file_and_issuer_requests_agree_on_each_operation() {
    use sophia_protocol::provision::Request;
    for (number, op, name, grant) in [
        (1u32, "issue", Some("observer"), None),
        (2, "renew", None, Some(23u64)),
        (3, "revoke", None, Some(11)),
        (4, "revoke-all", None, None),
        (5, "list", None, None),
    ] {
        let json = serde_json::json!({"version":1,"operation":op,"recipe":name,"grant":grant});
        let expected = Request::from_json(&serde_json::to_vec(&json).unwrap()).unwrap();
        let mut packet = 1u32.to_le_bytes().to_vec();
        packet.extend(number.to_le_bytes());
        packet.extend([0xa7; 32]);
        packet.extend(grant.unwrap_or(0).to_le_bytes());
        packet.extend(name.unwrap_or("").as_bytes());
        let (t, r) = Request::from_packet(&packet).unwrap();
        assert_eq!(t, &[0xa7; 32]);
        assert!(r == expected);
        for field in ["grant", "recipe"] {
            let mut missing = json.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(Request::from_json(&serde_json::to_vec(&missing).unwrap()).is_none());
        }
    }
}

// Wire state only. The Session integration exercises the real Factotum relay.
#[test]
fn a_granted_transport_switches_once_and_never_reopens_provisioning() {
    use sophia_9p::{Errno, ReadOutcome};
    use sophia_protocol::provision::Request;
    use sophia_runtime::provision::{GrantRelay, Issuer, Recipient, Settlement};
    use std::sync::{Arc, atomic::AtomicBool};
    struct Owner(Arc<AtomicBool>);
    impl Issuer for Owner {
        fn settle(&mut self, r: &Request, peer: Recipient, _: std::time::Instant) -> Settlement {
            assert!(peer.live());
            match r {
                Request::Issue(name) if name == "inspect" => Settlement::Granted {
                    grant: NonZeroU64::new(55).unwrap(),
                    directory: "/view".into(),
                    lifetime: 30,
                    relay: Box::new(Owner(self.0.clone())),
                },
                Request::List => Settlement::List(Vec::new()),
                _ => Settlement::Denied,
            }
        }
    }
    impl GrantRelay for Owner {
        fn live(&self) -> bool {
            self.0.load(Ordering::Acquire)
        }
        fn write(&mut self, _: u64, _: &[u8]) -> Result<u32, Errno> {
            Err(Errno::EINVAL)
        }
        fn read(&mut self, _: u64, _: u32) -> Result<ReadOutcome, Errno> {
            Ok(ReadOutcome::Ready(b"reply".to_vec()))
        }
        fn release(&mut self) {}
    }
    fn root(id: u32, name: &[u8]) -> Vec<u8> {
        let mut b = id.to_le_bytes().to_vec();
        b.extend(u32::MAX.to_le_bytes());
        string(&mut b, b"");
        string(&mut b, name);
        b.extend(u32::MAX.to_le_bytes());
        frame(104, 1, &b)
    }
    let live = Arc::new(AtomicBool::new(true));
    let mut f = Fixture::with_issuer(Some(Box::new(Owner(live.clone()))));
    let mut s = f.connect();
    let relay = b"sophia-launch-relay-v1";
    assert_eq!(errno(&f.rpc(&mut s, &root(4, relay))), 13);
    assert_eq!(
        f.request(
            &mut s,
            br#"{"version":1,"operation":"issue","recipe":"inspect","grant":null}"#
        )[4],
        119
    );
    let t = f.rpc(&mut s, &read(5, 2, 0, 32));
    let mut p = 1u32.to_le_bytes().to_vec();
    p.extend(1u32.to_le_bytes());
    p.extend(&t[11..]);
    p.extend(0u64.to_le_bytes());
    p.extend(b"inspect");
    f.packet(&p);
    let result = f.rpc(&mut s, &read(6, 3, 0, 512));
    let r: serde_json::Value = serde_json::from_slice(&result[11..]).unwrap();
    assert_eq!(r["grant"], 55);
    assert_eq!(errno(&f.rpc(&mut s, &root(4, relay))), 16);
    let _other: Vec<_> = (0..8).map(|_| f.list()).collect();
    assert_eq!(f.server.connections(), 9);
    for id in [1, 2, 3, 0] {
        assert_eq!(f.rpc(&mut s, &clunk(2, id))[4], 121);
    }
    for _ in 0..2 {
        assert_eq!(f.rpc(&mut s, &root(0, relay))[4], 105);
        assert_eq!(f.rpc(&mut s, &walk(3, 1, b"rpc"))[4], 111);
        assert_eq!(f.rpc(&mut s, &open(4, 1, 2))[4], 13);
        assert_eq!(&f.rpc(&mut s, &read(5, 1, 0, 8))[11..], b"reply");
        assert_eq!(f.rpc(&mut s, &version())[4], 101);
        assert_eq!(errno(&f.rpc(&mut s, &root(0, b"sophia-provision-v1"))), 13);
    }
    live.store(false, Ordering::Release);
    f.turn();
    assert_eq!(s.read(&mut [0]).unwrap(), 0);
    assert_eq!(f.server.connections(), 8);
}
