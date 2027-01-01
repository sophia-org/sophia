#![cfg(all(
    feature = "experimental-output-bindings",
    any(feature = "test-support", feature = "experimental-panel-transfer")
))]
//! The owner supplies two destinations per source and drives journal
//! confirmation. Admission, copy, validation, reader and release are real.
use image_budget::ImageBudget;
use private_transfer::{Failure, Grant, Input, Offer, Receiver, Request, Scope, Step, Target};
use sophia_protocol::*;
use sophia_runtime::*;
use std::{
    io::{self, IoSliceMut, Read, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};
const G: ContentGrant = ContentGrant {
    connection_epoch: 7,
    content_grant_epoch: 9,
};
type Store = ContentResourceStore;
type Key = ContentResourceId;
fn k(id: u64, generation: u64) -> Key {
    Key { id, generation }
}

fn tx(n: u64) -> TransactionId {
    TransactionId::from_raw(n)
}

struct InputStream(UnixStream);
impl Input for InputStream {
    fn try_receive(&mut self, spans: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(spans)
    }
}

struct Lane {
    rx: PanelReceiver<InputStream>,
    tx: UnixStream,
    scope: Scope,
}

impl Lane {
    fn new(channel: u64, budget: &ImageBudget, engine: EngineInstance) -> Self {
        let scope = Scope {
            connection: 7,
            grant: 9,
            channel,
            target: Target::Component(SurfaceId::new(1, 1)),
        };
        let (tx, rx) = UnixStream::pair().unwrap();
        rx.set_nonblocking(true).unwrap();
        let input = Receiver::supplied(
            InputStream(rx),
            Grant {
                scope,
                max_width: 2,
                max_height: 1,
                capacity: 8,
                queue_bytes: 1024,
            },
            budget,
            |bytes| bytes.len(),
            || {},
        )
        .unwrap();
        Self {
            rx: PanelReceiver::new(input, scope, engine).unwrap(),
            tx,
            scope,
        }
    }

    fn upload(n: u64, key: Key) -> PanelUpload {
        let now = Instant::now();
        PanelUpload {
            description: ContentResourceBegin {
                grant: G,
                resource: key,
                width_px: 2,
                height_px: 1,
                rendered_scale_numerator: 1,
                rendered_scale_denominator: 1,
                pixel_format: 1,
                chunk_count: 1,
                total_bytes: 8,
            },
            transaction: tx(n),
            transfer: n,
            offer: Offer {
                layout: WindowImageLayout {
                    frame: n,
                    size: Size {
                        width: 2,
                        height: 1,
                    },
                    stride: 8,
                    format: 1,
                },
                damage: Rect {
                    x: 0,
                    y: 0,
                    width: 2,
                    height: 1,
                },
                deadline: now + Duration::from_secs(2),
            },
        }
    }

    fn finish(&mut self, s: &mut Store, n: u64, key: Key, r: Request) {
        self.tx.write_all(&r.frame.to_le_bytes()).unwrap();
        self.tx.write_all(&(r.bytes as u64).to_le_bytes()).unwrap();
        self.tx.write_all(&[n as u8; 8]).unwrap();
        assert_eq!(
            self.rx.read(s, self.scope, Instant::now()),
            Ok(Step::Complete)
        );
        assert_eq!(self.rx.publish(s, self.scope), Ok(Step::Complete));
        let event = s.take_event().unwrap();
        assert_eq!(event.transaction, tx(n));
        assert!(matches!(event.record, ShellContentRecord::ResourceStatus(x)
                if x.resource == key && x.status == 2 && x.admitted_bytes == 8));
        assert_eq!(s.lease(G, key).unwrap().cpu_bytes().unwrap(), [n as u8; 8]);
    }

    fn accept(&mut self, s: &mut Store, n: u64, key: Key) {
        let r = self
            .rx
            .start(s, Self::upload(n, key), Instant::now(), 0)
            .unwrap();
        self.finish(s, n, key, r)
    }
}

fn setup() -> (Lane, Lane, Store) {
    let mut l = ContentLimits::prototype(G);
    l.max_live_resources = 5;
    l.max_open_transfers = 2;
    l.max_resource_ids = 5;
    let b = ImageBudget::new(1024 * 1024);
    let e = EngineInstance::next().unwrap();
    (
        Lane::new(G.content_grant_epoch, &b, e),
        Lane::new(G.content_grant_epoch, &b, e),
        Store::new(l).unwrap(),
    )
}

fn bindings() -> (OutputBindings, OutputPanelTarget, OutputPanelTarget) {
    let mut t = OutputBindings::new(G).unwrap();
    let f = ContentOutputFacts {
        grant: G,
        facts_generation: 1,
        outputs: [1, 2]
            .map(|id| ContentOutputFactsEntry {
                output: ContentOutputId { id, generation: 1 },
                local_width: 1920,
                local_height: 1080,
                scale_numerator: 1,
                scale_denominator: 1,
                scale_generation: 1,
            })
            .to_vec(),
    };
    t.publish(&f, |_| OutputEligibility::Eligible, |_| true)
        .unwrap();
    let [OutputBindingRow::Bound(a), OutputBindingRow::Bound(b)] = t.snapshot().unwrap().rows[..]
    else {
        panic!()
    };
    assert_eq!((a.source, b.source), (1, 2));
    (t, target(a), target(b))
}

fn retire(s: &mut Store, id: Key) {
    s.retire(
        tx(1000 + id.id),
        &ContentResourceRetire {
            grant: G,
            resource: id,
        },
    )
    .unwrap();
    s.collect()
}

fn drain(s: &mut Store, id: Key) {
    s.collect();
    assert_eq!(
        s.confirm_isb_release(id),
        Err(ContentStoreError::Incomplete)
    );
    assert!(
        matches!(s.take_event().unwrap().record, ShellContentRecord::ResourceReleased(r)
            if r.resource == id)
    );
}

fn target(binding: OutputBindingKey) -> OutputPanelTarget {
    OutputPanelTarget {
        binding,
        allocation: ContentAllocationId {
            id: binding.output.id,
            generation: 1,
        },
        role: OutputPanelRole::Bar,
    }
}

impl Lane {
    fn admit(
        &mut self,
        s: &mut Store,
        t: &mut OutputBindings,
        site: OutputPanelTarget,
        n: u64,
        id: Key,
    ) -> Result<OutputPanelReservation, Failure> {
        self.rx
            .admit_output(s, t, site, Self::upload(n, id), Instant::now())
    }

    fn issue(
        &mut self,
        s: &mut Store,
        t: &OutputBindings,
        site: OutputPanelTarget,
        ticket: &OutputPanelReservation,
    ) -> Result<(Request, OutputBindingLoan), Failure> {
        self.rx.issue_output(s, t, site, ticket, Instant::now(), 0)
    }

    fn complete(
        &mut self,
        s: &mut Store,
        t: &mut OutputBindings,
        site: OutputPanelTarget,
        n: u64,
        id: Key,
    ) {
        let ticket = self.admit(s, t, site, n, id).unwrap();
        let (request, loan) = self.issue(s, t, site, &ticket).unwrap();
        self.finish(s, n, id, request);
        t.settle_loan(loan).unwrap();
    }
}

#[test]
fn issue_time_validation_alone_loses_the_older_offer() {
    let (mut a, mut b, mut s) = setup();
    a.accept(&mut s, 1, k(1, 1));
    b.accept(&mut s, 2, k(2, 1));
    a.accept(&mut s, 3, k(3, 1));
    let held = s.lease(G, k(1, 1)).unwrap();
    retire(&mut s, k(1, 1));
    let waiting = Lane::upload(4, k(4, 1));
    assert_eq!(
        a.rx.start(&mut s, waiting.clone(), Instant::now(), 0),
        Err(Failure::Busy)
    );
    b.accept(&mut s, 5, k(5, 1));
    drop(held);
    drain(&mut s, k(1, 1));
    s.confirm_isb_release(k(1, 1)).unwrap();
    assert_eq!(
        a.rx.start(&mut s, waiting, Instant::now(), 0),
        Err(Failure::Stale)
    );
}

#[test]
fn b_issues_first_while_a_waits_for_a_reader_then_the_journal() {
    let (mut a, mut b, mut s) = setup();
    let (mut t, ka, kb) = bindings();
    a.complete(&mut s, &mut t, ka, 1, k(1, 1));
    b.complete(&mut s, &mut t, kb, 2, k(2, 1));
    a.complete(&mut s, &mut t, ka, 3, k(3, 1));
    let held = s.lease(G, k(1, 1)).unwrap().into_cpu().ok().unwrap();
    retire(&mut s, k(1, 1));
    let before = s.usage();
    let four = a.admit(&mut s, &mut t, ka, 4, k(4, 1)).unwrap();
    assert_eq!(a.issue(&mut s, &t, ka, &four), Err(Failure::Busy));
    assert_eq!(s.usage(), before);
    b.complete(&mut s, &mut t, kb, 5, k(5, 1));
    assert_eq!(held.bytes(), [1; 8]);
    drop(held);
    drain(&mut s, k(1, 1));
    assert_eq!(a.issue(&mut s, &t, ka, &four), Err(Failure::Busy));
    s.confirm_isb_release(k(1, 1)).unwrap();
    let (request, loan) = a.issue(&mut s, &t, ka, &four).unwrap();
    assert_eq!(a.issue(&mut s, &t, ka, &four), Err(Failure::Stale));
    assert_eq!(a.rx.cancel_output(&mut s, &four), Err(Failure::Stale));
    a.finish(&mut s, 4, k(4, 1), request);
    t.settle_loan(loan).unwrap();
    assert_eq!(s.lease(G, k(5, 1)).unwrap().cpu_bytes().unwrap(), [5; 8]);
}

#[test]
fn cancellation_spends_only_the_exact_generation_and_keeps_the_target() {
    let (mut a, mut b, mut s) = setup();
    let (mut t, ka, kb) = bindings();
    let old = a.admit(&mut s, &mut t, ka, 1, k(4, 1)).unwrap();
    b.complete(&mut s, &mut t, kb, 2, k(5, 1));
    assert_eq!(b.rx.cancel_output(&mut s, &old), Err(Failure::Stale));
    let loan = a.rx.cancel_output(&mut s, &old).unwrap();
    assert_eq!(a.rx.cancel_output(&mut s, &old), Err(Failure::Stale));
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 3, k(4, 2)).err(),
        Some(Failure::Busy)
    );
    t.settle_loan(loan).unwrap();
    for id in [k(4, 1), k(4, 3), k(3, 1)] {
        assert_eq!(
            a.admit(&mut s, &mut t, ka, 3, id).err(),
            Some(Failure::Stale)
        );
    }
    assert_eq!(
        b.admit(&mut s, &mut t, kb, 3, k(4, 2)).err(),
        Some(Failure::Stale)
    );
    let popout = OutputPanelTarget {
        role: OutputPanelRole::Popout,
        ..ka
    };
    assert_eq!(
        a.admit(&mut s, &mut t, popout, 3, k(4, 2)).err(),
        Some(Failure::Stale)
    );
    assert_eq!(
        s.begin_isb(tx(3), Lane::upload(3, k(4, 2)).description, 0),
        Err(ContentStoreError::Stale)
    );
    let next = a.admit(&mut s, &mut t, ka, 3, k(4, 2)).unwrap();
    assert_eq!(a.issue(&mut s, &t, ka, &old), Err(Failure::Stale));
    assert_eq!(a.rx.cancel_output(&mut s, &old), Err(Failure::Stale));
    let (request, loan) = a.issue(&mut s, &t, ka, &next).unwrap();
    a.finish(&mut s, 3, k(4, 2), request);
    t.settle_loan(loan).unwrap();
    assert_eq!(s.lease(G, k(5, 1)).unwrap().cpu_bytes().unwrap(), [2; 8]);
}

#[test]
fn failed_admission_and_mismatched_issue_do_not_spend_anything() {
    let (mut a, mut b, mut s) = setup();
    let (mut t, ka, kb) = bindings();
    let mut wrong = ka;
    wrong.binding.binding_generation += 1;
    assert_eq!(
        a.admit(&mut s, &mut t, wrong, 1, k(9, 1)).err(),
        Some(Failure::Stale)
    );
    let mut malformed = Lane::upload(1, k(9, 1));
    malformed.description.chunk_count = 2;
    assert_eq!(
        a.rx.admit_output(&mut s, &mut t, ka, malformed, Instant::now())
            .err(),
        Some(Failure::Invalid)
    );
    let waiting = b.admit(&mut s, &mut t, kb, 1, k(9, 1)).unwrap();
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 1, k(10, 1)).err(),
        Some(Failure::Stale)
    );
    let other = a.admit(&mut s, &mut t, ka, 2, k(10, 1)).unwrap();
    let mut shifted = kb;
    shifted.allocation.generation += 1;
    for bad in [
        ka,
        shifted,
        OutputPanelTarget {
            role: OutputPanelRole::Overlay,
            ..kb
        },
    ] {
        assert_eq!(b.issue(&mut s, &t, bad, &waiting), Err(Failure::Stale));
    }
    let (other_bindings, _, _) = bindings();
    assert_eq!(
        b.issue(&mut s, &other_bindings, kb, &waiting),
        Err(Failure::Stale)
    );
    let (_, _, mut twin) = setup();
    assert_eq!(b.issue(&mut twin, &t, kb, &waiting), Err(Failure::Stale));
    assert_eq!(b.issue(&mut s, &t, kb, &other), Err(Failure::Stale));
    let (request, loan) = b.issue(&mut s, &t, kb, &waiting).unwrap();
    b.finish(&mut s, 1, k(9, 1), request);
    t.settle_loan(loan).unwrap();
    t.disconnect();
    assert_eq!(a.issue(&mut s, &t, ka, &other), Err(Failure::Stale));
    t.settle_loan(a.rx.cancel_output(&mut s, &other).unwrap())
        .unwrap();
}

#[test]
fn retained_name_waits_through_release_and_can_advance_only_once() {
    let (mut a, _, mut s) = setup();
    let (mut t, ka, _) = bindings();
    a.complete(&mut s, &mut t, ka, 1, k(1, 1));
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 2, k(1, 2)).err(),
        Some(Failure::Busy)
    );
    retire(&mut s, k(1, 1));
    drain(&mut s, k(1, 1));
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 2, k(1, 2)).err(),
        Some(Failure::Busy)
    );
    s.confirm_isb_release(k(1, 1)).unwrap();
    assert!(s.quiescent());
    let ticket = a.admit(&mut s, &mut t, ka, 2, k(1, 2)).unwrap();
    assert!(!s.quiescent());
    s.revoke();
    assert_eq!(a.issue(&mut s, &t, ka, &ticket), Err(Failure::Stale));
    t.settle_loan(a.rx.cancel_output(&mut s, &ticket).unwrap())
        .unwrap();
    assert!(s.quiescent());
}

#[test]
fn refusal_at_the_name_limit_leaves_the_offer_available_to_the_sibling() {
    let (mut a, mut b, _) = setup();
    let mut limits = ContentLimits::prototype(G);
    limits.max_live_resources = 2;
    limits.max_resource_ids = 2;
    let mut s = Store::new(limits).unwrap();
    let (mut t, ka, kb) = bindings();
    let a1 = a.admit(&mut s, &mut t, ka, 1, k(1, 1)).unwrap();
    let b2 = b.admit(&mut s, &mut t, kb, 2, k(2, 1)).unwrap();
    t.settle_loan(a.rx.cancel_output(&mut s, &a1).unwrap())
        .unwrap();
    t.settle_loan(b.rx.cancel_output(&mut s, &b2).unwrap())
        .unwrap();
    assert_eq!(
        a.admit(&mut s, &mut t, ka, 3, k(3, 1)).err(),
        Some(Failure::Budget)
    );
    b.complete(&mut s, &mut t, kb, 3, k(2, 2));
    a.complete(&mut s, &mut t, ka, 4, k(1, 2));
}

#[path = "support/two_bar_budget.rs"]
mod two_bar_budget;

#[path = "support/output_allocations.rs"]
mod output_allocations;

#[test]
fn issue_starts_a_fresh_two_second_copy_without_extending_the_wait() {
    let (mut a, mut b, mut s) = setup();
    let (mut t, ka, kb) = bindings();
    let start = Instant::now();
    let wait_end = start + Duration::from_secs(2);
    let mut offer = Lane::upload(1, k(1, 1));
    offer.offer.deadline = wait_end;
    let ticket = a.rx.admit_output(&mut s, &mut t, ka, offer, start).unwrap();
    let mut late = Lane::upload(2, k(2, 1));
    late.offer.deadline = wait_end;
    let expired = b.rx.admit_output(&mut s, &mut t, kb, late, start).unwrap();
    let issued = wait_end - Duration::from_millis(1);
    a.rx.issue_output(&mut s, &t, ka, &ticket, issued, 1999)
        .unwrap();
    assert_eq!(
        b.rx.issue_output(&mut s, &t, kb, &expired, wait_end, 2000)
            .err(),
        Some(Failure::Deadline)
    );
    let cancelled = b.rx.cancel_output(&mut s, &expired).unwrap();
    t.settle_loan(cancelled).unwrap();
    let due = issued + Duration::from_secs(2);
    assert_eq!(a.rx.read(&mut s, a.scope, wait_end), Ok(Step::Waiting));
    assert_eq!(
        a.rx.read(&mut s, a.scope, due - Duration::from_nanos(1)),
        Ok(Step::Waiting)
    );
    assert_eq!(a.rx.read(&mut s, a.scope, due), Err(Failure::Deadline));
    assert!(!s.output_drained(&t, ka.binding));
}
