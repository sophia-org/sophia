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
