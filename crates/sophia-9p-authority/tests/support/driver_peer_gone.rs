//! The commit boundary before the server takes another turn. The Mini's three
//! cases, from `driver_darwin.rs` in commit 2570505ae, and a half-close alone.
use super::*;

fn queued() -> (Peer, Window) {
    let (mut p, w, _) = peer();
    p.ok(&io_request(118, 2, 16, &KEY));
    // Leave a complete result read in the socket. A liveness check
    // must neither consume it nor confuse readable data with hangup.
    p.c.write_all(&io_request(116, 2, 16, &[])).unwrap();
    (p, w)
}

#[test]
fn unread_request_survives_the_commit_check() {
    let (mut p, w) = queued();
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::Applied));
    assert!(p.s.next_event(w).is_some());
    assert_eq!(p.reply().0, 117);
}

#[test]
fn end_of_input_with_unread_bytes_cancels_before_delivery() {
    let (mut p, w) = queued();
    p.c.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::GrantEnded));
    assert!(p.s.next_event(w).is_none());
}

#[test]
fn close_with_unread_bytes_cancels_before_delivery() {
    let (mut p, w) = queued();
    drop(p.c);
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::GrantEnded));
    assert!(p.s.next_event(w).is_none());
}

#[test]
fn half_close_alone_cancels_before_delivery() {
    let (mut p, w, _) = peer();
    p.ok(&io_request(118, 2, 16, &KEY));
    p.c.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(p.s.commit_next(&Scene), Some(Outcome::GrantEnded));
    assert!(p.s.next_event(w).is_none());
}
