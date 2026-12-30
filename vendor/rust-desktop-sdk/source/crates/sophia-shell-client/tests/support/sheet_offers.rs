use super::{Peer, ShellConnection, WAIT, discovery, peer};
use sophia_shell_client::panel_sheet::Status;
use std::time::Instant;

fn record(magic: &[u8; 4], seq: u64, number: u64, freshness: u64, status: u64) -> Vec<u8> {
    let mut b = magic.to_vec();
    b.extend(96u32.to_le_bytes());
    for w in [41, 9, 41, seq, number, 11, 1, 21, 5, freshness, status] {
        b.extend(w.to_le_bytes());
    }
    b
}

fn drive(c: &mut ShellConnection, p: &mut Peer, done: impl Fn(&ShellConnection, &Peer) -> bool) {
    let until = Instant::now() + WAIT;
    loop {
        assert!(Instant::now() < until);
        p.pump();
        c.poll_io().unwrap();
        if done(c, p) {
            return;
        }
    }
}

fn open() -> (ShellConnection, Peer) {
    let (mut c, mut p) = discovery::allocated();
    p.objects.insert(
        "sheet".into(),
        peer::Object {
            qid: 51,
            bytes: discovery::bytes(),
            chunk: 43,
        },
    );
    c.begin_panel_sheet().unwrap();
    drive(&mut c, &mut p, |c, p| {
        p.walk_count("sheet-offer") == 1 && c.io_interest().unwrap().immediate
    });
    assert!(c.offer_panel_sheet(1, 0).is_err());
    c.take_panel_sheet_layout().unwrap().unwrap();
    assert_eq!(c.panel_sheet_freshness(), Some(0));
    (c, p)
}

fn offer(c: &mut ShellConnection, p: &mut Peer, n: u64, f: u64) -> u16 {
    c.offer_panel_sheet(n, f).unwrap();
    assert!(c.offer_panel_sheet(n + 1, f).is_err());
    drive(c, p, |_, p| !p.offers.is_empty());
    let held = p.offers.pop_front().unwrap();
    assert_eq!(held.data, record(b"SS1O", 0, n, f, 0));
    held.tag
}

fn event(c: &mut ShellConnection, p: &mut Peer, magic: &[u8; 4], n: u64, f: u64, status: u64) {
    let seq = p.take_sequence();
    let b = record(magic, seq, n, f, status);
    for part in b.chunks(3) {
        p.push(part.to_vec());
        drive(c, p, |_, p| p.events_read.is_some());
    }
    drive(c, p, |_, p| {
        p.acks.last().is_some_and(|a| a.sequence == seq)
    });
}

#[test]
fn redraw_during_loan_and_both_release_orders() {
    let (mut c, mut p) = open();
    c.set_automatic_event_delivery(false).unwrap();
    assert!(c.offer_panel_sheet(0, 0).is_err());
    assert!(c.offer_panel_sheet(2, 0).is_err());
    let first = offer(&mut c, &mut p, 1, 0);
    event(&mut c, &mut p, b"SS1N", 0, 1, 0);
    assert_eq!(c.panel_sheet_freshness(), Some(1));
    assert!(c.io_interest().unwrap().immediate);
    assert_eq!(c.take_panel_sheet_redraw(), Some(1));
    assert_eq!(c.take_panel_sheet_redraw(), None);
    assert!(c.offer_panel_sheet(2, 1).is_err());
    event(&mut c, &mut p, b"SS1R", 1, 0, 2);
    assert!(c.take_panel_sheet_release().is_none());
    p.answer_write(first, 96);
    c.poll_io().unwrap();
    assert!(c.io_interest().unwrap().immediate);
    assert!(c.offer_panel_sheet(2, 1).is_err());
    let r = c.take_panel_sheet_release().unwrap();
    assert_eq!(
        (r.number(), r.freshness(), r.status()),
        (1, 0, Status::Withdrawn)
    );
    assert!(c.offer_panel_sheet(1, 1).is_err());
    assert!(c.offer_panel_sheet(2, 0).is_err());
    for (n, code, status) in [(2, 1, Status::Copied), (3, 3, Status::Late)] {
        let tag = offer(&mut c, &mut p, n, 1);
        p.answer_write(tag, 96);
        c.poll_io().unwrap();
        assert!(c.take_panel_sheet_release().is_none());
        event(&mut c, &mut p, b"SS1R", n, 1, code);
        let r = c.take_panel_sheet_release().unwrap();
        assert_eq!((r.number(), r.freshness(), r.status()), (n, 1, status));
        assert!(c.take_panel_sheet_release().is_none());
    }
    assert_eq!(p.walk_count("sheet-offer"), 1);
}

fn terminal(c: &mut ShellConnection, p: &mut Peer) {
    let until = Instant::now() + WAIT;
    while c.io_interest().is_ok() {
        assert!(Instant::now() < until);
        p.pump();
        if c.poll_io().is_err() {
            break;
        }
    }
    assert!(c.offer_panel_sheet(2, 0).is_err());
    assert!(c.take_panel_sheet_release().is_none());
}

#[test]
fn mismatched_release_never_returns_custody() {
    for offset in [0, 4, 8, 16, 24, 32, 40, 48, 56, 64, 72, 80, 88] {
        let (mut c, mut p) = open();
        let tag = offer(&mut c, &mut p, 1, 0);
        p.answer_write(tag, 96);
        let mut b = record(b"SS1R", p.take_sequence(), 1, 0, 1);
        b[offset] = 0xff;
        if offset == 32 {
            b[32..40].fill(0);
        }
        p.push(b);
        terminal(&mut c, &mut p);
    }
}

#[test]
fn held_release_with_short_write_or_disconnect_stays_unknown() {
    for close in [false, true] {
        let (mut c, mut p) = open();
        let tag = offer(&mut c, &mut p, 1, 0);
        event(&mut c, &mut p, b"SS1R", 1, 0, 1);
        if close {
            p.close();
        } else {
            p.answer_write(tag, 95);
        }
        terminal(&mut c, &mut p);
    }
}

#[test]
fn invalid_or_replayed_freshness_is_terminal() {
    for (n, f, status) in [(0, 1, 0), (1, 2, 0), (0, 3, 0), (0, 2, 1)] {
        let (mut c, mut p) = open();
        event(&mut c, &mut p, b"SS1N", 0, 1, 0);
        let b = record(b"SS1N", p.take_sequence(), n, f, status);
        p.push(b);
        terminal(&mut c, &mut p);
    }
}

#[test]
fn no_sheet_events_or_offers_on_ordinary_or_transfer_connections() {
    for (revision, mask) in [(6, 0x81), (16, 0x0200_0781)] {
        let (mut c, mut p) = discovery::connect(revision, mask);
        assert!(c.offer_panel_sheet(1, 0).is_err());
        let b = record(b"SS1N", p.take_sequence(), 0, 1, 0);
        p.push(b);
        terminal(&mut c, &mut p);
        assert_eq!(p.walk_count("sheet-offer"), 0);
    }
}

#[test]
fn coalesced_redraw_and_release_are_independent_wakes() {
    let (mut c, mut p) = open();
    let tag = offer(&mut c, &mut p, 1, 0);
    p.answer_write(tag, 96);
    let mut bytes = record(b"SS1N", p.take_sequence(), 0, 1, 0);
    bytes.extend(record(b"SS1N", p.take_sequence(), 0, 2, 0));
    let last = p.take_sequence();
    bytes.extend(record(b"SS1R", last, 1, 0, 2));
    p.push(bytes);
    drive(&mut c, &mut p, |_, p| {
        p.acks.last().is_some_and(|a| a.sequence == last)
    });
    assert_eq!(c.panel_sheet_freshness(), Some(2));
    assert_eq!(c.take_panel_sheet_redraw(), Some(2));
    assert_eq!(c.take_panel_sheet_redraw(), None);
    assert!(c.io_interest().unwrap().immediate);
    assert_eq!(c.take_panel_sheet_release().unwrap().freshness(), 0);
    assert!(c.offer_panel_sheet(2, 1).is_err());
    offer(&mut c, &mut p, 2, 2);
    let replay = record(b"SS1R", p.take_sequence(), 1, 0, 2);
    p.push(replay);
    terminal(&mut c, &mut p);
}

#[test]
fn unsolicited_duplicate_and_unknown_releases_never_settle() {
    for case in 0..3 {
        let (mut c, mut p) = open();
        if case != 0 {
            offer(&mut c, &mut p, 1, 0);
        }
        if case == 1 {
            event(&mut c, &mut p, b"SS1R", 1, 0, 1);
        }
        let b = record(
            b"SS1R",
            p.take_sequence(),
            1,
            0,
            if case == 2 { 0 } else { 1 },
        );
        p.push(b);
        terminal(&mut c, &mut p);
    }
}

#[test]
fn same_numbers_on_another_connection_do_not_match() {
    let (mut a, mut pa) = open();
    let (mut b, mut pb) = open();
    let offer_a = a.offer_panel_sheet(1, 0).unwrap();
    let offer_b = b.offer_panel_sheet(1, 0).unwrap();
    assert_eq!((offer_a.number(), offer_a.freshness()), (1, 0));
    for (c, p) in [(&mut a, &mut pa), (&mut b, &mut pb)] {
        drive(c, p, |_, p| !p.offers.is_empty());
        let write = p.offers.pop_front().unwrap();
        p.answer_write(write.tag, 96);
        event(c, p, b"SS1R", 1, 0, 1);
    }
    let ra = a.take_panel_sheet_release().unwrap();
    let rb = b.take_panel_sheet_release().unwrap();
    assert!(offer_a.matches(&ra) && offer_b.matches(&rb));
    assert!(!offer_a.matches(&rb) && !offer_b.matches(&ra));
    assert_eq!(
        (ra.number(), ra.freshness(), ra.status()),
        (1, 0, Status::Copied)
    );
    let later = a.offer_panel_sheet(2, 0).unwrap();
    assert!(!later.matches(&ra));
}

#[test]
fn redraw_before_offer_preserves_draw_freshness_and_requires_withdrawal() {
    for code in [1, 2, 3] {
        let (mut c, mut p) = open();
        let drawn = c.panel_sheet_freshness().unwrap();
        event(&mut c, &mut p, b"SS1N", 0, 1, 0);
        assert!(c.offer_panel_sheet(1, drawn).is_err());
        assert!(c.offer_superseded_panel_sheet(1, 1).is_err());
        assert!(c.offer_superseded_panel_sheet(2, drawn).is_err());
        assert!(matches!(
            c.offer_panel_sheet(1, 2),
            Err(sophia_shell_client::ShellClientError::Protocol(_))
        ));
        assert!(matches!(
            c.offer_superseded_panel_sheet(1, 2),
            Err(sophia_shell_client::ShellClientError::Protocol(_))
        ));
        let token = c.offer_superseded_panel_sheet(1, drawn).unwrap();
        drive(&mut c, &mut p, |_, p| !p.offers.is_empty());
        let write = p.offers.pop_front().unwrap();
        assert_eq!(write.data, record(b"SS1O", 0, 1, 0, 0));
        p.answer_write(write.tag, 96);
        if code != 2 {
            let r = record(b"SS1R", p.take_sequence(), 1, 0, code);
            p.push(r);
            terminal(&mut c, &mut p);
            continue;
        }
        event(&mut c, &mut p, b"SS1R", 1, 0, 2);
        let r = c.take_panel_sheet_release().unwrap();
        assert!(token.matches(&r));
        assert_eq!(
            (r.number(), r.freshness(), r.status()),
            (1, 0, Status::Withdrawn)
        );
        assert_eq!(c.take_panel_sheet_redraw(), Some(1));
        offer(&mut c, &mut p, 2, 1);
    }
}
