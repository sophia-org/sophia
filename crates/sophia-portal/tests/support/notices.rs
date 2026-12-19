#![cfg(test)]
//! Exercise the coordinator with supplied issuer grants and a scoped display.
use super::*;
use sophia_portal_protocol::notification::Notice;
use sophia_protocol::{NamespaceCapabilities, NamespaceContext, NamespaceProfile};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Policy {
    deny: AtomicBool,
    missing: AtomicBool,
}

impl PortalPolicy for Policy {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        let cap = PortalTransferKind::Notification.capability();
        let caps = if self.missing.load(Ordering::Acquire) {
            NamespaceCapabilities::NONE
        } else if id.raw() == 42 {
            NamespaceCapabilities::NONE.with_request(cap)
        } else {
            NamespaceCapabilities::NONE.with_publish(cap)
        };
        NamespaceContext::new(id, NamespaceProfile::Confined, caps)
    }
    fn allow(&self, q: &PortalRequest) -> bool {
        q.transfer.target_namespace.raw() == 42
            && q.transfer.kind == PortalTransferKind::Notification
            && !self.deny.load(Ordering::Acquire)
    }
}

fn setup() -> (Arc<Desk>, Arc<Policy>) {
    let p = Arc::new(Policy::default());
    let d = Desk::new(
        NamespaceId::from_raw(42),
        p.clone(),
        PortalExecutionFence::default(),
        17.try_into().unwrap(),
    )
    .unwrap();
    (d, p)
}
fn grant(
    d: &Arc<Desk>,
    ns: u64,
    g: u64,
    live: impl Fn() -> bool + Send + Sync + 'static,
) -> Arc<Grant> {
    let role = if ns == 42 {
        Role::Presenter
    } else {
        Role::Sender
    };
    d.bind(role, NamespaceId::from_raw(ns), g.try_into().unwrap(), live)
        .unwrap()
        .notifications
        .unwrap()
}
fn sender(d: &Arc<Desk>, ns: u64) -> Opened {
    grant(d, ns, 18, || true).open(2).unwrap()
}
fn edge(d: &Arc<Desk>) -> Opened {
    grant(d, 42, 19, || true).open(0).unwrap()
}
fn item(generation: u64) -> Publication {
    Publication {
        id: Identity {
            grant: 18,
            number: 77,
            generation,
        },
        notice: Notice {
            urgency: 2,
            summary: "<b>Approve</b>".into(),
            body: "untrusted".into(),
            actions: vec!["Later".into(), "Show".into()],
        },
    }
}
fn post(s: &mut Opened, g: u64) -> Result<u32, Errno> {
    s.write(0, &item(g).encode().unwrap())
}
fn wait<T>(mut get: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(4);
    loop {
        if let Some(value) = get() {
            return value;
        }
        assert!(Instant::now() < end, "notification coordinator stalled");
        std::thread::yield_now();
    }
}
fn read(o: &mut Opened) -> Vec<u8> {
    wait(|| match o.read(0, READ_BYTES) {
        Err(Errno::EAGAIN) => None,
        other => Some(other.unwrap()),
    })
}
fn shown(p: &mut Opened) -> Display {
    let display = Display::decode(&read(p)).unwrap();
    p.deliver(display.ticket, || ()).unwrap();
    display
}
fn result(s: &mut Opened, g: u64) -> Outcome {
    let outcome = Outcome::decode(&read(s), item(g).id, 2).unwrap();
    s.deliver(g, || ()).unwrap();
    assert_eq!(s.read(0, READ_BYTES), Err(Errno::ESTALE));
    outcome
}
fn action(d: &Desk, p: &Display, index: u16) -> Option<Action> {
    let (id, g, a) = p.target(index).unwrap();
    d.action(id, g, a)
}

#[test]
fn replacement_retires_the_buffered_reply_and_in_flight_action() {
    let (d, _) = setup();
    let mut p = edge(&d);
    let mut s = sender(&d, 41);
    post(&mut s, 1).unwrap();
    let first = Display::decode(&read(&mut p)).unwrap();
    assert_eq!((first.source, first.generation, first.grant), (41, 1, 19));
    assert_eq!(first.notice, item(1).notice);
    {
        let q = d.queue.lock().unwrap();
        let entry = q.entries.front().unwrap();
        let lease = entry.lease.as_ref().unwrap();
        assert!(lease.grant().deadline_msec >= entry.expires);
    }
    assert!(action(&d, &first, 1).is_none());
    p.deliver(first.ticket, || ()).unwrap();
    let old = action(&d, &first, 1).unwrap();
    assert_eq!(post(&mut s, 3), Err(Errno::ESTALE));
    post(&mut s, 2).unwrap();
    assert_eq!(
        p.deliver(first.ticket, || panic!("stale bytes")),
        Err::<(), _>(Errno::ESTALE)
    );
    old.consumed();
    let new = shown(&mut p);
    assert!(new.ticket > first.ticket);
    assert_eq!(new.generation, 2);
    assert!(action(&d, &first, 1).is_none());
    let (id, g, a) = new.target(2).unwrap();
    for (tid, generation, act) in [(id, g + 1, a), (id, g, 1), (id + 1, g, 3), (id - 2, g, 0)] {
        assert!(d.action(tid, generation, act).is_none());
    }
    assert_eq!(s.read(0, READ_BYTES), Err(Errno::EAGAIN));
    let chosen = action(&d, &new, 2).unwrap();
    let late = action(&d, &new, DISMISS).unwrap();
    chosen.consumed();
    late.consumed();
    assert_eq!(post(&mut s, 3), Err(Errno::ESTALE));
    assert_eq!(result(&mut s, 2), Outcome::Activated(2));
    assert_eq!(p.read(0, READ_BYTES), Err(Errno::EAGAIN));
}

#[test]
fn a_presented_action_never_competes_with_a_file_poll() {
    let (d, _) = setup();
    let mut p = edge(&d);
    let mut s = sender(&d, 41);
    post(&mut s, 1).unwrap();
    let display = shown(&mut p);
    {
        let _poll = d.queue.lock().unwrap();
        action(&d, &display, 2)
            .expect("published edge target")
            .consumed();
    }
    assert_eq!(result(&mut s, 1), Outcome::Activated(2));
}

#[test]
fn sender_and_presenter_are_one_open_and_directional() {
    let (d, _) = setup();
    for (role, ns) in [(Role::Presenter, 41), (Role::Sender, 42)] {
        assert!(
            d.bind(
                role,
                NamespaceId::from_raw(ns),
                18.try_into().unwrap(),
                || true
            )
            .is_err()
        );
    }
    let g = grant(&d, 42, 1, || true);
    assert!(matches!(g.open(2), Err(Errno::EACCES)));
    let mut p = g.open(0).unwrap();
    assert!(matches!(
        grant(&d, 42, 2, || true).open(0),
        Err(Errno::EAGAIN)
    ));
    assert_eq!(post(&mut p, 1), Err(Errno::EACCES));
    assert_eq!(p.read(1, READ_BYTES), Err(Errno::EINVAL));
    assert_eq!(p.read(0, READ_BYTES - 1), Err(Errno::EINVAL));
    let h = grant(&d, 41, 18, || true);
    assert!(matches!(h.open(0), Err(Errno::EACCES)));
    let mut s = h.open(2).unwrap();
    let mut b = item(1).encode().unwrap();
    b[8] = 17;
    assert_eq!(s.write(0, &b), Err(Errno::EACCES));
    b[8] = 18;
    for bad in [
        &[0xff][..],
        "\u{202e}".as_bytes(),
        "\u{200b}".as_bytes(),
        &[0][..],
    ] {
        let mut invalid = b.clone();
        invalid[34..34 + bad.len()].copy_from_slice(bad);
        assert_eq!(s.write(0, &invalid), Err(Errno::EINVAL));
    }
    assert_eq!(s.write(1, &b), Err(Errno::EINVAL));
    b.push(1);
    assert_eq!(s.write(0, &b), Err(Errno::EINVAL));
    assert_eq!(p.read(0, READ_BYTES), Err(Errno::EAGAIN));
    post(&mut s, 1).unwrap();
    let display = shown(&mut p);
    action(&d, &display, DISMISS).unwrap().consumed();
    assert_eq!(result(&mut s, 1), Outcome::Dismissed);
    drop((s, p));
    assert!(matches!(g.open(0), Err(Errno::ESTALE)));
    assert!(matches!(h.open(2), Err(Errno::ESTALE)));
}

#[test]
fn every_retirement_cuts_off_a_buffered_read_and_an_old_activation() {
    for reason in [
        "lock",
        "policy",
        "direction",
        "sender",
        "clunk",
        "presenter",
        "reconnect",
        "expired",
    ] {
        let (d, policy) = setup();
        let source = Arc::new(AtomicBool::new(true));
        let owner = Arc::new(AtomicBool::new(true));
        let (a, b) = (source.clone(), owner.clone());
        let mut p = grant(&d, 42, 19, move || b.load(Ordering::Acquire))
            .open(0)
            .unwrap();
        let mut s = grant(&d, 41, 18, move || a.load(Ordering::Acquire))
            .open(2)
            .unwrap();
        post(&mut s, 1).unwrap();
        let first = shown(&mut p);
        let done = d
            .queue
            .lock()
            .unwrap()
            .entries
            .front()
            .unwrap()
            .result
            .clone();
        let old = action(&d, &first, 2).unwrap();
        match reason {
            "lock" => {
                d.fence.block();
                d.fence.unblock()
            }
            "policy" => policy.deny.store(true, Ordering::Release),
            "direction" => policy.missing.store(true, Ordering::Release),
            "sender" => source.store(false, Ordering::Release),
            "presenter" => owner.store(false, Ordering::Release),
            "expired" => d.queue.lock().unwrap().entries.front_mut().unwrap().expires = 0,
            "clunk" => drop(s),
            _ => {
                drop(p);
                p = edge(&d);
            }
        }
        old.consumed();
        assert_eq!(
            p.deliver(first.ticket, || panic!("retired")),
            Err::<(), _>(Errno::ESTALE),
            "{reason}"
        );
        p.expire();
        assert!(p.read(0, READ_BYTES).is_err(), "{reason}");
        if matches!(reason, "expired" | "reconnect" | "presenter") {
            assert_eq!(done.get(), Some(&Outcome::Expired))
        } else {
            assert_ne!(done.get(), Some(&Outcome::Activated(2)));
        }
    }
}

#[test]
fn coordinator_refusal_precedes_any_disclosure() {
    for reason in ["policy", "direction", "no presenter"] {
        let (d, policy) = setup();
        let mut p = (reason != "no presenter").then(|| edge(&d));
        policy
            .missing
            .store(reason == "direction", Ordering::Release);
        policy.deny.store(reason == "policy", Ordering::Release);
        let mut s = sender(&d, 41);
        post(&mut s, 1).unwrap();
        assert_eq!(result(&mut s, 1), Outcome::Refused);
        assert!(d.queue.lock().unwrap().entries.is_empty());
        if let Some(p) = p.as_mut() {
            assert_eq!(p.read(0, READ_BYTES), Err(Errno::EAGAIN));
        }
    }
}

#[test]
fn sixteen_senders_keep_order_under_pressure_and_a_replacement_moves_last() {
    let (d, _) = setup();
    let mut p = edge(&d);
    let mut senders = Vec::new();
    for ns in 1..=16 {
        let mut s = sender(&d, ns);
        post(&mut s, 1).unwrap();
        senders.push(s);
    }
    let mut excess = sender(&d, 17);
    post(&mut excess, 1).unwrap();
    assert_eq!(result(&mut excess, 1), Outcome::Refused);
    post(&mut senders[0], 2).unwrap();
    let mut previous = 0;
    for ns in (2..=16).chain([1]) {
        let display = shown(&mut p);
        assert!(display.ticket > previous);
        previous = display.ticket;
        assert_eq!(display.source, ns);
        assert_eq!(display.generation, if ns == 1 { 2 } else { 1 });
        action(&d, &display, DISMISS).unwrap().consumed();
        assert_eq!(
            result(&mut senders[ns as usize - 1], display.generation),
            Outcome::Dismissed
        );
    }
    assert_eq!(p.read(0, READ_BYTES), Err(Errno::EAGAIN));
}

#[test]
fn another_grant_cannot_displace_a_live_sender_in_the_same_namespace() {
    let (d, _) = setup();
    let mut p = edge(&d);
    let mut s = sender(&d, 41);
    post(&mut s, 1).unwrap();
    let mut other = grant(&d, 41, 20, || true).open(2).unwrap();
    let mut b = item(1);
    b.id.grant = 20;
    other.write(0, &b.encode().unwrap()).unwrap();
    assert_eq!(
        Outcome::decode(&read(&mut other), b.id, 2),
        Ok(Outcome::Refused)
    );
    post(&mut s, 2).unwrap();
    let display = shown(&mut p);
    assert_eq!(display.generation, 2);
    drop(s);
    assert_eq!(p.read(0, READ_BYTES), Err(Errno::EAGAIN));
}

#[test]
fn rate_window_and_collection_deadline_start_at_submission() {
    let (d, _) = setup();
    let _p = edge(&d);
    let first = grant(&d, 41, 18, || true);
    let next = grant(&d, 41, 21, || true);
    let mut q = d.queue.lock().unwrap();
    let submit = |q: &mut Queue, sender: &Grant, generation, now| {
        let mut publication = item(generation);
        publication.id.grant = sender.generation();
        let done = Arc::default();
        let t = q
            .post(&sender.scope, publication, 64, Arc::clone(&done), now)
            .unwrap();
        (t, done)
    };
    assert!(submit(&mut q, &first, 1, 200).0.is_some());
    assert!(submit(&mut q, &first, 2, 201).0.is_some());
    q.expire(1, 1199);
    assert_eq!(
        submit(&mut q, &first, 3, 1199).1.get(),
        Some(&Outcome::Refused)
    );
    assert!(q.entries.is_empty());
    assert_eq!(
        submit(&mut q, &next, 1, 1199).1.get(),
        Some(&Outcome::Refused)
    );
    q.expire(1, 1200);
    let (t, result) = submit(&mut q, &next, 1, 1200);
    assert!(t.is_some());
    q.expire(1, 3199);
    assert!(result.get().is_none());
    q.expire(1, 3200);
    assert_eq!(result.get(), Some(&Outcome::Refused));
    assert!(q.entries.is_empty());
}
