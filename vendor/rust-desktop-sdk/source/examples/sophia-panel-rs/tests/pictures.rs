//! Session may cancel a loan in ordinary use, such as when memory is short.
#![allow(dead_code)]
#[path = "../src/pictures.rs"]
mod pictures;
use pictures::{Picture, Pictures, RETRY, Use};
use sophia_shell_protocol::{ContentGrant, ContentResourceId, ContentResourceStatus};
use std::time::{Duration, Instant};

fn lent(popout: bool) -> (Pictures, ContentResourceStatus) {
    let id = ContentResourceId {
        id: 1,
        generation: 1,
    };
    let mut pictures = Pictures::new();
    pictures.bar_dirty = false;
    pictures.list.push(Picture {
        id,
        popout,
        state: Use::Lent,
    });
    let status = ContentResourceStatus {
        grant: ContentGrant {
            connection_epoch: 1,
            content_grant_epoch: 1,
        },
        resource: id,
        status: 4,
        reason: 11,
        next_ordinal: 0,
        admitted_bytes: 0,
    };
    (pictures, status)
}

#[test]
fn a_cancelled_first_bar_is_drawn_again_after_a_pause() {
    let (mut pictures, status) = lent(false);
    let now = Instant::now();
    assert!(!pictures.status(&status, now).unwrap());
    assert!(pictures.bar_dirty);
    assert_eq!(pictures.find(false, Use::Free), Some(0));
    assert!(pictures.waiting(now));
    assert!(pictures.waiting(now + RETRY - Duration::from_millis(1)));
    assert!(!pictures.waiting(now + RETRY));
}

#[test]
fn a_cancelled_popout_waits_and_leaves_the_bar_alone() {
    let (mut pictures, status) = lent(true);
    let now = Instant::now();
    pictures.status(&status, now).unwrap();
    assert!(!pictures.bar_dirty);
    assert_eq!(pictures.find(true, Use::Free), Some(0));
    assert!(pictures.waiting(now));
}

#[test]
fn acceptance_needs_no_pause_and_only_a_retired_picture_is_released() {
    let (mut pictures, mut status) = lent(false);
    (status.status, status.reason) = (2, 0);
    let now = Instant::now();
    assert!(pictures.status(&status, now).unwrap());
    assert!(!pictures.waiting(now));
    assert!(pictures.status(&status, now).is_err());
    assert!(pictures.released(status.resource).is_err());
    pictures.list[0].state = Use::Retiring;
    pictures.released(status.resource).unwrap();
    assert_eq!(pictures.find(false, Use::Free), Some(0));
}

/// The same steps as `cleanup_pause` in the C panel's test.
#[test]
fn a_cancelled_cleanup_waits_in_full_and_one_click_brings_it_forward_once() {
    const MS: Duration = Duration::from_millis(1);
    let (mut pictures, status) = lent(false);
    let now = Instant::now();
    assert_eq!(pictures.sleep(now, now), RETRY);
    pictures.cleanup_cancelled(now);
    // The panel wakes when the pause ends, whatever woke it before.
    let end = now + RETRY;
    assert_eq!(pictures.sleep(end - MS, end - MS), MS);
    // The pause keeps its last fraction of a millisecond, and the sleep covers it.
    let last = end - Duration::from_nanos(1);
    assert!(pictures.waiting(last) && !pictures.waiting(end));
    assert_eq!(pictures.sleep(last, last), Duration::from_nanos(1));
    // It ended after the panel last looked, so the panel looks again at once.
    assert_eq!(pictures.sleep(end - MS, end), Duration::ZERO);
    assert_eq!(pictures.sleep(end - MS, end + MS), Duration::ZERO);
    assert_eq!(pictures.sleep(end, end), RETRY);
    // No allocation answer, popout click or cancelled picture moves the end.
    pictures.resume(false, now);
    pictures.status(&status, now + 500 * MS).unwrap();
    assert!(pictures.waiting(now + RETRY - MS));
    assert!(!pictures.waiting(now + RETRY));
    // One click on the bar does. If that attempt fails, nothing does.
    pictures.resume(true, now);
    assert!(!pictures.waiting(now));
    pictures.cleanup_cancelled(now);
    pictures.resume(true, now);
    assert!(pictures.waiting(now + RETRY - MS));
    // A click after the pause does not count. The timed attempt ends the rule.
    pictures.resume(true, now + RETRY);
    pictures.cleanup_cancelled(now + RETRY);
    pictures.resume(true, now + RETRY);
    assert!(!pictures.waiting(now + RETRY));
    // An attempt that ended in any other way does not make the next wait full.
    pictures.attempt_ended();
    pictures.cleanup_cancelled(now + RETRY);
    pictures.resume(true, now + RETRY);
    assert!(!pictures.waiting(now + RETRY));
    pictures.attempt_ended();
    // The panel's own pause ends as before.
    pictures.turned_down(now + RETRY);
    assert!(pictures.waiting(now + RETRY));
    pictures.resume(false, now + RETRY);
    assert!(!pictures.waiting(now + RETRY));
}
