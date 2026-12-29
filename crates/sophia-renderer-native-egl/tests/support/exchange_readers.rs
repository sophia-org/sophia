#![cfg(test)]
use super::*;
use crate::exchange::{self, Clear, Layout};
use sophia_wake::Wake;

struct Probe(Observation);
impl readers::sealed::Sealed for Probe {}
impl ReadFence for Probe {
    fn inspect(&mut self) -> Observation {
        std::mem::replace(&mut self.0, Observation::Complete)
    }
}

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

struct Broken;
impl readers::sealed::Sealed for Broken {}
impl ReadFence for Broken {
    fn inspect(&mut self) -> Observation {
        panic!("supplied inspection failure")
    }
}

fn picture() -> (Lane, Wake, Picture, mpsc::Receiver<bool>) {
    let (answer, decision) = mpsc::channel();
    let wake = Wake::new().unwrap();
    let mut lane = launch(wake.notifier(), |worker| {
        exchange::launch(
            wake.notifier(),
            4096,
            12288,
            || Ok(Some(Backend)),
            move |backing, stop| {
                let result = worker.run(backing, stop);
                let _ = answer.send(result.is_ok());
                result
            },
        )
    })
    .unwrap();
    let until = Instant::now() + LIMIT;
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
            return (lane, wake, p, decision);
        }
    }
}

#[test]
fn only_the_last_exact_read_completion_allows_another_copy() {
    let (mut lane, wake, p, decision) = picture();
    let mut first = p.read(|| Ok(Probe(Observation::Pending))).unwrap();
    let mut second = p.read(|| Ok(Probe(Observation::Complete))).unwrap();
    drop(p);
    assert_eq!(second.observe(), Observation::Complete);
    assert_eq!(second.observe(), Observation::Failed);
    assert_eq!(first.observe(), Observation::Pending);
    lane.visit(Instant::now() + 100 * LIMIT);
    assert_eq!(lane.deadline(), None);
    assert!(!lane.available_for(Slot::A));
    assert!(lane.available_for(Slot::B));
    wake.clear().unwrap();
    assert_eq!(first.observe(), Observation::Complete);
    assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
    assert!(lane.available_for(Slot::A));
    assert!(!lane.unknown());
    lane.stop();
    assert!(decision.recv_timeout(LIMIT).unwrap());
}

#[test]
fn lost_read_proof_keeps_the_debit_and_closes_the_lane() {
    for cause in ["lost", "failed", "issue", "unwind", "query_panic"] {
        let (mut lane, wake, p, decision) = picture();
        wake.clear().unwrap();
        match cause {
            "lost" => drop(p.read(|| Ok(Probe(Observation::Pending))).unwrap()),
            "failed" => {
                let mut read = p.read(|| Ok(Probe(Observation::Failed))).unwrap();
                assert_eq!(read.observe(), Observation::Failed);
            }
            "issue" => assert!(p.read::<Probe>(|| Err(Uncertain)).is_err()),
            "query_panic" => {
                let mut read = p.read(|| Ok(Broken)).unwrap();
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read.observe()));
                assert!(result.is_err());
                assert!(lane.unknown());
                assert_eq!(read.observe(), Observation::Failed);
            }
            _ => {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let _ = p.read::<Probe>(|| panic!("supplied failure"));
                }));
                assert!(result.is_err());
            }
        }
        assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
        assert!(lane.unknown());
        assert!(!lane.available_for(Slot::B));
        assert!(p.read(|| Ok(Probe(Observation::Complete))).is_err());
        lane.visit(Instant::now());
        wake.clear().unwrap();
        drop(p);
        assert!(
            !decision.recv_timeout(LIMIT).unwrap(),
            "worker retired after reader proof was lost"
        );
        // Check the worker's own decision after every generation is gone.
        assert!(wake.wait(Some(Instant::now() + LIMIT)).unwrap());
        assert_eq!(lane.clear_state(Instant::now() + LIMIT), State::Unknown);
        assert_eq!(lane.held(), 12288);
        assert!(!lane.offer(Job {
            serial: 2,
            slot: Slot::A
        }));
    }
}
