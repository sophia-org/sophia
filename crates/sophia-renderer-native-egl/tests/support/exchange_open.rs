#![cfg(test)]
use super::*;
use crate::exchange::Event;
use sophia_wake::Wake;

#[test]
fn early_retirement_between_mailbox_reads_is_not_unknown() {
    let wake = Wake::new().unwrap();
    let (publish, events) = mpsc::sync_channel(3);
    let mut before_drop = None;
    let mut lane = launch(wake.notifier(), |worker| {
        before_drop = Some(worker);
        Ok(ClearOwner {
            stopped: Arc::new(AtomicBool::new(false)),
            events,
            commands: None,
            state: State::Pending,
            until: Instant::now() + LIMIT,
            held: 12288,
        })
    })
    .unwrap();
    // The first half of visit ran while allocate() was still opening the device.
    assert_eq!(lane.clear_state(Instant::now()), State::Pending);
    // Ok(None) publishes confirmation, then drops the unused continuation.
    publish.send(Event::Retired).unwrap();
    drop(before_drop);
    assert!(lane.collect_report().is_none());
    assert!(!lane.unknown(), "confirmed early refusal poisoned capture");
    assert_eq!(lane.held(), 0);
    assert!(!lane.available());
}

fn opening() -> (Lane, Worker, SyncSender<Event>) {
    let wake = Wake::new().unwrap();
    let (publish, events) = mpsc::sync_channel(3);
    let mut worker = None;
    let mut lane = launch(wake.notifier(), |w| {
        worker = Some(w);
        Ok(ClearOwner {
            stopped: Arc::new(AtomicBool::new(false)),
            events,
            commands: None,
            state: State::Requested,
            until: Instant::now() + LIMIT,
            held: 12288,
        })
    })
    .unwrap();
    lane.opening = Some(Instant::now() + LIMIT);
    (lane, worker.unwrap(), publish)
}

#[test]
fn online_observed_at_the_opening_limit_cannot_start_a_copy() {
    let (mut lane, worker, events) = opening();
    events.send(Event::Started).unwrap();
    // The owner has consumed Started. The report is ready, but observation
    // of it is delayed between the two mailbox reads.
    let deadline = Instant::now();
    lane.opening = Some(deadline);
    let first = deadline - Duration::from_millis(1);
    assert!(first < lane.deadline().unwrap());
    assert_eq!(lane.clear_state(first), State::Continued);
    assert!(worker.report(Report::Online));
    assert!(lane.collect_report().is_none());
    assert!(!lane.available(), "late Online reopened the lane");
    assert!(lane.unknown());
    assert_eq!(lane.held(), 12288);
}

#[test]
fn online_between_reads_needs_the_matching_started() {
    let (mut lane, worker, events) = opening();
    assert_eq!(lane.clear_state(Instant::now()), State::Requested);
    events.send(Event::Started).unwrap();
    assert!(worker.report(Report::Online));
    assert!(lane.collect_report().is_none());
    assert!(lane.available());
    assert_eq!(
        lane.clear.deadline(),
        None,
        "offered before consuming Started"
    );
    assert!(!lane.unknown());
    assert_eq!(lane.deadline(), None);
}

#[test]
fn no_started_does_not_authorize_online_and_stop_wins() {
    for stopped in [false, true] {
        let (mut lane, worker, _events) = opening();
        if stopped {
            lane.stop();
        }
        assert!(worker.report(Report::Online));
        assert!(lane.collect_report().is_none());
        assert!(!lane.available());
        assert_eq!(lane.unknown(), !stopped);
        assert!(lane.deadline().is_none());
    }
}
