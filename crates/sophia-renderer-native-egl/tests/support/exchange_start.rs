#![cfg(test)]
use super::*;

#[test]
fn queued_continue_after_worker_timeout_never_transfers_the_charge() {
    let (push, events) = mpsc::sync_channel(2);
    let (commands, worker) = mpsc::sync_channel(1);
    let mut owner = ClearOwner {
        stopped: Arc::new(AtomicBool::new(false)),
        events,
        commands: Some(commands),
        state: State::Ready,
        until: Instant::now() + LIMIT,
        held: 4096,
    };
    // Model a completed worker-side timeout. Keep the receiver alive during
    // storage teardown exactly as the worker does. The queued send succeeds.
    assert!(matches!(
        worker.recv_timeout(Duration::ZERO),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    assert!(owner.accept(Instant::now()));
    assert_eq!(owner.held(), 4096);
    push.send(Event::Retired).unwrap();
    assert_eq!(
        owner.visit(Instant::now()),
        State::Retired,
        "retirement lost at worker timeout"
    );
    assert_eq!(owner.held(), 0);
}
