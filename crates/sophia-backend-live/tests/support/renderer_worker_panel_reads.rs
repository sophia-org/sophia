#![cfg(test)]
use super::*;

#[test]
fn only_pending_reads_bound_sleep_and_earlier_work_wins() {
    let now = Instant::now();
    let early = now + Duration::from_millis(2);
    let late = now + Duration::from_millis(20);
    let tick = Some(Some(now + Duration::from_millis(4)));
    for wait in [None, Some(None), Some(Some(late))] {
        assert_eq!(cap(wait, false, now), wait);
        assert_eq!(cap(wait, true, now), tick);
    }
    assert_eq!(cap(Some(Some(early)), true, now), Some(Some(early)));
}

#[test]
fn pending_wakes_once_then_idle_blocks_until_command() {
    let (send, receive) = sync_channel(1);
    let (tick, observed) = sync_channel(1);
    let worker = thread::spawn(move || {
        #[cfg(feature = "experimental-shell-capture")]
        let captures = shell_capture::Captures::new(&WorkerControl::default()).unwrap();
        #[cfg(all(
            feature = "experimental-combined-frame-job",
            not(feature = "experimental-shell-capture")
        ))]
        let mut commands = combined::CommandWait::new(&WorkerControl::default()).unwrap();
        for pending in [true, false] {
            let wait = cap(None, pending, Instant::now());
            #[cfg(feature = "experimental-shell-capture")]
            let command = captures
                .next(&receive, wait.is_some(), wait.flatten())
                .unwrap();
            #[cfg(all(
                feature = "experimental-combined-frame-job",
                not(feature = "experimental-shell-capture")
            ))]
            let command = commands.next(&receive, wait).unwrap();
            #[cfg(not(any(
                feature = "experimental-combined-frame-job",
                feature = "experimental-shell-capture"
            )))]
            let command = next(&receive, wait).unwrap();
            if pending {
                assert!(command.is_none());
                tick.send(()).unwrap();
            } else {
                assert!(matches!(command, Some(WorkerCommand::Shutdown)));
            }
        }
    });
    observed.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(
        observed.recv_timeout(Duration::from_millis(24)),
        Err(RecvTimeoutError::Timeout)
    );
    assert!(send.send(WorkerCommand::Shutdown).is_ok());
    worker.join().unwrap();
}
