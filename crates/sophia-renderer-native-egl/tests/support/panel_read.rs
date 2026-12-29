#![cfg(test)]
use super::*;
use crate::exchange::{
    self, Clear, Layout,
    capture::{self, Capture, Job, Lane, Receipt, Slot},
};
use sophia_wake::Wake;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    time::{Duration, Instant},
};

struct Backend;
impl Clear for Backend {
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
        Ok(())
    }
}
impl Capture for Backend {
    fn writable(&mut self, _: Slot) -> Result<bool, Uncertain> {
        Ok(true)
    }
    fn submit(&mut self, _: Slot) -> Result<(), Uncertain> {
        Ok(())
    }
    fn inspect_copy(&mut self) -> Observation {
        Observation::Complete
    }
}

fn picture() -> (Lane, Picture) {
    let (lane, picture, _) = picture_with_wake();
    (lane, picture)
}

fn picture_with_wake() -> (Lane, Picture, Wake) {
    let wake = Wake::new().unwrap();
    let mut lane = capture::launch(wake.notifier(), |worker| {
        use std::{
            os::{fd::AsFd, unix::net::UnixStream},
            sync::Arc,
        };
        let (a, b) = UnixStream::pair().unwrap();
        let targets = Arc::new(
            capture::Targets::new((a.as_fd(), Backend.layout()), (b.as_fd(), Backend.layout()))
                .unwrap(),
        );
        assert!(worker.bind_targets(&targets));
        exchange::launch(
            wake.notifier(),
            4096,
            12288,
            || Ok(Some(Backend)),
            move |b, stop| {
                let _keep = targets;
                worker.run(b, stop)
            },
        )
    })
    .unwrap();
    let until = Instant::now() + Duration::from_secs(2);
    let wait = || {
        assert!(wake.wait(Some(until)).unwrap());
        wake.clear().unwrap();
    };
    wait();
    assert!(lane.proceed());
    while !lane.available() {
        wait();
        assert!(lane.visit(Instant::now()).is_none());
    }
    assert!(lane.offer(Job {
        serial: 1,
        slot: Slot::A
    }));
    loop {
        wait();
        if let Some(Receipt::Copied(p)) = lane.visit(Instant::now()) {
            return (lane, p, wake);
        }
    }
}

const KEY: (u8, u8) = (1, 2);
struct Fake {
    now: Cell<Instant>,
    key: (u8, u8),
    current: Cell<Option<(u8, u8)>>,
    status: Cell<Option<egl::Int>>,
    draws: Cell<u32>,
    waits: Cell<u32>,
    destroys: Cell<u32>,
    fault: &'static str,
}
impl Fake {
    fn new(fault: &'static str) -> Self {
        Self {
            now: Cell::new(Instant::now()),
            key: KEY,
            current: Cell::new(Some(KEY)),
            status: Cell::new(Some(egl::TIMEOUT_EXPIRED)),
            draws: Cell::new(0),
            waits: Cell::new(0),
            destroys: Cell::new(0),
            fault,
        }
    }
    fn draw(&self) -> Result<(), Uncertain> {
        self.draws.set(self.draws.get() + 1);
        match self.fault {
            "panic" => panic!("draw"),
            "error" => return Err(Uncertain),
            "switch" => self.current.set(None),
            _ => (),
        }
        Ok(())
    }
}
impl Api<(u8, u8), u8> for Fake {
    fn now(&self) -> Instant {
        self.now.get()
    }
    fn current(&self) -> Option<(u8, u8)> {
        self.current.get()
    }
    fn create(&self, key: (u8, u8)) -> Result<u8, Uncertain> {
        assert_eq!(key, self.key);
        assert_eq!(self.draws.get(), 1);
        if self.fault == "create" {
            Err(Uncertain)
        } else {
            Ok(key.1)
        }
    }
    fn wait(
        &self,
        key: (u8, u8),
        sync: u8,
        flags: egl::Int,
        timeout: egl::Time,
    ) -> Option<egl::Int> {
        assert_eq!((key, sync, timeout), (self.key, self.key.1, 0));
        assert_eq!(
            flags,
            if self.waits.get() == 0 {
                egl::SYNC_FLUSH_COMMANDS_BIT
            } else {
                0
            }
        );
        self.waits.set(self.waits.get() + 1);
        if self.fault == "query" && self.waits.get() == 2 {
            panic!("query");
        }
        self.status.get()
    }
    fn destroy(&self, key: (u8, u8), sync: u8) -> bool {
        assert_eq!((key, sync), (self.key, self.key.1));
        self.destroys.set(self.destroys.get() + 1);
        self.fault != "destroy"
    }
}

#[test]
fn skipped_busy_and_pending_draws_do_not_release_the_slot() {
    let (lane, p) = picture();
    let api = Fake::new("");
    let mut reads = Reads::default();
    assert_eq!(reads.issue(&api, KEY, None, |_| panic!()).unwrap(), None);
    api.current.set(None);
    assert!(reads.issue(&api, KEY, Some(&p), |_| panic!()).is_err());
    assert!(!lane.unknown());
    api.current.set(Some(KEY));
    assert_eq!(
        reads.issue(&api, KEY, Some(&p), |_| api.draw()).unwrap(),
        Some(Observation::Pending)
    );
    assert_eq!(
        reads.issue(&api, KEY, Some(&p), |_| panic!()).unwrap(),
        None
    );
    drop(p);
    api.current.set(None);
    assert!(!lane.available_for(Slot::A));
    api.current.set(Some(KEY));
    assert_eq!(reads.observe(&api, KEY), Some(Observation::Pending));
    assert_eq!(api.destroys.get(), 0);
    api.status.set(Some(egl::CONDITION_SATISFIED));
    assert_eq!(reads.observe(&api, KEY), Some(Observation::Complete));
    assert_eq!(reads.observe(&api, KEY), None);
    assert_eq!((api.waits.get(), api.destroys.get()), (3, 1));
    assert!(lane.available_for(Slot::A));
}

#[test]
fn lost_proof_never_releases_a_generation() {
    for fault in [
        "panic", "error", "switch", "create", "flush", "context", "display", "lost", "invalid",
        "destroy", "query", "teardown", "drop",
    ] {
        let (mut lane, p) = picture();
        let api = Fake::new(fault);
        let mut reads = Reads::default();
        if fault == "flush" {
            api.status.set(None);
        }
        let result = catch_unwind(AssertUnwindSafe(|| {
            if let Ok(Some(Observation::Pending)) = reads.issue(&api, KEY, Some(&p), |_| api.draw())
            {
                api.status.set(Some(egl::CONDITION_SATISFIED));
                match fault {
                    "context" => api.current.set(Some((1, 3))),
                    "display" => api.current.set(Some((3, 2))),
                    "lost" => api.current.set(None),
                    "invalid" => api.status.set(Some(42)),
                    "teardown" => return reads.abandon(&api, KEY),
                    "drop" => return,
                    _ => (),
                }
                assert_eq!(reads.observe(&api, KEY), Some(Observation::Failed));
            }
        }));
        assert_eq!(result.is_err(), matches!(fault, "panic" | "query"));
        if fault != "drop" {
            assert!(lane.unknown(), "{fault}");
            assert_eq!(reads.observe(&api, KEY), None);
        }
        drop(reads);
        drop(p);
        lane.visit(Instant::now());
        assert!(lane.unknown(), "{fault}");
        assert!(!lane.available_for(Slot::A));
        assert_eq!(lane.held(), 12288);
    }
}

#[test]
fn only_the_submitting_owner_and_context_can_finish_each_read() {
    let (lane, p) = picture();
    let a = Fake::new("");
    let b = Fake {
        key: (1, 3),
        current: Cell::new(Some((1, 3))),
        ..Fake::new("")
    };
    let mut reads = Reads::default();
    for api in [&a, &b] {
        assert_eq!(
            reads.issue(api, api.key, Some(&p), |_| api.draw()).unwrap(),
            Some(Observation::Pending)
        );
        api.status.set(Some(egl::CONDITION_SATISFIED));
    }
    drop(p);
    assert_eq!(Reads::default().observe(&a, a.key), None);
    assert_eq!(reads.observe(&b, b.key), Some(Observation::Complete));
    assert!(!lane.available_for(Slot::A));
    assert_eq!(reads.observe(&a, a.key), Some(Observation::Complete));
    assert!(lane.available_for(Slot::A));
}

#[test]
fn stopped_lane_retires_only_after_the_idle_context_finishes_its_read() {
    let (mut lane, picture, wake) = picture_with_wake();
    let api = Fake::new("");
    let mut reads = Reads::default();
    assert_eq!(
        reads
            .issue(&api, KEY, Some(&picture), |_| api.draw())
            .unwrap(),
        Some(Observation::Pending)
    );
    lane.stop();
    drop(picture);
    assert!(!lane.offer(Job {
        serial: 2,
        slot: Slot::B
    }));
    wake.clear().unwrap();
    assert_eq!(reads.observe(&api, KEY), Some(Observation::Pending));
    assert_eq!(lane.clear_state(Instant::now()), exchange::State::Unknown);
    assert_eq!(lane.held(), 12288);
    assert!(!lane.unknown());

    api.status.set(Some(egl::CONDITION_SATISFIED));
    assert_eq!(reads.observe(&api, KEY), Some(Observation::Complete));
    assert_eq!(
        (api.draws.get(), api.waits.get(), api.destroys.get()),
        (1, 3, 1)
    );
    let until = Instant::now() + Duration::from_secs(2);
    while lane.clear_state(Instant::now()) != exchange::State::Retired {
        assert!(wake.wait(Some(until)).unwrap());
        wake.clear().unwrap();
    }
    assert_eq!(lane.held(), 0);
    assert!(!lane.available());
}

#[test]
fn losing_a_stopped_read_keeps_its_charge_and_leaves_other_contexts_pollable() {
    for fault in ["expired", "wait error", "teardown"] {
        let (mut lane, stopped, wake) = picture_with_wake();
        let (other, sibling) = picture();
        let a = Fake::new("");
        let b = Fake {
            key: (1, 3),
            current: Cell::new(Some((1, 3))),
            ..Fake::new("")
        };
        let mut reads = Reads::default();
        for (api, p) in [(&a, &stopped), (&b, &sibling)] {
            assert_eq!(
                reads.issue(api, api.key, Some(p), |_| api.draw()).unwrap(),
                Some(Observation::Pending)
            );
        }
        lane.stop();
        drop((stopped, sibling));
        wake.clear().unwrap();
        if fault == "teardown" {
            reads.abandon(&a, KEY);
        } else {
            if fault == "expired" {
                a.now.set(a.now() + Duration::from_secs(2));
                a.status.set(Some(egl::CONDITION_SATISFIED));
            } else {
                a.status.set(None);
            }
            assert_eq!(reads.observe(&a, KEY), Some(Observation::Failed));
        }
        assert!(wake.wait(Some(Instant::now())).unwrap());
        assert!(lane.unknown(), "{fault}");
        a.status.set(Some(egl::CONDITION_SATISFIED));
        assert_eq!(reads.observe(&a, KEY), None);
        assert_eq!(a.waits.get(), if fault == "wait error" { 2 } else { 1 });
        assert_eq!(a.destroys.get(), 1);
        assert!(!other.available_for(Slot::A));
        b.status.set(Some(egl::CONDITION_SATISFIED));
        assert_eq!(reads.observe(&b, b.key), Some(Observation::Complete));
        assert!(other.available_for(Slot::A));
        lane.visit(Instant::now());
        assert_eq!(lane.held(), 12288, "{fault}");
    }
}

#[test]
fn already_signalled_flush_still_requires_destruction() {
    let (lane, p) = picture();
    let api = Fake::new("");
    api.status.set(Some(egl::CONDITION_SATISFIED));
    let mut reads = Reads::default();
    assert_eq!(
        reads.issue(&api, KEY, Some(&p), |_| api.draw()).unwrap(),
        Some(Observation::Complete)
    );
    drop(p);
    assert_eq!((api.waits.get(), api.destroys.get()), (1, 1));
    assert!(lane.available_for(Slot::A));
}

#[test]
fn disjoint_passes_skip_and_two_hits_share_one_typed_read() {
    use super::super::{GlCompositionRect, panel_sample::selected};
    use crate::{
        NativeCompositionFrame, NativeCompositionLayer, NativeCompositionRect,
        NativeCompositionSampling, NativePanelCompositionLayer,
    };
    let (lane, p) = picture();
    let visibility = capture::Visibility::default();
    let view = p.panel_view(&visibility).unwrap();
    let layers = [NativeCompositionLayer::Panel(NativePanelCompositionLayer {
        view: &view,
        target: NativeCompositionRect {
            x: 0,
            y: 0,
            width: 32,
            height: 32,
        },
        alpha: 1.0,
        clip: None,
        sampling: NativeCompositionSampling::ExactNearest,
    })];
    let frame = NativeCompositionFrame {
        width: 64,
        height: 64,
        layers: &layers,
        trace: None,
        repaint: None,
    };
    let pass = |x| {
        Some(GlCompositionRect {
            x,
            y: 0,
            width: 16,
            height: 32,
        })
    };
    let api = Fake::new("");
    let mut reads = Reads::default();
    for passes in [&[][..], &[pass(32)]] {
        let skip = selected(frame, passes).map(|v| v.picture());
        assert_eq!(
            reads.issue(&api, KEY, skip, |_| panic!("skipped")).unwrap(),
            None
        );
    }
    let selected = selected(frame, &[pass(0), pass(16)]).unwrap();
    assert_eq!(
        reads
            .issue(&api, KEY, Some(selected.picture()), |sample| {
                assert_eq!(selected.plane(sample).unwrap().width, 32);
                api.draw()
            })
            .unwrap(),
        Some(Observation::Pending)
    );
    visibility.revoke();
    drop(view);
    drop(p);
    assert_eq!((api.draws.get(), api.waits.get()), (1, 1));
    assert!(!lane.available_for(Slot::A));
    api.status.set(Some(egl::CONDITION_SATISFIED));
    assert_eq!(reads.observe(&api, KEY), Some(Observation::Complete));
    assert!(lane.available_for(Slot::A));
}

#[test]
fn silent_output_expires_at_two_seconds_and_never_accepts_late_proof() {
    for status in [egl::TIMEOUT_EXPIRED, egl::CONDITION_SATISFIED] {
        let (mut lane, picture, wake) = picture_with_wake();
        let api = Fake::new("");
        let mut reads = Reads::default();
        let issued = api.now();
        assert_eq!(
            reads
                .issue(&api, KEY, Some(&picture), |_| api.draw())
                .unwrap(),
            Some(Observation::Pending)
        );
        api.now.set(issued + Duration::from_millis(1999));
        assert_eq!(reads.observe(&api, KEY), Some(Observation::Pending));
        assert!(!lane.unknown());
        wake.clear().unwrap();
        api.status.set(Some(status));
        api.now.set(issued + Duration::from_secs(2));
        assert_eq!(reads.observe(&api, KEY), Some(Observation::Failed));
        assert_eq!(reads.observe(&api, KEY), None);
        assert_eq!(api.destroys.get(), 1);
        assert!(lane.unknown());
        assert!(wake.wait(Some(Instant::now())).unwrap());
        drop(picture);
        lane.visit(Instant::now());
        assert!(lane.unknown());
        assert!(!lane.available_for(Slot::A));
        assert_eq!(lane.held(), 12288);
    }
}
