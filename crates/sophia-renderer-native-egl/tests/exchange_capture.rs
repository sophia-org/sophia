#![cfg(all(target_os = "linux", feature = "experimental-panel-exchange"))]
use sophia_renderer_native_egl::exchange::{
    self, Clear, Layout, Observation, State, Uncertain,
    capture::{self, Capture, Job, Lane, Receipt, Slot},
};
use sophia_wake::Wake;
use std::{
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(2);
const JOB: Job = Job {
    serial: 1,
    slot: Slot::A,
};

struct Driver {
    owner: Rc<thread::ThreadId>,
    event: Sender<&'static str>,
    gate: Receiver<Observation>,
}
impl Driver {
    fn wait(&self, stage: &'static str) -> Observation {
        assert_eq!(*self.owner, thread::current().id());
        self.event.send(stage).unwrap();
        self.gate
            .recv_timeout(LIMIT)
            .expect("owner did not advance")
    }
}
impl Clear for Driver {
    fn layout(&self) -> Layout {
        Layout {
            width: 32,
            height: 32,
            pitch: 128,
            bytes: 4096,
        }
    }
    fn initialize(&mut self) -> Result<u64, Uncertain> {
        Ok(4096)
    }

    fn retire(self) -> Result<(), Uncertain> {
        let _ = self.event.send("retired");
        Ok(())
    }
}
impl Capture for Driver {
    fn writable(&mut self, _slot: Slot) -> Result<bool, Uncertain> {
        match self.wait("look") {
            Observation::Complete => Ok(true),
            Observation::Pending => Ok(false),
            Observation::Failed => Err(Uncertain),
        }
    }
    fn submit(&mut self, slot: Slot) -> Result<(), Uncertain> {
        match self.wait(match slot {
            Slot::A => "submit",
            Slot::B => "submit-b",
        }) {
            Observation::Complete => Ok(()),
            _ => Err(Uncertain),
        }
    }
    fn inspect_copy(&mut self) -> Observation {
        self.wait("fence")
    }
}

struct Rig {
    lane: Lane,
    wake: Wake,
    events: Receiver<&'static str>,
    replies: Sender<Observation>,
    worker: thread::ThreadId,
}
impl Rig {
    fn new() -> Self {
        let wake = Wake::new().unwrap();
        let (event, events) = mpsc::channel();
        let (replies, gate) = mpsc::channel();
        let (send, recv) = mpsc::channel();
        let notifier = wake.notifier();
        let mut lane = capture::launch(wake.notifier(), |worker| {
            exchange::launch(
                notifier,
                4096,
                12288,
                move || {
                    let id = thread::current().id();
                    send.send(id).unwrap();
                    Ok(Some(Driver {
                        owner: Rc::new(id),
                        event,
                        gate,
                    }))
                },
                move |driver, stop| worker.run(driver, stop),
            )
        })
        .unwrap();
        let worker = recv.recv_timeout(LIMIT).unwrap();
        assert_ne!(thread::current().id(), worker);
        let until = Instant::now() + LIMIT;
        assert!(wake.wait(Some(until)).unwrap());
        wake.clear().unwrap();
        assert_eq!(lane.clear_state(Instant::now()), State::Ready);
        assert!(lane.proceed());
        while !lane.available() {
            assert!(wake.wait(Some(until)).unwrap());
            wake.clear().unwrap();
            assert!(lane.visit(Instant::now()).is_none());
        }
        assert_eq!(lane.deadline(), None);
        Self {
            lane,
            wake,
            events,
            replies,
            worker,
        }
    }
    fn step(&self, expected: &str) {
        assert_eq!(self.events.recv_timeout(LIMIT).unwrap(), expected);
    }
    fn answer(&self, value: Observation) {
        self.replies.send(value).unwrap();
    }
    fn success(&self) {
        self.answer(Observation::Complete);
    }
    fn completion(&mut self) -> Receipt {
        let until = Instant::now() + LIMIT;
        loop {
            assert!(
                self.wake.wait(Some(until)).unwrap(),
                "missing completion wake"
            );
            self.wake.clear().unwrap();
            if let Some(done) = self.lane.visit(Instant::now()) {
                return done;
            }
        }
    }
    fn begin(&mut self) {
        assert!(self.lane.offer(JOB));
        self.step("look");
    }
}

#[test]
fn lock_during_readiness_cancels_before_submission() {
    let mut r = Rig::new();
    r.begin();
    r.lane.withdraw();
    r.success();
    // Closing the command lane also drains the outstanding proof.
    r.lane.stop();
    assert_eq!(
        r.events.recv_timeout(LIMIT).unwrap(),
        "retired",
        "work submitted after lock"
    );
    assert_eq!(r.completion(), Receipt::Withdrawn(JOB));
    assert!(!r.lane.unknown());
}

#[test]
fn stuck_look_submit_and_fence_leave_other_threads_free() {
    for at in ["look", "submit", "fence"] {
        let mut r = Rig::new();
        r.begin();
        if at != "look" {
            r.success();
            r.step("submit");
        }
        if at == "fence" {
            r.success();
            r.step("fence");
        }
        // A separate frame stand-in must finish before the gate is released.
        // Its reply and owner input make a real round trip, not a counter.
        let (ask, frames) = mpsc::sync_channel(1);
        let (done, input) = mpsc::sync_channel(1);
        let frame = thread::spawn(move || {
            while let Ok(lock) = frames.recv() {
                done.send((thread::current().id(), lock)).unwrap();
            }
        });
        let cutoff = r.lane.deadline().unwrap();
        for i in 0..1000 {
            assert!(!r.lane.offer(Job {
                serial: i + 2,
                slot: Slot::B
            }));
            assert_eq!(r.lane.deadline(), Some(cutoff));
            if i == 499 {
                r.lane.withdraw();
            }
            ask.send(i >= 499).unwrap();
            let (id, locked) = input.recv_timeout(LIMIT).unwrap();
            assert_ne!(r.worker, id);
            assert_eq!(locked, i >= 499);
        }
        drop(ask);
        frame.join().unwrap();
        assert!(r.lane.visit(cutoff).is_none());
        assert!(!r.lane.unknown());
        let unknown = r.lane.deadline().unwrap();
        assert_eq!(unknown - cutoff, Duration::from_millis(1500));
        assert!(r.lane.visit(unknown).is_none());
        assert!(r.lane.unknown());
        assert_eq!(r.lane.held(), 12288);
        assert_eq!(r.lane.pending(), Some(JOB));
        assert_eq!(r.lane.deadline(), None);
        r.success();
        if at == "submit" {
            r.step("fence");
            r.success();
        }
        assert_eq!(r.completion(), Receipt::Withdrawn(JOB));
        assert!(!r.lane.available());
        assert_eq!(r.lane.pending(), None);
    }
}

#[test]
fn pending_fence_wakes_on_exact_success_without_new_offer() {
    let mut r = Rig::new();
    r.begin();
    r.answer(Observation::Pending);
    r.step("look");
    r.success();
    r.step("submit");
    r.success();
    r.step("fence");
    r.answer(Observation::Pending);
    r.step("fence");
    r.wake.clear().unwrap();
    assert_eq!(r.lane.pending(), Some(JOB));
    r.success();
    assert!(matches!(r.completion(), Receipt::Copied(picture) if picture.job() == JOB));
    assert!(!r.lane.offer(JOB));
    assert!(r.lane.available());
    r.lane.stop();
    r.step("retired");
}

#[test]
fn copy_query_error_poison_has_no_release() {
    let mut r = Rig::new();
    r.begin();
    r.success();
    r.step("submit");
    r.success();
    r.step("fence");
    r.answer(Observation::Failed);
    let until = Instant::now() + LIMIT;
    while !r.lane.unknown() {
        assert!(r.wake.wait(Some(until)).unwrap());
        r.wake.clear().unwrap();
        assert!(r.lane.visit(Instant::now()).is_none());
    }
    assert_eq!(r.lane.held(), 12288);
    assert_eq!(r.lane.pending(), Some(JOB));
    assert!(!r.lane.available());
}
#[test]
fn exact_late_completion_is_not_an_error_and_cannot_publish() {
    let mut r = Rig::new();
    r.begin();
    r.success();
    r.step("submit");
    r.success();
    r.step("fence");
    let interest = r.lane.deadline().unwrap();
    assert!(r.lane.visit(interest).is_none());
    r.success();
    assert_eq!(r.completion(), Receipt::Late(JOB));
    assert!(!r.lane.unknown());
    assert!(r.lane.available());
    assert_eq!(r.lane.deadline(), None);
}

#[test]
fn stalled_setup_after_continued_has_a_separate_deadline() {
    let wake = Wake::new().unwrap();
    let notifier = wake.notifier();
    let (event, events) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let (deadline, observed) = mpsc::channel();
    let mut lane = capture::launch(wake.notifier(), |worker| {
        exchange::launch(
            notifier,
            4096,
            12288,
            move || {
                Ok(Some(Driver {
                    owner: Rc::new(thread::current().id()),
                    event,
                    gate,
                }))
            },
            move |driver, stop| {
                deadline.send(worker.opening_deadline()).unwrap();
                assert_eq!(driver.wait("opening"), Observation::Complete);
                assert!(stop.load(std::sync::atomic::Ordering::Acquire));
                worker.run(driver, stop)
            },
        )
    })
    .unwrap();
    assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    wake.clear().unwrap();
    let clearance = lane.deadline().unwrap();
    assert!(lane.proceed());
    assert_eq!(events.recv_timeout(LIMIT).unwrap(), "opening");
    let opening = observed.recv_timeout(LIMIT).unwrap().unwrap();
    // Until the owner takes Started it still enforces the clear deadline.
    assert_eq!(lane.deadline(), Some(clearance));
    assert!(clearance <= opening);
    assert_eq!(lane.clear_state(Instant::now()), State::Continued);
    assert_eq!(lane.deadline(), Some(opening));
    assert!(lane.visit(lane.deadline().unwrap()).is_none());
    assert!(lane.unknown());
    assert!(!lane.offer(JOB));
    assert_eq!(lane.held(), 12288);
    resume.send(Observation::Complete).unwrap();
    assert_eq!(events.recv_timeout(LIMIT).unwrap(), "retired");
    assert!(lane.visit(Instant::now()).is_none());
    assert!(!lane.available());
}
#[test]
fn lock_after_exact_success_before_report_withdraws_the_result() {
    let mut r = Rig::new();
    r.begin();
    r.success();
    r.step("submit");
    r.success();
    r.step("fence");
    r.wake.clear().unwrap();
    r.success();
    assert!(r.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    r.lane.withdraw();
    assert_eq!(r.completion(), Receipt::Withdrawn(JOB));
    assert!(r.lane.available());
}

#[test]
fn receipt_at_unknown_deadline_returns_custody_but_never_reopens_capture() {
    let mut r = Rig::new();
    r.begin();
    r.success();
    r.step("submit");
    r.success();
    r.step("fence");
    let at = r.lane.deadline().unwrap() + Duration::from_millis(1500);
    r.wake.clear().unwrap();
    r.success();
    assert!(r.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    assert_eq!(r.lane.visit(at), Some(Receipt::Withdrawn(JOB)));
    assert!(r.lane.unknown());
    assert_eq!(r.lane.pending(), None);
    assert!(!r.lane.offer(Job {
        serial: 2,
        slot: Slot::B
    }));
}

fn refusal_before_teardown(full: bool) {
    let wake = Wake::new().unwrap();
    let notifier = wake.notifier();
    let (event, events) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let mut lane = capture::launch(wake.notifier(), |worker| {
        exchange::launch(
            notifier,
            4096,
            12288,
            move || {
                Ok(Some(Driver {
                    owner: Rc::new(thread::current().id()),
                    event,
                    gate,
                }))
            },
            move |driver, _| {
                worker.refuse();
                assert_eq!(driver.wait("refused"), Observation::Complete);
                Ok(())
            },
        )
    })
    .unwrap();
    if full {
        assert_eq!(lane.held(), 12288, "target reservations missing");
    }
    assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    wake.clear().unwrap();
    assert!(lane.proceed());
    assert_eq!(events.recv_timeout(LIMIT).unwrap(), "refused");
    assert!(lane.visit(Instant::now()).is_none());
    assert!(lane.refused());
    assert!(lane.visit(Instant::now()).is_none());
    assert!(!lane.unknown(), "ordinary refusal poisoned capture");
    assert_eq!(lane.held(), 12288);
    assert!(!lane.available());
    resume.send(Observation::Complete).unwrap();
    assert_eq!(events.recv_timeout(LIMIT).unwrap(), "retired");
    let until = Instant::now() + LIMIT;
    while lane.clear_state(Instant::now()) != State::Retired {
        assert!(wake.wait(Some(until)).unwrap());
        wake.clear().unwrap();
    }
    assert_eq!(lane.held(), 0);
}
#[test]
fn target_refusal_is_known_during_teardown() {
    refusal_before_teardown(false);
}
#[test]
fn target_reservation_counts_from_start_through_retirement() {
    refusal_before_teardown(true);
}

#[test]
fn attempt_stays_spent_after_late_withdrawn_and_retired() {
    // This is the only process claim in this test executable.
    let _permit = exchange::Attempt::take().unwrap();
    assert!(exchange::Attempt::spent());
    let mut r = Rig::new();
    r.begin();
    r.success();
    r.step("submit");
    r.success();
    r.step("fence");
    assert!(r.lane.visit(r.lane.deadline().unwrap()).is_none());
    r.success();
    assert_eq!(r.completion(), Receipt::Late(JOB));
    assert!(exchange::Attempt::take().is_none());
    let second = Job {
        serial: 2,
        slot: Slot::B,
    };
    assert!(r.lane.offer(second));
    r.step("look");
    r.lane.withdraw();
    r.success();
    assert_eq!(r.completion(), Receipt::Withdrawn(second));
    assert!(exchange::Attempt::take().is_none());
    r.lane.stop();
    r.step("retired");
    let until = Instant::now() + LIMIT;
    while r.lane.clear_state(Instant::now()) != State::Retired {
        assert!(r.wake.wait(Some(until)).unwrap());
        r.wake.clear().unwrap();
    }
    assert_eq!(r.lane.held(), 0);
    drop(r);
    assert!(
        thread::spawn(|| exchange::Attempt::take().is_none())
            .join()
            .unwrap()
    );
}

fn copy(r: &mut Rig, job: Job) -> capture::Picture {
    assert!(r.lane.offer(job));
    r.step("look");
    r.success();
    r.step(match job.slot {
        Slot::A => "submit",
        Slot::B => "submit-b",
    });
    r.success();
    r.step("fence");
    r.success();
    let Receipt::Copied(picture) = r.completion() else {
        panic!("copy refused")
    };
    assert_eq!(picture.job(), job);
    picture
}

const SECOND: Job = Job {
    serial: 2,
    slot: Slot::B,
};

#[test]
fn older_reader_prevents_slot_reuse_even_after_a_new_picture() {
    let mut r = Rig::new();
    let older = copy(&mut r, JOB);
    let last = older.clone();
    let current = copy(&mut r, SECOND);
    let next = Job {
        serial: 3,
        slot: Slot::A,
    };
    assert!(!r.lane.offer(next), "still-read target was offered again");
    drop(older);
    assert!(!r.lane.available());
    assert!(!r.lane.offer(next));
    r.wake.clear().unwrap();
    thread::spawn(move || drop(last)).join().unwrap();
    assert!(r.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    assert!(r.lane.available_for(Slot::A));
    assert!(!r.lane.available_for(Slot::B));
    let replacement = copy(&mut r, next);
    drop((current, replacement));
    r.lane.stop();
    r.step("retired");
}

#[test]
fn lock_then_stop_cannot_retire_a_prior_reader() {
    let mut r = Rig::new();
    let last = copy(&mut r, JOB);
    assert!(r.lane.offer(SECOND));
    r.step("look");
    r.lane.withdraw();
    r.success();
    assert_eq!(r.completion(), Receipt::Withdrawn(SECOND));
    assert!(!r.lane.available_for(Slot::A));
    r.lane.stop();
    assert_eq!(r.lane.clear_state(Instant::now() + LIMIT), State::Unknown);
    assert_eq!(r.lane.held(), 12288);
    assert!(matches!(
        r.events.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    drop(last);
    r.step("retired");
}

#[test]
fn owner_loss_during_another_copy_keeps_the_older_reader() {
    let mut r = Rig::new();
    let last = copy(&mut r, JOB);
    assert!(r.lane.offer(SECOND));
    r.step("look");
    r.success();
    r.step("submit-b");
    r.success();
    r.step("fence");
    r.wake.clear().unwrap();
    drop(r.lane);
    r.replies.send(Observation::Complete).unwrap();
    // The worker tried to return the second receipt to a closed owner.
    assert!(r.wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    assert!(matches!(
        r.events.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    drop(last);
    assert_eq!(r.events.recv_timeout(LIMIT).unwrap(), "retired");
}

#[test]
fn opening_does_not_reset_the_age_of_a_queued_offer() {
    let mut rig = Rig::new();
    let now = Instant::now();
    assert!(!rig.lane.offer_since(JOB, now + LIMIT));
    assert!(!rig.lane.offer_since(JOB, now - Duration::from_millis(500)));
    assert!(rig.lane.available_for(Slot::A));
    let arrived = Instant::now() - Duration::from_millis(100);
    assert!(rig.lane.offer_since(JOB, arrived));
    rig.step("look");
    assert_eq!(
        rig.lane.deadline(),
        Some(arrived + Duration::from_millis(500))
    );
    rig.lane.withdraw();
    rig.success();
    assert_eq!(rig.completion(), Receipt::Withdrawn(JOB));
}
