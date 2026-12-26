use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use rustix::io::Errno;
use sophia_protocol::NamespaceId;
use sophia_x_authority::{
    ConnectionEnd, ConnectionNotifier, ConnectionWait, ConnectionWake, NotifierRegistry,
    WakeAttempt, XInputAuthorityState, deliver_wake, wake_attempt,
};

fn pair() -> (UnixStream, UnixStream) {
    UnixStream::pair().expect("a socket pair")
}

fn registry_with(notifier: &ConnectionNotifier) -> NotifierRegistry {
    let mut registry = NotifierRegistry::default();
    registry.register(notifier);
    registry
}

#[test]
fn a_wake_raised_before_the_wait_begins_is_still_delivered() {
    let (ours, _peer) = pair();
    let notifier = ConnectionNotifier::new().expect("an eventfd");
    let mut registry = registry_with(&notifier);
    // The wake happens first, with nobody yet waiting.
    registry.notify_all();

    let mut wait = ConnectionWait::new(ours.as_fd(), &notifier);
    let wake = wait
        .wait_until(Some(Instant::now() + Duration::from_secs(5)))
        .expect("the wait to complete");

    assert_eq!(wake, ConnectionWake::Notified);
}

#[test]
fn unread_pipelined_bytes_are_not_a_wake_reason() {
    let (ours, mut peer) = pair();
    peer.write_all(b"a pipelined request").expect("the write");
    let notifier = ConnectionNotifier::new().expect("an eventfd");

    let mut wait = ConnectionWait::new(ours.as_fd(), &notifier);
    let wake = wait
        .wait_until(Some(Instant::now() + Duration::from_millis(50)))
        .expect("the wait to complete");

    // A wait that included POLLIN would report readiness immediately and
    // forever, though the peer has done nothing that concerns this wait.
    assert_eq!(wake, ConnectionWake::Deadline);
    assert!(!wait.half_closed());
    // One round, spent blocked in poll for the whole deadline. Asking for
    // POLLIN would return it at once with the buffered bytes set and spin
    // here until the deadline instead, which the outcome alone would hide.
    assert_eq!(wait.poll_rounds(), 1);
}

#[test]
fn a_departed_peer_ends_the_wait() {
    let (ours, peer) = pair();
    drop(peer);
    let notifier = ConnectionNotifier::new().expect("an eventfd");

    let mut wait = ConnectionWait::new(ours.as_fd(), &notifier);
    let wake = wait
        .wait_until(Some(Instant::now() + Duration::from_secs(5)))
        .expect("the wait to complete");

    assert_eq!(wake, ConnectionWake::Departed);
}

#[test]
fn a_half_closed_peer_neither_ends_the_wait_nor_spins_it() {
    let (mut ours, mut peer) = pair();
    peer.write_all(b"buffered").expect("the write");
    peer.shutdown(std::net::Shutdown::Write)
        .expect("the half close");
    let notifier = ConnectionNotifier::new().expect("an eventfd");
    let mut registry = registry_with(&notifier);

    let mut wait = ConnectionWait::new(ours.as_fd(), &notifier);
    // No thread and no sleep: a wake raised by a timer could land before
    // the first poll on a stalled machine and hide the half close.
    // A thread preempted past the deadline before its first poll returns
    // Deadline having looked at nothing, so the wait is armed again until
    // it has polled.
    let mut wake = ConnectionWake::Deadline;
    for _ in 0..8 {
        wake = wait
            .wait_until(Some(Instant::now() + Duration::from_millis(50)))
            .expect("the wait to complete");
        if wait.poll_rounds() > 0 {
            break;
        }
    }

    // Half-close is recorded, not treated as departure: the peer is still
    // owed replies for what it already sent.
    assert_eq!(wake, ConnectionWake::Deadline);
    assert!(wait.half_closed());
    // POLLRDHUP stays set once raised. Without dropping interest in it the
    // loop would run for the whole deadline at the speed of poll; with the
    // latch it runs at most twice, once to see it and once blocked.
    assert!(
        wait.poll_rounds() <= 2,
        "spun {} rounds",
        wait.poll_rounds()
    );

    registry.notify_all();
    let wake = wait
        .wait_until(Some(Instant::now() + Duration::from_secs(5)))
        .expect("the wait to complete");
    assert_eq!(wake, ConnectionWake::Notified);
    assert!(
        wait.poll_rounds() <= 3,
        "spun {} rounds",
        wait.poll_rounds()
    );

    // And the half close discarded nothing the peer had already sent.
    let mut buffered = [0u8; 8];
    ours.read_exact(&mut buffered).expect("the buffered bytes");
    assert_eq!(&buffered, b"buffered");
}

/// The socket is untouched and the peer stays, so only the server's own word
/// can end these waits.
#[test]
fn ending_the_connection_ends_every_wait_on_it() {
    let end = ConnectionEnd::default();
    let waits: Vec<_> = (0..2)
        .map(|_| {
            let notifier = end.notifier().expect("an eventfd");
            std::thread::spawn(move || {
                let (ours, _peer) = pair();
                ConnectionWait::new(ours.as_fd(), &notifier)
                    .wait_until(Some(Instant::now() + Duration::from_secs(5)))
                    .expect("the wait to complete")
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(100));
    end.end();
    for wait in waits {
        let wake = wait.join().expect("a waiting thread");
        assert_eq!(wake, ConnectionWake::Departed);
    }

    // A notifier made after the end finds the mark.
    let (ours, _peer) = pair();
    let late = end.notifier().expect("an eventfd");
    let wake = ConnectionWait::new(ours.as_fd(), &late)
        .wait_until(Some(Instant::now() + Duration::from_secs(5)))
        .expect("the wait to complete");
    assert_eq!(wake, ConnectionWake::Departed);
}

/// FreeBSD answers our own shutdown with `POLLRDHUP` alone while the peer
/// stays, and an empty interest then hears nothing more.
#[test]
fn our_own_shutdown_ends_the_wait_while_the_peer_stays() {
    let (ours, _peer) = pair();
    ours.shutdown(std::net::Shutdown::Both)
        .expect("our shutdown");
    let notifier = ConnectionNotifier::new().expect("an eventfd");

    let wake = ConnectionWait::new(ours.as_fd(), &notifier)
        .wait_until(Some(Instant::now() + Duration::from_secs(3)))
        .expect("the wait to complete");

    assert_eq!(wake, ConnectionWake::Departed);
}

#[test]
fn a_half_closed_peer_that_leaves_during_the_wait_ends_it() {
    let (ours, peer) = pair();
    peer.shutdown(std::net::Shutdown::Write)
        .expect("the half close");
    let notifier = ConnectionNotifier::new().expect("an eventfd");
    // The close has to come while the wait sleeps: a poll that begins after it
    // reports the hangup on every host.
    let leaving = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(peer);
    });

    let wake = ConnectionWait::new(ours.as_fd(), &notifier)
        .wait_until(Some(Instant::now() + Duration::from_secs(3)))
        .expect("the wait to complete");

    leaving.join().expect("the leaving peer");
    assert_eq!(wake, ConnectionWake::Departed);
}

#[test]
fn a_peer_that_only_stopped_reading_does_not_end_the_wait() {
    let (ours, peer) = pair();
    peer.shutdown(std::net::Shutdown::Read)
        .expect("the half close");
    let notifier = ConnectionNotifier::new().expect("an eventfd");

    let mut wait = ConnectionWait::new(ours.as_fd(), &notifier);
    let wake = wait
        .wait_until(Some(Instant::now() + Duration::from_millis(1500)))
        .expect("the wait to complete");

    assert_eq!(wake, ConnectionWake::Deadline);
    assert!(!wait.half_closed());
}

/// Half-closed peers that stay keep waiting, and a hundred of them together
/// cost at most two short polls a second each.
#[test]
fn a_hundred_half_closed_peers_wait_without_spinning() {
    let waits: Vec<_> = (0..100)
        .map(|_| {
            std::thread::spawn(|| {
                let (ours, peer) = pair();
                peer.shutdown(std::net::Shutdown::Write)
                    .expect("the half close");
                let notifier = ConnectionNotifier::new().expect("an eventfd");
                let mut wait = ConnectionWait::new(ours.as_fd(), &notifier);
                let wake = wait
                    .wait_until(Some(Instant::now() + Duration::from_millis(2500)))
                    .expect("the wait to complete");
                (wake, wait.poll_rounds())
            })
        })
        .collect();

    let mut rounds = 0;
    for wait in waits {
        let (wake, polled) = wait.join().expect("a waiting thread");
        assert_eq!(wake, ConnectionWake::Deadline);
        rounds += polled;
    }
    // One poll each to see the half close, then two for each second begun.
    assert!(rounds <= 100 * (1 + 2 * 3), "{rounds} polls");
}

#[test]
fn a_registry_forgets_a_subscriber_that_departed() {
    let notifier = ConnectionNotifier::new().expect("an eventfd");
    let mut registry = registry_with(&notifier);
    assert_eq!(registry.subscriber_count(), 1);

    drop(notifier);
    registry.notify_all();

    assert_eq!(registry.subscriber_count(), 0);
}

#[test]
fn parking_repeatedly_does_not_grow_the_subscriber_list() {
    let notifier = ConnectionNotifier::new().expect("an eventfd");
    let mut registry = NotifierRegistry::default();
    for _ in 0..32 {
        registry.register(&notifier);
    }
    assert_eq!(registry.subscriber_count(), 1);
}

/// The three ways a server grab can end, each of which must wake whoever
/// parked behind it. A release that forgets to wake parks the waiter
/// forever, because the wait has no backstop timer by design.
fn parked_waiter() -> (NamespaceId, ConnectionNotifier, XInputAuthorityState) {
    let namespace = NamespaceId::from_raw(1);
    let notifier = ConnectionNotifier::new().expect("an eventfd");
    let mut authority = XInputAuthorityState::default();
    authority
        .grab_server(namespace, 7)
        .expect("the grab to be taken");
    authority.await_server_grab(namespace, &notifier);
    (namespace, notifier, authority)
}

fn woke(notifier: &ConnectionNotifier) -> bool {
    let (ours, _peer) = pair();
    let mut wait = ConnectionWait::new(ours.as_fd(), notifier);
    wait.wait_until(Some(Instant::now() + Duration::from_millis(50)))
        .expect("the wait to complete")
        == ConnectionWake::Notified
}

#[test]
fn releasing_the_server_grab_wakes_a_parked_connection() {
    let (namespace, notifier, mut authority) = parked_waiter();
    authority.ungrab_server(namespace, 7);
    assert!(woke(&notifier));
}

#[test]
fn revoking_the_security_epoch_wakes_a_parked_connection() {
    let (_namespace, notifier, mut authority) = parked_waiter();
    authority.advance_security_epoch();
    assert!(woke(&notifier));
}

#[test]
fn the_grab_holder_disconnecting_wakes_a_parked_connection() {
    let (_namespace, notifier, mut authority) = parked_waiter();
    authority.cleanup_owner(7);
    assert!(woke(&notifier));
}

#[test]
fn another_clients_ungrab_does_not_wake_a_connection_still_blocked() {
    let (namespace, notifier, mut authority) = parked_waiter();
    // Client 9 never held the grab, so its release changes nothing and
    // the parked connection must stay parked.
    authority.ungrab_server(namespace, 9);
    assert!(!woke(&notifier));
}

#[test]
fn an_interrupted_wake_is_retried_rather_than_treated_as_delivered() {
    // A signal arriving mid-write delivers nothing. Counting it as success
    // loses the only wake the waiter will ever get, and this wait has no
    // backstop timer to recover from that.
    assert_eq!(wake_attempt(Errno::INTR), WakeAttempt::Retry);
}

#[test]
fn only_a_saturated_counter_means_the_wake_is_already_pending() {
    // A counter one short of overflowing refuses further adds, but a waiter
    // reading it still sees a nonzero count, so the wake is genuinely there.
    assert_eq!(wake_attempt(Errno::AGAIN), WakeAttempt::Pending);
    // Everything else is a descriptor that cannot carry a wake at all, and
    // reporting it as pending would park a connection forever.
    for broken in [Errno::BADF, Errno::INVAL, Errno::IO, Errno::PIPE] {
        assert_eq!(wake_attempt(broken), WakeAttempt::Unusable);
    }
}

#[test]
fn repeated_wakes_coalesce_into_one_delivered_notification() {
    let (ours, _peer) = pair();
    let notifier = ConnectionNotifier::new().expect("an eventfd");
    let mut registry = registry_with(&notifier);
    for _ in 0..1024 {
        registry.notify_all();
    }
    // Every subscriber survived, so no write was classified as unusable.
    assert_eq!(registry.subscriber_count(), 1);

    let mut wait = ConnectionWait::new(ours.as_fd(), &notifier);
    let wake = wait
        .wait_until(Some(Instant::now() + Duration::from_secs(5)))
        .expect("the wait to complete");
    assert_eq!(wake, ConnectionWake::Notified);
}

#[test]
fn a_grab_held_across_connection_churn_does_not_accumulate_subscribers() {
    // The grab holder never releases, so notify_all never runs and never
    // prunes. Without pruning at registration this would grow by one dead
    // entry per connection that parked and left.
    let mut registry = NotifierRegistry::default();
    for _ in 0..1024 {
        let notifier = ConnectionNotifier::new().expect("an eventfd");
        registry.register(&notifier);
    }
    assert!(
        registry.subscriber_count() <= 2,
        "churn left {} subscribers",
        registry.subscriber_count()
    );
}

#[test]
fn an_interrupted_wake_is_written_again_until_it_lands() {
    let mut attempts = 0usize;
    let delivered = deliver_wake(|| {
        attempts += 1;
        if attempts < 3 {
            Err(Errno::INTR)
        } else {
            Ok(8)
        }
    });

    assert!(delivered);
    // Two interruptions, then the write that actually carried the wake. A
    // loop that gave up on the first would leave the waiter parked forever.
    assert_eq!(attempts, 3);
}

#[test]
fn a_wake_onto_an_unusable_descriptor_is_not_retried_forever() {
    let mut attempts = 0usize;
    let delivered = deliver_wake(|| {
        attempts += 1;
        Err(Errno::BADF)
    });

    assert!(!delivered);
    assert_eq!(attempts, 1);
}
