#![cfg(test)]
use super::*;
use sophia_protocol::pixel_ring::RingRefusedReason::{LimitPermanent, LimitReached};

const BYTES: u64 = 4096;
const TOTAL: u64 = 3 * BYTES;
fn limits() -> CopyBudget {
    CopyBudget {
        per_target: BYTES,
        total: TOTAL,
    }
}
pub(super) fn request() -> SheetRequest {
    SheetRequest {
        render_device: 0,
        filesystem: 0,
        inode: 0,
        width: 32,
        height: 32,
        reserved_bytes: BYTES,
    }
}

#[test]
fn short_reservation_spends_the_only_process_attempt() {
    let short = ImageBudget::new(TOTAL - 1);
    assert!(!Record::spent());
    assert!(matches!(
        Launch::prepare(&short, request(), limits(), |_, _| false),
        Err(Refusal::Budget)
    ));
    assert!(short.reserve(TOTAL - 1).is_ok());
    let funded = ImageBudget::new(TOTAL);
    assert!(
        matches!(
            Launch::prepare(&funded, request(), limits(), |_, _| false),
            Err(Refusal::Spent)
        ),
        "a refused reservation opened a second attempt"
    );
    assert!(Record::spent());
    assert!(funded.reserve(TOTAL).is_ok());
}

#[test]
fn possible_send_survives_retired_at_every_level() {
    let parent = ImageBudget::new(TOTAL);
    let account = parent.within(TOTAL);
    let (mut guard, record) = reserve(&account, BYTES, &limits()).unwrap();
    assert_eq!(record.retained(), 0);
    assert!(matches!(parent.reserve(1), Err(LimitReached)));
    let mut sends = 0;
    for _ in 0..2 {
        if guard.retain_source(BYTES) {
            sends += 1;
            assert_eq!(record.retained(), BYTES);
            assert!(matches!(parent.reserve(1), Err(LimitReached)));
            // No answer from the transport.
        }
    }
    assert_eq!(sends, 1);
    drop(guard);
    assert_eq!(record.retained(), BYTES);
    for level in [&account, &parent] {
        assert!(
            matches!(level.reserve(TOTAL - BYTES + 1), Err(LimitPermanent)),
            "worker retirement returned the external debit"
        );
        assert!(level.reserve(TOTAL - BYTES).is_ok());
    }
    drop(record);
    assert!(matches!(parent.reserve(TOTAL), Err(LimitPermanent)));
}

#[test]
fn actual_extent_including_padding_is_the_only_lasting_charge() {
    let account = ImageBudget::new(TOTAL);
    let (mut guard, record) = reserve(&account, BYTES, &limits()).unwrap();
    assert!(!guard.retain_source(0));
    assert!(!guard.retain_source(BYTES + 1));
    assert_eq!(record.retained(), 0);
    let actual = BYTES / 2;
    assert!(guard.retain_source(actual));
    assert!(!guard.retain_source(actual));
    drop(guard);
    assert!(account.reserve(TOTAL - actual).is_ok());
    assert!(matches!(
        account.reserve(TOTAL - actual + 1),
        Err(LimitPermanent)
    ));
}

#[test]
fn refused_before_lending_returns_only_a_confirmed_reservation() {
    let account = ImageBudget::new(TOTAL);
    let (guard, record) = reserve(&account, BYTES, &limits()).unwrap();
    assert!(matches!(account.reserve(1), Err(LimitReached)));
    drop(guard);
    assert_eq!(record.retained(), 0);
    assert!(account.reserve(TOTAL).is_ok());
    for total in [BYTES - 1, 3 * MAX + 1] {
        assert!(matches!(
            reserve(&account, BYTES, &CopyBudget { total, ..limits() }),
            Err(Refusal::Limit)
        ));
    }
}

use sophia_renderer_native_egl::exchange::{self, Clear, Layout, State, Uncertain, capture};
use sophia_wake::Wake;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(2);
struct Backing {
    guard: Debit,
    retiring: mpsc::Sender<()>,
    reply: mpsc::Receiver<()>,
}
impl Clear for Backing {
    fn layout(&self) -> Layout {
        Layout {
            width: 30,
            height: 32,
            pitch: 128,
            bytes: BYTES,
        }
    }
    fn initialize(&mut self) -> Result<u64, Uncertain> {
        Ok(self.layout().bytes)
    }
    fn retire(self) -> Result<(), Uncertain> {
        self.retiring.send(()).unwrap();
        self.reply.recv_timeout(LIMIT).unwrap();
        Ok(())
    }
}

fn settle(issued: bool) {
    let account = ImageBudget::new(TOTAL);
    let (guard, record) = reserve(&account, BYTES, &limits()).unwrap();
    let wake = Wake::new().unwrap();
    let (retiring, held) = mpsc::channel();
    let (finish, reply) = mpsc::channel();
    let (sent, first_possible_send) = mpsc::channel();
    let mut lane = capture::launch(wake.notifier(), |worker| {
        exchange::launch(
            wake.notifier(),
            BYTES,
            TOTAL,
            move || {
                Ok(Some(Backing {
                    guard,
                    retiring,
                    reply,
                }))
            },
            move |sheet, _| {
                if issued {
                    let extent = sheet.layout().bytes;
                    assert!(sheet.guard.retain_source(extent));
                    sent.send(()).unwrap();
                    assert!(!sheet.guard.retain_source(extent));
                }
                worker.refuse();
                Ok(())
            },
        )
    })
    .unwrap();
    assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    wake.clear().unwrap();
    assert!(lane.proceed());
    if issued {
        first_possible_send.recv_timeout(LIMIT).unwrap();
        assert_eq!(record.retained(), BYTES);
    }
    held.recv_timeout(LIMIT).unwrap();
    lane.visit(Instant::now());
    assert!(lane.refused());
    assert!(!lane.available());
    assert!(!lane.proceed());
    assert_eq!(lane.deadline(), None);
    lane.visit(Instant::now() + 3 * LIMIT);
    assert!(!lane.unknown());
    assert_eq!(lane.held(), TOTAL);
    assert!(matches!(account.reserve(1), Err(LimitReached)));
    finish.send(()).unwrap();
    let until = Instant::now() + LIMIT;
    while lane.clear_state(Instant::now()) != State::Retired {
        assert!(wake.wait(Some(until)).unwrap());
        wake.clear().unwrap();
    }
    assert_eq!(lane.held(), 0);
    drop(lane);
    if issued {
        assert_eq!(record.retained(), BYTES);
        assert!(matches!(
            account.reserve(TOTAL - BYTES + 1),
            Err(LimitPermanent)
        ));
        assert!(account.reserve(TOTAL - BYTES).is_ok());
    } else {
        assert_eq!(record.retained(), 0);
        assert!(account.reserve(TOTAL).is_ok());
    }
}

#[test]
fn worker_retired_cannot_return_a_possibly_lent_sheet() {
    settle(true);
}

#[test]
fn refused_and_stalled_teardown_holds_the_whole_reservation() {
    settle(false);
}

#[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
#[path = "panel_exchange_opening.rs"]
pub(super) mod opening_tests;

#[test]
fn exact_registration_after_local_retention_is_consumed_once() {
    let source = Source {
        dev: 2,
        ino: 10,
        bytes: BYTES,
    };
    for (paid, extent, expired, reply) in [
        (false, BYTES, false, true),
        (true, BYTES - 1, false, true),
        (true, BYTES, true, true),
        (true, BYTES, false, false),
        (true, BYTES, false, true),
    ] {
        let account = ImageBudget::new(TOTAL);
        let (mut debit, record) = reserve(&account, BYTES, &limits()).unwrap();
        let (tx, rx) = mpsc::channel();
        debit.registration = Some(Box::new(move |identity, _| {
            tx.send(identity).unwrap();
            reply
        }));
        if paid {
            assert!(debit.retain_source(BYTES));
        }
        let valid = paid && !expired && extent == BYTES;
        let until = Instant::now() + if expired { Duration::ZERO } else { LIMIT };
        assert_eq!(
            debit.register_source(
                Source {
                    bytes: extent,
                    ..source
                },
                until
            ),
            valid && reply
        );
        if !paid {
            assert!(debit.retain_source(BYTES));
        }
        assert!(!debit.register_source(source, Instant::now() + LIMIT));
        drop(debit);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            if valid { vec![source] } else { vec![] }
        );
        assert_eq!(record.retained(), BYTES);
        assert!(matches!(account.reserve(TOTAL), Err(LimitPermanent)));
    }
}
