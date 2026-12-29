#![cfg(test)]
use super::*;
use sophia_renderer_native_egl::exchange::{
    self, Clear, Layout, Observation, Uncertain,
    capture::{self, Capture},
};
use sophia_wake::Wake;
use std::sync::mpsc::{self, Receiver, Sender};

const LIMIT: Duration = Duration::from_secs(2);

struct Backend {
    issued: Sender<Slot>,
    finish: Receiver<Observation>,
}
impl Clear for Backend {
    fn layout(&self) -> Layout {
        Layout {
            width: 32,
            height: 32,
            pitch: 128,
            bytes: 4096,
        }
    }
    fn initialize(&mut self) -> std::result::Result<u64, Uncertain> {
        Ok(4096)
    }
    fn retire(self) -> std::result::Result<(), Uncertain> {
        Ok(())
    }
}
impl Capture for Backend {
    fn writable(&mut self, _: Slot) -> std::result::Result<bool, Uncertain> {
        Ok(true)
    }
    fn submit(&mut self, s: Slot) -> std::result::Result<(), Uncertain> {
        self.issued.send(s).map_err(|_| Uncertain)
    }
    fn inspect_copy(&mut self) -> Observation {
        self.finish
            .recv_timeout(LIMIT)
            .unwrap_or(Observation::Failed)
    }
}
struct Rig {
    c: Copies<u64>,
    wake: Wake,
    issued: Receiver<Slot>,
    finish: Sender<Observation>,
}
impl Rig {
    fn new() -> Self {
        let wake = Wake::new().unwrap();
        let (issue, issued) = mpsc::channel();
        let (finish, done) = mpsc::channel();
        let lane = capture::launch(wake.notifier(), |worker| {
            exchange::launch(
                wake.notifier(),
                4096,
                12288,
                move || {
                    Ok(Some(Backend {
                        issued: issue,
                        finish: done,
                    }))
                },
                move |driver, stop| worker.run(driver, stop),
            )
        })
        .unwrap();
        let mut c = Copies::new(lane, Timing::new(Instant::now()));
        let until = Instant::now() + LIMIT;
        assert!(wake.wait(Some(until)).unwrap());
        wake.clear().unwrap();
        assert!(c.lane.proceed());
        while !c.lane.available() {
            assert!(wake.wait(Some(until)).unwrap());
            wake.clear().unwrap();
            assert!(c.collect(Instant::now()).unwrap().is_none());
        }
        Self {
            c,
            wake,
            issued,
            finish,
        }
    }

    fn submit(&mut self, number: u64, expected: Slot) {
        assert!(
            self.c
                .submit(number, number, Instant::now())
                .unwrap()
                .is_none()
        );
        assert_eq!(self.issued.recv_timeout(LIMIT).unwrap(), expected);
        self.wake.clear().unwrap();
    }
    fn complete(&mut self) {
        self.finish.send(Observation::Complete).unwrap();
        assert!(self.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
        self.wake.clear().unwrap();
    }
    fn frame(&mut self, n: u64, slot: Slot) -> Frame {
        self.submit(n, slot);
        self.complete();
        let result = self.c.collect(Instant::now()).unwrap().unwrap();
        assert_eq!(result.token, n);
        assert_eq!(result.status, SheetOutcome::Copied);
        result.frame.unwrap()
    }
}

#[test]
fn locking_after_the_fence_but_before_the_report_cannot_show_the_old_picture() {
    let mut r = Rig::new();
    let old = r.frame(1, Slot::A);
    r.c.shown(&old, Instant::now());
    assert!(r.c.timing.deadline().is_none());
    let retained = old.clone();
    r.c.outcome(SheetOutcome::Late);
    r.submit(2, Slot::B);
    r.complete();
    r.c.lock(true, Instant::now());
    assert!(!retained.visible());
    r.c.lock(false, Instant::now());
    let result = r.c.collect(Instant::now()).unwrap().unwrap();
    assert_eq!((result.token, result.status), (2, SheetOutcome::Withdrawn));
    assert!(result.frame.is_none());
    assert_eq!(r.c.stats.streak, 1);
    assert!(r.c.timing.needs_redraw());
    r.c.timing.requested();
    r.c.shown(&old, Instant::now());
    assert!(r.c.timing.deadline().is_some());
    let fresh = r.frame(3, Slot::B);
    assert!(!old.visible());
    assert!(fresh.visible());
    assert_eq!(fresh.serial(), 3);
    r.c.shown(&fresh, Instant::now());
    assert!(r.c.timing.deadline().is_none());
    assert_eq!(r.c.stats.streak, 0);
    r.c.close();
    assert!(!fresh.visible());
}

#[test]
fn both_held_targets_return_unused_and_keep_the_debit_after_stop() {
    let mut r = Rig::new();
    let first = r.frame(1, Slot::A);
    let last = r.frame(2, Slot::B);
    assert_eq!(
        r.c.submit(3, 3, Instant::now()).unwrap(),
        Some((3, SheetOutcome::Withdrawn))
    );
    assert_eq!(r.c.stats.busy, 1);
    assert!(r.issued.try_recv().is_err());
    r.c.close();
    assert!(!first.visible() && !last.visible());
    drop(last);
    let _ = r.c.lane.clear_state(Instant::now());
    assert_eq!(r.c.lane.held(), 12288);
    drop(first);
    let end = Instant::now() + LIMIT;
    while r.c.lane.clear_state(Instant::now()) != State::Retired {
        assert!(r.wake.wait(Some(end)).unwrap());
        r.wake.clear().unwrap();
    }
    assert_eq!(r.c.lane.held(), 0);
}

#[test]
fn unknown_wins_over_a_queued_withdrawal_and_keeps_both_sides() {
    for delta in [-1i32, 0, 1] {
        let mut r = Rig::new();
        r.submit(1, Slot::A);
        let end = r.c.lane.custody_deadline().unwrap();
        let shown = if delta < 0 {
            end - Duration::from_millis(1)
        } else {
            end + Duration::from_millis(delta as u64)
        };
        r.c.timing = Timing::new(shown - Duration::from_secs(10));
        r.complete();
        let reason = r.c.collect(end + Duration::from_secs(1)).err().unwrap();
        assert_eq!(reason, if delta < 0 { "first_shown" } else { UNKNOWN });
        assert!(r.c.lane.unknown());
        assert!(r.c.pending.is_some());
        assert_eq!(r.c.stats, Statistics::default());
        // Observe the worker's terminal event as well. Reading held before
        // it runs can mask an incorrect retirement after a late owner visit.
        assert!(r.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
        assert_eq!(r.c.lane.clear_state(Instant::now()), State::Unknown);
        assert_eq!(r.c.lane.held(), 12288);
    }
}

#[test]
fn failed_fence_never_earns_a_release() {
    let mut r = Rig::new();
    r.submit(1, Slot::A);
    r.finish.send(Observation::Failed).unwrap();
    let end = Instant::now() + LIMIT;
    loop {
        assert!(r.wake.wait(Some(end)).unwrap());
        r.wake.clear().unwrap();
        match r.c.collect(Instant::now()) {
            Ok(None) => continue,
            Err(UNKNOWN) => break,
            _ => panic!("failed query settled the source"),
        }
    }
    assert!(r.c.pending.is_some());
    assert_eq!(r.c.lane.held(), 12288);
}

#[test]
fn even_a_full_output_private_picture_cannot_be_scanned_out() {
    use crate::{
        LiveCompositionPlacement, LiveDirectScanoutRefusal, LiveOwnedMixedCompositionFrame,
        LiveOwnedMixedCompositionLayer,
    };
    use sophia_engine::{DirectScanoutVerdict, HeadSamplingClass};
    use sophia_protocol::{Rect, Size, Transform};
    let mut r = Rig::new();
    let frame = r.frame(1, Slot::A);
    let placement = LiveCompositionPlacement {
        target: Rect {
            x: 0,
            y: 0,
            width: 32,
            height: 32,
        },
        clip: None,
        transform: Transform::IDENTITY,
        alpha: 1.0,
        sampling: HeadSamplingClass::Exact,
    };
    let queued = LiveOwnedMixedCompositionFrame {
        layers: vec![LiveOwnedMixedCompositionLayer::Panel {
            frame: frame.clone(),
            placement,
        }],
        direct_scanout: DirectScanoutVerdict::Eligible,
        ..Default::default()
    };
    assert!(matches!(
        queued.direct_scanout_buffer(Size {
            width: 32,
            height: 32
        }),
        Err(LiveDirectScanoutRefusal::LayerNotDmaBuf)
    ));
    drop(frame);
    r.c.lock(true, Instant::now());
    let LiveOwnedMixedCompositionLayer::Panel { frame, .. } = &queued.layers[0] else {
        panic!()
    };
    assert!(!frame.visible());
    assert!(!r.c.lane.available_for(Slot::A));
    drop(queued);
    assert!(r.c.lane.available_for(Slot::A));
}

#[test]
fn a_busy_withdrawal_requests_one_redraw_on_the_last_readers_wake() {
    let mut r = Rig::new();
    let old = r.frame(1, Slot::A);
    let held = old.clone();
    let current = r.frame(2, Slot::B);
    r.c.shown(&current, Instant::now());
    for number in 3..=4 {
        assert_eq!(
            r.c.submit(number, number, Instant::now()).unwrap(),
            Some((number, SheetOutcome::Withdrawn))
        );
    }
    drop(old);
    assert!(r.c.collect(Instant::now()).unwrap().is_none());
    assert!(!r.c.timing.needs_redraw());
    assert!(r.c.timing.deadline().is_none());
    r.wake.clear().unwrap();
    drop(held);
    assert!(r.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    assert!(r.c.collect(Instant::now()).unwrap().is_none());
    assert!(r.c.timing.needs_redraw(), "lost the static panel update");
    r.c.timing.requested();
    assert!(r.c.collect(Instant::now()).unwrap().is_none());
    assert!(!r.c.timing.needs_redraw());
    assert!(r.c.timing.deadline().is_none());
    assert_eq!(r.frame(5, Slot::A).serial(), 5);
}

#[test]
fn a_lock_supersedes_the_busy_redraw() {
    let mut r = Rig::new();
    let old = r.frame(1, Slot::A);
    let _current = r.frame(2, Slot::B);
    assert_eq!(
        r.c.submit(3, 3, Instant::now()).unwrap(),
        Some((3, SheetOutcome::Withdrawn))
    );
    r.c.lock(true, Instant::now());
    drop(old);
    assert!(r.c.collect(Instant::now()).unwrap().is_none());
    assert!(!r.c.timing.needs_redraw());
    r.c.lock(false, Instant::now());
    assert!(r.c.timing.needs_redraw());
    r.c.timing.requested();
    assert!(r.c.collect(Instant::now()).unwrap().is_none());
    assert!(!r.c.timing.needs_redraw());
}

#[test]
fn the_summary_separates_slow_cadence_from_three_consecutive_late_copies() {
    let mut r = Rig::new();
    for _ in 0..4 {
        r.c.outcome(SheetOutcome::Late);
        r.c.outcome(SheetOutcome::Withdrawn);
        r.c.outcome(SheetOutcome::Late);
        r.c.outcome(SheetOutcome::Copied);
    }
    assert_eq!(r.c.timing.expired(Instant::now()), None);
    assert_eq!(
        r.c.stats,
        Statistics {
            copied: 4,
            late: 8,
            withdrawn: 4,
            busy: 0,
            streak: 0,
            longest_streak: 2,
        }
    );
    for _ in 0..3 {
        r.c.outcome(SheetOutcome::Late);
    }
    assert_eq!(r.c.timing.expired(Instant::now()), Some("late_copies"));
    assert_eq!(
        (r.c.stats.late, r.c.stats.streak, r.c.stats.longest_streak),
        (11, 3, 3)
    );
}

const CLAIM: InitialClaim = InitialClaim {
    dev: 13,
    ino: 55,
    discovery: [7; 128],
};

fn unbound() -> (
    sophia_runtime::ShellComponentTransport,
    sophia_runtime::ContentEpochRegistry,
) {
    use std::sync::atomic::AtomicUsize;
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "sheet-preflight-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    (
        sophia_runtime::ShellComponentTransport::bind_for_supervised_uid(path, 1000).unwrap(),
        sophia_runtime::ContentEpochRegistry::new(64 << 20).unwrap(),
    )
}

#[test]
fn controller_refuses_before_handoff_and_stops_the_lane() {
    let Rig { c, wake, .. } = Rig::new();
    let (opening, _worker) = super::super::opening::channel(wake.notifier());
    let mut controller = Controller {
        presented: Default::default(),
        slots: [None, None],
        wake: wake.notifier(),
        retained: Arc::default(),
        device: super::super::tests::request(),
        opening,
        supervision: None,
        binding: None,
        initial: Initial::Opening,
        copies: Copies::new(c.lane, c.timing),
        stopped: None,
    };
    let (mut transport, mut epochs) = unbound();
    assert!(controller.worker_online());
    for _ in 0..2 {
        assert_eq!(
            controller.confirm_initial_sheet(&mut transport.connection(&mut epochs), CLAIM),
            Err("sheet_refused")
        );
        assert_eq!(controller.stopped, Some("sheet_refused"));
        assert!(!controller.worker_online());
        assert!(!controller.bound());
    }
}

#[test]
fn opening_waits_for_the_worker_and_can_only_confirm_once() {
    let (mut transport, mut epochs) = unbound();
    let mut wire = transport.connection(&mut epochs);
    let (endpoint, _side, _role, _panel) = super::super::tests::opening_tests::paired();
    let mut i = Initial::Sent(endpoint.delivery());
    assert_eq!(
        i.confirm(&mut wire, None, Worker::Pending, CLAIM),
        Ok(false)
    );
    assert!(!i.confirmed());
    assert!(i.confirm(&mut wire, None, Worker::Online, CLAIM).is_err());
    assert!(i.confirm(&mut wire, None, Worker::Pending, CLAIM).is_err());
    assert!(!i.confirmed());
    let mut confirmed = Initial::Confirmed;
    assert!(confirmed.confirmed());
    assert!(
        confirmed
            .confirm(&mut wire, None, Worker::Pending, CLAIM)
            .is_err()
    );
    assert!(!confirmed.confirmed());
}

#[test]
fn refused_or_changed_opening_cannot_recover_by_repeating() {
    let (mut transport, mut epochs) = unbound();
    let mut wire = transport.connection(&mut epochs);
    let (endpoint, _side, _role, _panel) = super::super::tests::opening_tests::paired();
    for field in 0..4 {
        let mut changed = CLAIM;
        let mut i = Initial::Sent(endpoint.delivery());
        assert_eq!(
            i.confirm(&mut wire, None, Worker::Pending, CLAIM),
            Ok(false)
        );
        let worker = match field {
            0 => {
                changed.dev += 1;
                Worker::Pending
            }
            1 => {
                changed.ino += 1;
                Worker::Pending
            }
            2 => {
                changed.discovery[86] ^= 1;
                Worker::Pending
            }
            _ => Worker::Lost,
        };
        assert!(i.confirm(&mut wire, None, worker, changed).is_err());
        assert!(i.confirm(&mut wire, None, Worker::Pending, CLAIM).is_err());
    }
}

#[test]
fn pending_issue_receipt_observes_first_show_deadline_without_an_offer() {
    let mut r = Rig::new();
    let deadline = r.c.timing.deadline().unwrap();
    assert_eq!(r.c.wait_initial(false, deadline), Err("first_shown"));
    assert!(r.issued.try_recv().is_err());
}

#[test]
fn receipt_wait_carries_only_the_unlocked_remaining_budget() {
    let mut r = Rig::new();
    let deadline = r.c.timing.deadline().unwrap();
    r.c.wait_initial(true, deadline - Duration::from_secs(1))
        .unwrap();
    assert_eq!(r.c.timing.deadline(), None);
    r.c.wait_initial(false, deadline + Duration::from_secs(2))
        .unwrap();
    assert_eq!(
        r.c.wait_initial(false, deadline + Duration::from_secs(3)),
        Err("first_shown")
    );
    assert!(r.issued.try_recv().is_err());
}
