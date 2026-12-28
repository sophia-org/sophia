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
