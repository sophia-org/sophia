#![cfg(all(target_os = "linux", feature = "experimental-panel-exchange"))]
use sophia_renderer_native_egl::exchange::*;
use sophia_wake::Wake;
use std::{
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(2);
const BYTES: u64 = 4096;

fn layout() -> Layout {
    Layout {
        width: 31,
        height: 3,
        pitch: 128,
        bytes: BYTES,
    }
}

// Non-Send by design. Nothing except the owner of this thread touches the backing.
struct Sheet {
    pixels: Rc<Vec<u8>>,
    polls: Receiver<Observation>,
    stages: Sender<(&'static str, ThreadId)>,
    coverage: u64,
    teardown: Receiver<()>,
}
impl Sheet {
    fn stage(&self, name: &'static str) {
        let _ = self.stages.send((name, thread::current().id()));
    }
}
impl Clear for Sheet {
    fn retire(self) -> Result<(), Uncertain> {
        drop(self);
        Ok(())
    }
    fn layout(&self) -> Layout {
        layout()
    }
    fn initialize(&mut self) -> Result<u64, Uncertain> {
        Rc::get_mut(&mut self.pixels).unwrap()[..self.coverage as usize].fill(0);
        self.stage("initializing");
        if self.polls.recv_timeout(2 * LIMIT) == Ok(Observation::Complete) {
            Ok(self.coverage)
        } else {
            Err(Uncertain)
        }
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        self.stage("dropping");
        let _ = self.teardown.recv_timeout(LIMIT);
        self.stage("dropped");
    }
}

struct Fixture {
    owner: ClearOwner,
    wake: Wake,
    answer: Sender<Observation>,
    events: Receiver<(&'static str, ThreadId)>,
    close: Sender<()>,
    worker: ThreadId,
}
fn start(coverage: u64) -> Fixture {
    let wake = Wake::new().unwrap();
    let (answer, polls) = mpsc::channel();
    let (stages, events) = mpsc::channel();
    let (close, teardown) = mpsc::channel();
    let owner = launch(
        wake.notifier(),
        BYTES,
        BYTES,
        move || {
            Ok(Some(Sheet {
                pixels: Rc::new(vec![0xab; BYTES as usize]),
                polls,
                stages,
                coverage,
                teardown,
            }))
        },
        |s, _| {
            assert!(s.pixels.iter().all(|b| *b == 0));
            s.stage("cleared");
            Ok(())
        },
    )
    .unwrap();
    let (name, worker) = events.recv_timeout(LIMIT).unwrap();
    assert_eq!(name, "initializing");
    assert_ne!(thread::current().id(), worker);
    Fixture {
        owner,
        wake,
        answer,
        events,
        close,
        worker,
    }
}
impl Fixture {
    fn event(&self, name: &'static str) {
        assert_eq!(
            self.events.recv_timeout(LIMIT).unwrap(),
            (name, self.worker)
        );
    }
    fn outcome(&mut self) -> State {
        assert!(self.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
        self.wake.clear().unwrap();
        self.owner.visit(Instant::now())
    }
}
#[test]
fn clear_rejects_a_row_only_result_and_keeps_the_debit() {
    let mut f = start(128 * 3);
    let _ = f.answer.send(Observation::Complete);
    assert_eq!(f.outcome(), State::Unknown, "padding escaped clearance");
    assert_eq!(f.owner.held(), BYTES);
    assert!(!f.owner.accept(Instant::now()));
}
#[test]
fn failed_initialization_is_unknown_without_a_loan_or_teardown() {
    let mut f = start(BYTES);
    f.answer.send(Observation::Failed).unwrap();
    assert_eq!(f.outcome(), State::Unknown);
    assert_eq!(f.owner.held(), BYTES);
    assert!(!f.owner.accept(Instant::now()));
    assert!(f.events.recv_timeout(LIMIT).is_err());
}
#[test]
fn stalled_initialization_and_teardown_never_join_the_owner_or_frames() {
    let mut f = start(BYTES);
    let frame = thread::spawn(thread::current).join().unwrap().id();
    assert_ne!(f.worker, frame);
    assert_eq!(f.owner.visit(Instant::now()), State::Pending);
    assert!(!f.owner.accept(Instant::now()));
    assert_eq!(f.owner.visit(Instant::now()), State::Pending);
    f.answer.send(Observation::Complete).unwrap();
    assert_eq!(f.outcome(), State::Ready);
    assert!(f.owner.accept(Instant::now()));
    assert!(!f.owner.accept(Instant::now()));
    f.event("cleared");
    f.event("dropping");
    drop(f.owner);
    f.close.send(()).unwrap();
    assert_eq!(f.events.recv_timeout(LIMIT).unwrap(), ("dropped", f.worker));
}
#[test]
fn exact_result_after_stop_only_retires_its_own_clear() {
    let mut f = start(BYTES);
    let cutoff = f.owner.deadline().unwrap();
    assert_eq!(f.owner.visit(cutoff), State::Unknown);
    assert!(f.owner.deadline().is_none());
    assert_eq!(f.owner.held(), BYTES);
    f.answer.send(Observation::Complete).unwrap();
    f.event("dropping");
    assert_eq!(f.owner.held(), BYTES);
    f.close.send(()).unwrap();
    f.event("dropped");
    assert_eq!(f.outcome(), State::Retired);
    assert_eq!(f.owner.held(), 0);
    assert!(!f.owner.accept(Instant::now()));
}
#[test]
fn layout_is_checked_including_tail_and_lower_cap() {
    let l = layout();
    assert!(l.fits(BYTES));
    assert!(!l.fits(BYTES - 1));
    assert!(!Layout { pitch: 122, ..l }.fits(BYTES));
    assert!(!Layout { height: 33, ..l }.fits(BYTES));
    assert!(
        !Layout {
            width: u32::MAX,
            ..l
        }
        .fits(BYTES)
    );
    assert!(
        !Layout {
            bytes: 4194305,
            ..l
        }
        .fits(u64::MAX)
    );
    assert!(
        Layout {
            bytes: 4194304,
            ..l
        }
        .fits(u64::MAX)
    );
}
#[test]
fn one_wake_can_carry_ready_and_retirement() {
    let mut f = start(BYTES);
    f.answer.send(Observation::Complete).unwrap();
    assert!(f.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    f.owner.stop();
    f.event("dropping");
    f.close.send(()).unwrap();
    f.event("dropped");
    // The worker has no additional request after teardown.
    for _ in 0..2 {
        if f.outcome() == State::Retired {
            break;
        }
    }
    assert_eq!(f.owner.held(), 0);
    assert!(!f.owner.accept(Instant::now()));
}

#[test]
fn stop_after_ack_reaches_the_same_continuation_before_retirement() {
    let wake = Wake::new().unwrap();
    let (answer, polls) = mpsc::channel();
    let (stages, events) = mpsc::channel();
    let (close, teardown) = mpsc::channel();
    let (go, wait) = mpsc::sync_channel(1);
    let mut owner = launch(
        wake.notifier(),
        BYTES,
        BYTES,
        move || {
            Ok(Some(Sheet {
                pixels: Rc::new(vec![0xab; BYTES as usize]),
                polls,
                stages,
                coverage: BYTES,
                teardown,
            }))
        },
        move |s, stop| {
            s.stage("continuation");
            wait.recv_timeout(LIMIT).unwrap();
            assert!(stop.load(std::sync::atomic::Ordering::Acquire));
            Ok(())
        },
    )
    .unwrap();
    answer.send(Observation::Complete).unwrap();
    assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    wake.clear().unwrap();
    assert!(owner.accept(Instant::now()));
    for expected in ["initializing", "continuation"] {
        assert_eq!(events.recv_timeout(LIMIT).unwrap().0, expected);
    }
    assert_eq!(owner.visit(Instant::now()), State::Continued);
    wake.clear().unwrap();
    owner.stop();
    go.send(()).unwrap();
    assert_eq!(events.recv_timeout(LIMIT).unwrap().0, "dropping");
    assert_eq!(owner.held(), BYTES);
    close.send(()).unwrap();
    assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    assert_eq!(owner.visit(Instant::now()), State::Retired);
    assert_eq!(owner.held(), 0);
}

struct RefusingCleanup(Sender<()>);
impl Drop for RefusingCleanup {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}
impl Clear for RefusingCleanup {
    fn retire(self) -> Result<(), Uncertain> {
        std::mem::forget(self);
        Err(Uncertain)
    }
    fn layout(&self) -> Layout {
        layout()
    }
    fn initialize(&mut self) -> Result<u64, Uncertain> {
        Ok(BYTES)
    }
}

#[test]
fn failed_teardown_cannot_return_the_reservation() {
    let wake = Wake::new().unwrap();
    let (release, seen) = mpsc::channel();
    let mut owner = launch(
        wake.notifier(),
        BYTES,
        BYTES,
        move || Ok(Some(RefusingCleanup(release))),
        |_, _| Ok(()),
    )
    .unwrap();
    assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    wake.clear().unwrap();
    assert_eq!(owner.visit(Instant::now()), State::Ready);
    owner.stop();
    assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    assert_eq!(
        owner.visit(Instant::now()),
        State::Unknown,
        "failed teardown reported retirement"
    );
    assert_eq!(owner.held(), BYTES);
    assert!(matches!(seen.try_recv(), Err(mpsc::TryRecvError::Empty)));
}

#[test]
fn initialization_returning_after_two_seconds_never_continues() {
    let mut f = start(BYTES);
    let at = f.owner.deadline().unwrap();
    thread::sleep(at.saturating_duration_since(Instant::now()) + Duration::from_millis(1));
    assert_eq!(f.owner.visit(Instant::now()), State::Unknown);
    assert_eq!(f.owner.held(), BYTES);
    f.answer.send(Observation::Complete).unwrap();
    f.event("dropping");
    f.close.send(()).unwrap();
    f.event("dropped");
    assert_eq!(f.outcome(), State::Retired);
    assert_eq!(f.owner.held(), 0);
    assert!(!f.owner.accept(Instant::now()));
}
