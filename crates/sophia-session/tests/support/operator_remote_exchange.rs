#![cfg(test)]
use super::*;
use crate::operator::remote::registered::tests::{agent, pins};
use std::time::Duration;

#[test]
fn remote_pair_second_review_outlives_the_handshake_but_never_the_lease() {
    let mut offer = pins();
    offer.resume = false;
    let mut second = agent();
    second.purpose = Purpose::Enroll;
    second.attempt = 2;
    second.lock_epoch = 0;
    second.lease_ms = 0;
    let facts = offer.facts(None, &second).unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    let expired = Instant::now() - Duration::from_secs(1);
    let end = Instant::now() + Duration::from_secs(30);
    tx.try_send(Request::Agent(facts, [1; 32], end)).unwrap();
    assert!(
        matches!(decision(&rx, Purpose::Enroll, expired), Ok(Request::Agent(_, _, d)) if d == end)
    );
    tx.try_send(Request::Finish(None)).unwrap();
    assert!(decision(&rx, Purpose::Admit, expired).is_err());
    assert!(matches!(
        decision(&rx, Purpose::Enroll, expired),
        Ok(Request::Finish(None))
    ));
    drop(tx);
    assert!(decision(&rx, Purpose::Enroll, end).is_err());
}

#[test]
fn launcher_hangup_is_visible_before_start_even_behind_unread_input() {
    let (channel, mut launcher) = UnixStream::pair().unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let mut intent = pins();
    intent.selection.agent = None;
    let mut exchange =
        Exchange::new(channel, Purpose::Admit, wake.notifier(), intent, None).unwrap();

    // During local review the worker is waiting for Start. Only it may consume input.
    assert!(exchange.launcher_live());
    launcher.write_all(b"x").unwrap();
    assert!(exchange.launcher_live());
    launcher.shutdown(Shutdown::Write).unwrap();
    assert!(!exchange.launcher_live());

    let mut byte = [0];
    exchange.channel.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"x");
}
