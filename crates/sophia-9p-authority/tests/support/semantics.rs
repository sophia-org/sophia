//! Independent producer and recipient connections to the private semantic role.
use super::*;
use sophia_9p_authority::{
    driver::Target,
    semantics::{Scope, SemanticService},
};
use sophia_protocol::SurfaceId;

fn scope(activate: bool) -> Scope {
    let mut recipient = admission(2);
    recipient.namespace.id = NamespaceId::from_raw(4);
    Scope {
        lease: 7,
        target: Target {
            application: admission(1),
            surface: SurfaceId::new(1, 1),
        },
        recipient,
        activate,
        expires: Instant::now() + Duration::from_secs(15),
    }
}

const PRODUCER: usize = 0;
const RECIPIENT: usize = 1;

fn record(kind: u8, checked: u8, enabled: u8, revision: u64) -> [u8; 24] {
    let mut bytes = [0; 24];
    bytes[..3].copy_from_slice(&[kind, checked, enabled]);
    bytes[8] = 7;
    bytes[16..].copy_from_slice(&revision.to_le_bytes());
    bytes
}

fn write(data: &[u8]) -> Vec<u8> {
    io_request(118, 1, data.len() as u32, data)
}

fn read() -> Vec<u8> {
    io_request(116, 1, 24, &[])
}

struct Trial {
    owner: SemanticService,
    scope: Scope,
    peers: [UnixStream; 2],
}

impl Trial {
    fn new(activate: bool) -> Self {
        let scope = scope(activate);
        let (p, producer) = UnixStream::pair().unwrap();
        let (r, recipient) = UnixStream::pair().unwrap();
        for c in [&p, &r] {
            c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        }
        Self {
            owner: SemanticService::start(scope, producer, recipient).unwrap(),
            scope,
            peers: [p, r],
        }
    }
    fn call(&mut self, peer: usize, wire: &[u8], errno: u32) -> Vec<u8> {
        let c = &mut self.peers[peer];
        c.write_all(wire).unwrap();
        for _ in 0..2 {
            assert!(self.owner.turn(Some(self.scope)).unwrap());
        }
        let mut h = [0; 7];
        c.read_exact(&mut h).unwrap();
        let mut data = vec![0; u32::from_le_bytes(h[..4].try_into().unwrap()) as usize - 7];
        c.read_exact(&mut data).unwrap();
        if errno != 0 {
            assert_eq!(h[4], RLERROR);
            assert_eq!(data, errno.to_le_bytes());
        } else {
            assert_eq!(h[4], wire[4] + 1, "reply {data:?}");
            if wire[4] == 118 {
                assert_eq!(data, 24u32.to_le_bytes());
            }
        }
        data
    }
    fn open(&mut self, peer: usize) {
        let names = ["offers-v1", "semantics-v1"];
        self.call(peer, &tversion(), 0);
        self.call(peer, &tattach(0, b"", b"other", 0), 13);
        self.call(peer, &tattach(0, b"", b"", 0), 0);
        self.call(peer, &tattach(2, b"", b"", 0), 16);
        self.call(peer, &walk(0, 1, &[names[1 - peer]]), 2);
        self.call(peer, &walk(0, 1, &[names[peer]]), 0);
        self.call(peer, &tlopen(1, 0), 13);
        self.call(peer, &tlopen(1, 2), 0);
    }
    fn ready(activate: bool) -> Self {
        let mut trial = Self::new(activate);
        trial.open(PRODUCER);
        trial.open(RECIPIENT);
        trial
    }
    fn expect(&mut self, peer: usize, expected: [u8; 24]) {
        let data = self.call(peer, &read(), 0);
        assert_eq!(data[..4], 24u32.to_le_bytes());
        assert_eq!(data[4..], expected);
    }
}

#[test]
fn only_current_opted_in_state_is_visible_and_activation_needs_both_permissions() {
    for allow in [false, true] {
        let mut t = Trial::ready(allow);
        t.call(RECIPIENT, &read(), 11);
        t.call(PRODUCER, &write(&record(1, 0, 0, 1)), 0);
        t.call(RECIPIENT, &write(&record(2, 0, 0, 1)), 13);
        for revision in 2..=257 {
            t.call(PRODUCER, &write(&record(1, 1, 1, revision)), 0);
        }
        t.expect(RECIPIENT, record(1, 1, u8::from(allow), 257));
        t.call(
            RECIPIENT,
            &write(&record(2, 0, 0, 257)),
            if allow { 0 } else { 13 },
        );
        if allow {
            t.expect(PRODUCER, record(2, 0, 0, 257));
        } else {
            t.call(PRODUCER, &read(), 11);
        }
    }
}

#[test]
fn a_new_snapshot_cancels_the_action_and_completion_cannot_be_reused() {
    let mut t = Trial::ready(true);
    let request = record(2, 0, 0, 1);
    let completed = record(3, 1, 1, 2);
    t.call(PRODUCER, &write(&record(1, 0, 1, 1)), 0);
    t.call(RECIPIENT, &write(&request), 0);
    t.call(RECIPIENT, &write(&request), 11);
    t.call(PRODUCER, &write(&completed), 116);
    t.expect(PRODUCER, request);
    t.call(PRODUCER, &write(&record(1, 0, 1, 2)), 0);
    t.call(PRODUCER, &write(&completed), 116);
    t.call(PRODUCER, &write(&record(3, 1, 1, 3)), 116);
    t.call(RECIPIENT, &write(&request), 116);
    t.call(PRODUCER, &read(), 11);
    let next = record(2, 0, 0, 2);
    t.call(RECIPIENT, &write(&next), 0);
    t.expect(PRODUCER, next);
    t.call(PRODUCER, &write(&record(3, 0, 1, 3)), 22);
    t.call(PRODUCER, &write(&record(3, 1, 1, 3)), 0);
    t.call(PRODUCER, &write(&record(3, 1, 1, 3)), 116);
    t.expect(RECIPIENT, record(1, 1, 1, 3));
}

#[test]
fn malformed_publications_do_not_create_state() {
    let mut t = Trial::ready(true);
    let first = record(1, 1, 1, 1);
    for (i, n) in [
        (0, 2),
        (0, 5),
        (1, 2),
        (2, 2),
        (3, 1),
        (7, 1),
        (8, 8),
        (16, 2),
    ] {
        let mut bad = first;
        bad[i] = n;
        t.call(PRODUCER, &write(&bad), if i >= 8 { 116 } else { 22 });
    }
    t.call(PRODUCER, &write(&first[..23]), 22);
    t.call(PRODUCER, &write(&[0; 25]), 22);
    t.call(RECIPIENT, &write(&first), 22);
    t.call(RECIPIENT, &read(), 11);
    t.call(PRODUCER, &write(&first), 0);
    t.call(RECIPIENT, &write(&record(2, 1, 0, 1)), 22);
    t.expect(RECIPIENT, first);
    t.call(PRODUCER, &read(), 11);
}

#[test]
fn loss_or_replacement_discards_even_a_waiting_completion() {
    for case in 0..5 {
        let mut t = Trial::ready(true);
        t.call(PRODUCER, &write(&record(1, 0, 1, 1)), 0);
        t.call(RECIPIENT, &write(&record(2, 0, 0, 1)), 0);
        t.expect(PRODUCER, record(2, 0, 0, 1));
        t.peers[PRODUCER]
            .write_all(&write(&record(3, 1, 1, 2)))
            .unwrap();
        let mut changed = t.scope;
        match case {
            0 => (),
            1 => changed.target.surface = SurfaceId::new(1, 2),
            2 => changed.lease += 1,
            3 => changed.recipient.namespace.id = NamespaceId::from_raw(5),
            _ => changed.activate = false,
        }
        assert!(!t.owner.turn((case != 0).then_some(changed)).unwrap());
        assert!(!t.owner.turn(Some(t.scope)).unwrap());
        for mut c in t.peers {
            match c.read(&mut [0; 1]) {
                Ok(0) => (),
                Err(e) if e.kind() == ErrorKind::ConnectionReset => (),
                other => panic!("retained stream after loss: {other:?}"),
            }
        }
    }
}

#[test]
fn clunk_or_disconnect_ends_only_that_lease() {
    let mut other = Trial::ready(true);
    for peer in [PRODUCER, RECIPIENT] {
        for clunk in [true, false] {
            let mut t = Trial::ready(true);
            if clunk {
                t.peers[peer]
                    .write_all(&frame(120, &1u32.to_le_bytes()))
                    .unwrap();
            } else {
                t.peers[peer].shutdown(std::net::Shutdown::Both).unwrap();
            }
            assert!((0..3).any(|_| !t.owner.turn(Some(t.scope)).unwrap()));
            assert!(!t.owner.turn(Some(t.scope)).unwrap());
            other.call(RECIPIENT, &read(), 11);
        }
    }
}
#[test]
fn invalid_admission_and_expiry_fail_closed() {
    let original = scope(true);
    let mut same_namespace = original;
    same_namespace.recipient.namespace = original.target.application.namespace;
    let mut same_client = original;
    same_client.recipient.client_id = original.target.application.client_id;
    let mut invalid = original;
    invalid.target.surface = SurfaceId::INVALID;
    let mut stale = original;
    stale.recipient.auth_provenance.session_generation += 1;
    for bad in [
        same_client,
        same_namespace,
        invalid,
        stale,
        Scope {
            lease: 0,
            ..original
        },
        Scope {
            lease: u64::MAX,
            ..original
        },
        Scope {
            expires: Instant::now(),
            ..original
        },
    ] {
        let (p, r) = UnixStream::pair().unwrap();
        assert!(SemanticService::start(bad, p, r).is_err());
    }
    let mut t = Trial::ready(true);
    t.call(PRODUCER, &write(&record(1, 0, 1, 1)), 0);
    t.call(RECIPIENT, &write(&record(2, 0, 0, 1)), 0);
    t.expect(PRODUCER, record(2, 0, 0, 1));
    std::thread::sleep(Duration::from_secs(2));
    assert!(!t.owner.turn(Some(t.scope)).unwrap());
}
