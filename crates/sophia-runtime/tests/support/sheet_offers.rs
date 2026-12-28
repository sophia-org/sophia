use super::super::super::super::export::{Handle, Node};
use super::*;
use crate::{PanelSheetBinding, SheetOutcome};
use sophia_9p::{Export, OpenFlags};

fn offer(n: u64, f: u64) -> Vec<u8> {
    let mut b = b"SS1O\x60\0\0\0".to_vec();
    for word in [1, 2, TOPOLOGY + 1, 0, n, 11, 1, 21, 5, f, 0] {
        b.extend_from_slice(&word.to_le_bytes());
    }
    b
}

fn ready() -> (Bound, Pipeline, PanelSheetBinding, Handle) {
    let (mut b, client) = one_panel();
    arm(&mut b);
    let _side = queue_sheet(&b);
    b.state.grant_panel_sheet(&mut b.epochs).unwrap();
    let (binding, _, _) = b.state.take_panel_sheet(&b.epochs).unwrap();
    let files = b.wire().export_mut();
    assert!(files.open(&Node::SheetOffer, OpenFlags(0)).is_err());
    let handle = files.open(&Node::SheetOffer, OpenFlags(1)).unwrap();
    assert!(files.open(&Node::SheetOffer, OpenFlags(1)).is_err());
    (b, client, binding, handle)
}

fn write(b: &mut Bound, handle: &mut Handle, bytes: &[u8]) -> Result<u32, Errno> {
    b.wire()
        .export_mut()
        .write(&Node::SheetOffer, handle, 0, bytes)
}

#[test]
fn wrong_or_busy_sheet_offer_never_changes_the_counter() {
    let (mut b, _client, binding, mut h) = ready();
    let first = offer(1, 0);
    for i in 0..first.len() {
        let mut bad = first.clone();
        bad[i] ^= 1;
        assert!(write(&mut b, &mut h, &bad).is_err(), "offset {i}");
    }
    assert!(write(&mut b, &mut h, &first[..95]).is_err());
    assert_eq!(write(&mut b, &mut h, &first), Ok(96));
    assert!(write(&mut b, &mut h, &offer(2, 0)).is_err());
    let token = b
        .state
        .poll_panel_sheet(&b.epochs, &binding)
        .unwrap()
        .unwrap();
    assert!(
        b.state
            .poll_panel_sheet(&b.epochs, &binding)
            .unwrap()
            .is_none()
    );
    assert!(write(&mut b, &mut h, &offer(2, 0)).is_err());
    b.state
        .release_panel_sheet(&b.epochs, &binding, token, SheetOutcome::Copied)
        .unwrap();
    assert!(write(&mut b, &mut h, &first).is_err());
    assert_eq!(write(&mut b, &mut h, &offer(2, 0)), Ok(96));
}

#[test]
fn redraw_during_drawing_releases_the_old_offer_without_a_copy() {
    let (mut b, _client, binding, mut h) = ready();
    assert!(!b.state.request_panel_redraw(&b.epochs, &binding).unwrap());
    write(&mut b, &mut h, &offer(1, 0)).unwrap();
    let one = b
        .state
        .poll_panel_sheet(&b.epochs, &binding)
        .unwrap()
        .unwrap();
    assert!(b.state.request_panel_redraw(&b.epochs, &binding).unwrap());
    assert!(write(&mut b, &mut h, &offer(2, 1)).is_err());
    b.state
        .release_panel_sheet(&b.epochs, &binding, one, SheetOutcome::Withdrawn)
        .unwrap();
    write(&mut b, &mut h, &offer(2, 1)).unwrap();
    assert!(b.state.request_panel_redraw(&b.epochs, &binding).unwrap());
    let size = b.wire().export().journal().size();
    assert!(
        b.state
            .poll_panel_sheet(&b.epochs, &binding)
            .unwrap()
            .is_none()
    );
    assert_eq!(b.wire().export().journal().size(), size + 96);
    write(&mut b, &mut h, &offer(3, 1)).unwrap();
    assert!(
        b.state
            .poll_panel_sheet(&b.epochs, &binding)
            .unwrap()
            .is_none()
    );
    write(&mut b, &mut h, &offer(4, 2)).unwrap();
    let four = b
        .state
        .poll_panel_sheet(&b.epochs, &binding)
        .unwrap()
        .unwrap();
    assert_eq!((four.number(), four.freshness()), (4, 2));
}

#[test]
fn matching_words_on_a_different_connection_cannot_release_a_sheet() {
    let (mut b, _client, binding, mut h) = ready();
    let (mut other, _client2, binding2, mut h2) = ready();
    write(&mut b, &mut h, &offer(1, 0)).unwrap();
    write(&mut other, &mut h2, &offer(1, 0)).unwrap();
    let one = b
        .state
        .poll_panel_sheet(&b.epochs, &binding)
        .unwrap()
        .unwrap();
    let two = other
        .state
        .poll_panel_sheet(&other.epochs, &binding2)
        .unwrap()
        .unwrap();
    let base = other.wire().export().journal().size();
    assert!(
        other
            .state
            .release_panel_sheet(&other.epochs, &binding2, one, SheetOutcome::Copied)
            .is_err()
    );
    assert_eq!(other.wire().export().journal().size(), base);
    assert!(write(&mut other, &mut h2, &offer(2, 0)).is_err());
    other.live.store(false, Ordering::SeqCst);
    assert!(
        other
            .state
            .release_panel_sheet(&other.epochs, &binding2, two, SheetOutcome::Late)
            .is_err()
    );
    assert_eq!(other.wire().export().journal().size(), base);
}

#[test]
fn withdrawn_is_the_only_safe_disposition_across_an_unlock() {
    let (mut b, _client, binding, mut h) = ready();
    write(&mut b, &mut h, &offer(1, 0)).unwrap();
    let token = b
        .state
        .poll_panel_sheet(&b.epochs, &binding)
        .unwrap()
        .unwrap();
    b.state.request_panel_redraw(&b.epochs, &binding).unwrap();
    assert!(
        b.state
            .release_panel_sheet(&b.epochs, &binding, token, SheetOutcome::Copied)
            .is_err()
    );
    assert!(write(&mut b, &mut h, &offer(2, 1)).is_err());
    b.wire().export_mut().release(Node::SheetOffer, Some(h));
    assert!(b.state.poll_panel_sheet(&b.epochs, &binding).is_err());
}
