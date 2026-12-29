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
fn initial_sheet_covers_the_entire_discovery_and_only_the_first_turn() {
    use sophia_9p::ReadOutcome;
    let (mut b, _client, binding, mut h) = ready();
    let files = b.wire().export_mut();
    let mut read = files.open(&Node::Sheet, OpenFlags(0)).unwrap();
    let ReadOutcome::Ready(data) = files.read(&Node::Sheet, &mut read, 0, 128).unwrap() else {
        panic!("missing published sheet")
    };
    let record: [u8; 128] = data.to_vec().try_into().unwrap();
    let matches = |b: &mut Bound, bytes: &[u8; 128]| {
        b.state
            .connection(&mut b.epochs)
            .initial_sheet_matches(&binding, bytes)
    };
    assert!(matches(&mut b, &record).unwrap());
    for i in 0..record.len() {
        let mut changed = record;
        changed[i] ^= 1;
        assert!(
            !matches(&mut b, &changed).unwrap(),
            "changed discovery at byte {i}"
        );
    }
    let (mut other, _other_client, _, _) = ready();
    assert!(matches(&mut other, &record).is_err());
    write(&mut b, &mut h, &offer(1, 0)).unwrap();
    assert!(!matches(&mut b, &record).unwrap());
    let token = b
        .state
        .poll_panel_sheet(&b.epochs, &binding)
        .unwrap()
        .unwrap();
    b.state
        .release_panel_sheet(&mut b.epochs, &binding, token, SheetOutcome::Withdrawn)
        .unwrap();
    assert!(!matches(&mut b, &record).unwrap());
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
        .release_panel_sheet(&mut b.epochs, &binding, token, SheetOutcome::Copied)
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
        .release_panel_sheet(&mut b.epochs, &binding, one, SheetOutcome::Withdrawn)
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
            .release_panel_sheet(&mut other.epochs, &binding2, one, SheetOutcome::Copied)
            .is_err()
    );
    assert_eq!(other.wire().export().journal().size(), base);
    assert!(write(&mut other, &mut h2, &offer(2, 0)).is_err());
    other.live.store(false, Ordering::SeqCst);
    assert!(
        other
            .state
            .release_panel_sheet(&mut other.epochs, &binding2, two, SheetOutcome::Late)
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
            .release_panel_sheet(&mut b.epochs, &binding, token, SheetOutcome::Copied)
            .is_err()
    );
    assert!(write(&mut b, &mut h, &offer(2, 1)).is_err());
    b.wire().export_mut().release(Node::SheetOffer, Some(h));
    assert!(b.state.poll_panel_sheet(&b.epochs, &binding).is_err());
}

#[test]
fn copied_means_leaseable_and_only_copies_advance_the_generation() {
    use SheetOutcome::*;
    let (mut b, _client, binding, mut h) = ready();
    let mut generation = 0;
    for (n, answer) in [Late, Withdrawn, Copied, Late, Copied]
        .into_iter()
        .enumerate()
    {
        let number = n as u64 + 1;
        write(&mut b, &mut h, &offer(number, 0)).unwrap();
        let token = b
            .state
            .poll_panel_sheet(&b.epochs, &binding)
            .unwrap()
            .unwrap();
        let id = ContentResourceId {
            id: 1,
            generation: generation + 1,
        };
        let store = b.epochs.resources(GRANT).unwrap();
        assert!(store.lease(GRANT, id).is_err());
        b.state
            .release_panel_sheet(&mut b.epochs, &binding, token, answer)
            .unwrap();
        let store = b.epochs.resources(GRANT).unwrap();
        assert!(
            store.pending_event().is_none(),
            "no duplicate admission reply"
        );
        let lease = store.lease(GRANT, id);
        if answer == Copied {
            let pixels = lease.expect("Copied without a usable generation");
            assert_eq!(pixels.description().resource, id);
            assert_eq!(
                pixels.description().width_px,
                binding.snapshot().pixel.width
            );
            assert_eq!(
                pixels.description().height_px,
                binding.snapshot().pixel.height
            );
            assert!(pixels.cpu_bytes().is_none() && pixels.into_cpu().is_err());
            generation += 1;
        } else {
            assert!(lease.is_err());
        }
    }
}

fn copied(b: &mut Bound, binding: &PanelSheetBinding, h: &mut Handle, n: u64) -> crate::SheetKey {
    write(b, h, &offer(n, 0)).unwrap();
    let token = b
        .state
        .poll_panel_sheet(&b.epochs, binding)
        .unwrap()
        .unwrap();
    b.state
        .release_panel_sheet(&mut b.epochs, binding, token, SheetOutcome::Copied)
        .unwrap()
        .unwrap()
}

#[test]
fn same_numbers_never_select_another_copy_and_retirement_waits_for_last_lease() {
    let (mut b, _client, mut binding, mut h) = ready();
    let (mut other, _peer, binding2, mut h2) = ready();
    let wake = sophia_wake::Wake::new().unwrap();
    binding.notify_on_retirement(wake.notifier());
    let key = copied(&mut b, &binding, &mut h, 1);
    let unrelated = copied(&mut other, &binding2, &mut h2, 1);
    let id = ContentResourceId {
        id: 1,
        generation: 1,
    };
    let store = b.epochs.resources_mut(GRANT).unwrap();
    let pixels = store.lease(GRANT, id).unwrap();
    let last = pixels.clone();
    assert!(key.matches(&pixels));
    assert!(!unrelated.matches(&pixels));
    let size = pixels.description().total_bytes;
    assert_eq!(store.usage().resident, size);
    store
        .retire(
            tx(6),
            &ContentResourceRetire {
                grant: GRANT,
                resource: id,
            },
        )
        .unwrap();
    drop(pixels);
    store.collect();
    assert!(store.pending_event().is_none());
    assert!(key.alive() && key.matches(&last));
    assert_eq!(store.usage().retiring, size);
    assert!(!wake.wait(Some(Instant::now())).unwrap());
    drop(last);
    assert!(
        wake.wait(Some(Instant::now() + Duration::from_millis(100)))
            .unwrap()
    );
    store.collect();
    assert!(store.confirm_isb_release(id).is_err());
    let event = store.take_event().unwrap();
    assert_eq!(event.transaction, tx(6));
    assert!(
        matches!(event.record, ShellContentRecord::ResourceReleased(r) if r.resource == id && r.reason == 0)
    );
    assert!(key.alive());
    store.confirm_isb_release(id).unwrap();
    assert!(!key.alive());
    assert_eq!(store.usage().backing, 0);
    assert!(unrelated.alive());
}

#[test]
fn stale_or_unadmitted_offer_cannot_spend_a_generation_or_send_copied() {
    let (mut b, _client, binding, mut h) = ready();
    write(&mut b, &mut h, &offer(1, 0)).unwrap();
    let token = b
        .state
        .poll_panel_sheet(&b.epochs, &binding)
        .unwrap()
        .unwrap();
    b.state.request_panel_redraw(&b.epochs, &binding).unwrap();
    let before = b.wire().export().journal().size();
    assert!(
        b.state
            .release_panel_sheet(&mut b.epochs, &binding, token, SheetOutcome::Copied)
            .is_err()
    );
    assert_eq!(before, b.wire().export().journal().size());
    assert_eq!(b.epochs.resources(GRANT).unwrap().usage().backing, 0);
}
