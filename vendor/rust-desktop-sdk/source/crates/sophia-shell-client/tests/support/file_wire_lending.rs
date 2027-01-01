//! Pictures lent from real sealed sources. The C SDK runs the same sequences.
use super::*;
use sophia_shell_client::{EndedLoan, ExclusivePanel, LoanEnd, OwnedRingSlotFill};
use sophia_shell_protocol::shell_r22::loans::Offer;
use std::{fs::File, os::unix::fs::FileExt};

const ESTALE: u32 = 116;
const EAGAIN: u32 = 11;
const PICTURE: usize = 320 * 24 * 4;
const TAKEN: ShellClientError = ShellClientError::QueueSaturated;

struct Desk {
    connection: ShellConnection,
    peer: Peer,
    files: Vec<File>,
}

/// An offer that Session has read, and how to answer its write.
struct Lent {
    offer: Offer,
    tag: u16,
}

fn target(sent: &Sent, allocation: (u64, u64), role: u64, source: u64) -> [u64; 8] {
    let (request, _, binding) = sent;
    let (output, size) = (request.output, [320, 24]);
    let [width, height] = size;
    let place = source | role << 32;
    let (id, generation) = allocation;
    [
        id,
        generation,
        output.id,
        output.generation,
        width,
        height,
        *binding,
        place,
    ]
}

fn no_change(result: &Result<OwnedRingSlotFill, ShellClientError>) -> bool {
    matches!(result, Err(ShellClientError::InvalidArgument(_)))
}

impl Desk {
    /// Limits has three sources. The bars 21 and 22 on the sources 1 and 2, and a popout 23 of the first.
    fn new(popout: bool) -> Self {
        Self::with(false, popout)
    }

    fn with(pointer: bool, popout: bool) -> Self {
        let (mut connection, mut peer) = if pointer {
            read_two_bindings(open_pointer())
        } else {
            two_bindings()
        };
        peer.hold_pixel_offers = true;
        let (sources, files) = (0..3).map(|_| ExclusivePanel::for_tests().unwrap()).unzip();
        connection.give_pixel_sources(sources).unwrap();
        let mut rows = Vec::new();
        for id in [1, 2] {
            let bar = asked(&mut connection, &mut peer, &want(69 + id, Want::Bar(id)));
            rows.push(target(&bar, (20 + id, 1), 1, id));
            peer.discovery = targets([EPOCH, 3, 3], &rows);
            result(&mut peer, &bar, 1, 0, (20 + id, 1));
            delivered(&mut connection, &mut peer);
        }
        let mut desk = Self {
            connection,
            peer,
            files,
        };
        if popout {
            let popout = desk.ask(72, Want::Popout(21));
            rows.insert(1, target(&popout, (23, 1), 2, 1));
            desk.peer.discovery = targets([EPOCH, 3, 3], &rows);
            desk.result(&popout, 1, 0, (23, 1));
        }
        desk
    }

    fn ask(&mut self, transaction: u64, what: Want) -> Sent {
        asked(
            &mut self.connection,
            &mut self.peer,
            &want(transaction, what),
        )
    }

    fn result(&mut self, sent: &Sent, status: u16, reason: u16, allocation: (u64, u64)) {
        result(&mut self.peer, sent, status, reason, allocation);
        delivered(&mut self.connection, &mut self.peer);
    }

    fn paint(
        &mut self,
        allocation: u64,
        colour: u8,
    ) -> Result<OwnedRingSlotFill, ShellClientError> {
        let mut fill = self.connection.paint_pixels(allocation)?;
        let pixels = fill.pixels_mut().unwrap();
        assert_eq!(pixels.len(), PICTURE);
        pixels.fill(colour);
        Ok(fill)
    }

    /// Paints and offers, up to the write that Session has read.
    fn offer(&mut self, allocation: u64, colour: u8) -> Lent {
        let mut fill = self.paint(allocation, colour).unwrap();
        let (number, resource) = self.connection.offer_pixels(&mut fill).unwrap();
        drive(&mut self.connection, &mut self.peer, |_, peer| {
            !peer.pixel_offers.is_empty()
        })
        .unwrap();
        let held = self.peer.pixel_offers.pop_front().unwrap();
        let offer = Offer::decode(&held.data).unwrap();
        assert_eq!((offer.number, offer.resource), (number, resource));
        assert_eq!(offer.allocation.id, allocation);
        Lent {
            offer,
            tag: held.tag,
        }
    }

    fn lend(&mut self, allocation: u64, colour: u8) -> Lent {
        let lent = self.offer(allocation, colour);
        self.peer.answer_write(lent.tag, 128);
        self.pass();
        lent
    }

    fn pass(&mut self) {
        a_few_passes(&mut self.connection, &mut self.peer);
    }

    fn pixel(&mut self, magic: &[u8; 4], offer: &Offer, tail: [u64; 4]) {
        let mut event = magic.to_vec();
        event.extend(96u32.to_le_bytes());
        let sequence = self.peer.take_sequence();
        let ids = [EPOCH, 3, 3, sequence, offer.number];
        let resource = [offer.resource.id, offer.resource.generation];
        for word in ids.into_iter().chain(resource).chain(tail) {
            event.extend(word.to_le_bytes());
        }
        self.peer.push(event);
    }

    fn request(&mut self, offer: &Offer) {
        let size = offer.width as u64 | (offer.height as u64) << 32;
        self.pixel(b"SP1Q", offer, [0, size, PICTURE as u64, 0]);
    }

    fn resource(&mut self, number: u64, record: ShellContentRecord) {
        let kind = match record {
            ShellContentRecord::ResourceStatus(_) => ShellFileKind::ResourceStatus,
            _ => ShellFileKind::ResourceReleased,
        };
        let header = ShellFileHeader {
            kind,
            connection_epoch: EPOCH,
            submission_id: 0,
            sequence: self.peer.take_sequence(),
        };
        let record = ShellFileTransactionRecord {
            transaction: tx(number),
            record,
        };
        self.peer.push(
            match kind {
                ShellFileKind::ResourceStatus => encode_shell_file_resource_status(header, &record),
                _ => encode_shell_file_resource_released(header, &record),
            }
            .unwrap(),
        );
    }

    fn status(&mut self, offer: &Offer, accepted: bool) {
        let cancelled = ContentReason::Cancelled as u16;
        self.resource(
            offer.number,
            ShellContentRecord::ResourceStatus(ContentResourceStatus {
                grant: GRANT,
                resource: offer.resource,
                status: if accepted { 2 } else { 4 },
                reason: if accepted { 0 } else { cancelled },
                next_ordinal: 0,
                admitted_bytes: if accepted { PICTURE as u64 } else { 0 },
            }),
        );
    }

    fn give_back(&mut self, offer: &Offer, accepted: bool) {
        let reason = if accepted {
            0
        } else {
            ContentReason::Cancelled as u64
        };
        self.pixel(b"SP1R", offer, [0, 0, 0, reason]);
    }

    /// Session copies the picture and keeps it.
    fn copy(&mut self, offer: &Offer) {
        self.request(offer);
        self.status(offer, true);
        self.give_back(offer, true);
        self.pass();
    }

    fn released(&mut self, offer: &Offer) {
        let released = ContentResourceReleased {
            grant: GRANT,
            resource: offer.resource,
            reason: 0,
        };
        self.resource(900, ShellContentRecord::ResourceReleased(released));
        self.pass();
    }

    fn ended(&mut self) -> Option<(u64, u32, LoanEnd)> {
        let ended = self.connection.take_ended_loan().unwrap();
        ended.map(
            |EndedLoan {
                 number,
                 source,
                 end,
                 ..
             }| (number, source, end),
        )
    }

    /// The first and last byte of the picture in a source, as Session reads it.
    fn colours(&self, source: usize) -> [u8; 2] {
        [0, PICTURE as u64 - 1].map(|at| {
            let mut byte = [0];
            self.files[source - 1].read_exact_at(&mut byte, at).unwrap();
            byte[0]
        })
    }
}

fn name(offer: &Offer) -> (u64, u64, u64) {
    (offer.number, offer.resource.id, offer.resource.generation)
}

#[test]
fn two_loans_are_open_and_settle_in_the_reverse_order() {
    let mut desk = Desk::new(false);
    let one = desk.lend(21, 1).offer;
    let two = desk.lend(22, 2).offer;
    assert_eq!((name(&one), name(&two)), ((1, 1, 1), (2, 2, 1)));
    assert_eq!((one.binding_generation, two.binding_generation), (1, 2));
    assert_eq!((desk.colours(1), desk.colours(2)), ([1; 2], [2; 2]));
    // Each source has its loan, so neither can be painted.
    for bar in [21, 22] {
        assert_eq!(desk.paint(bar, 9).err(), Some(TAKEN));
    }
    desk.request(&one);
    desk.copy(&two);
    assert_eq!(desk.ended(), Some((2, 2, LoanEnd::Accepted)));
    assert_eq!(desk.ended(), None);
    // The first is still open, and the second goes on.
    assert_eq!(desk.paint(21, 9).err(), Some(TAKEN));
    let next = desk.lend(22, 3).offer;
    assert_eq!(name(&next), (3, 3, 1));
    desk.status(&one, true);
    desk.give_back(&one, true);
    desk.pass();
    assert_eq!(desk.ended(), Some((1, 1, LoanEnd::Accepted)));
    let all = desk.peer.next_sequence() - 1;
    until_acked(&mut desk.connection, &mut desk.peer, all);
}

/// An offer that is refused here or there leaves the other source alone.
#[test]
fn a_stale_offer_stops_its_own_target_only() {
    let mut desk = Desk::new(true);
    let bar = desk.lend(22, 2).offer;
    let stale = desk.offer(23, 3);
    desk.peer.answer_error(stale.tag, ESTALE);
    desk.pass();
    assert_eq!(desk.ended(), Some((2, 1, LoanEnd::Stale)));
    assert!(no_change(&desk.paint(23, 3)));
    // Nothing was taken, so the name goes to the next target.
    let first = desk.lend(21, 1).offer;
    assert_eq!((stale.offer.resource.id, name(&first)), (2, (3, 2, 1)));
    desk.copy(&first);
    desk.copy(&bar);
    assert_eq!(desk.ended(), Some((3, 1, LoanEnd::Accepted)));
    assert_eq!(desk.ended(), Some((1, 2, LoanEnd::Accepted)));
    assert!(no_change(&desk.paint(23, 3)));

    for errno in [EINVAL, EAGAIN] {
        let refused = desk.offer(21, 4);
        desk.peer.answer_error(refused.tag, errno);
        desk.pass();
        let number = refused.offer.number;
        assert_eq!(desk.ended(), Some((number, 1, LoanEnd::Refused)));
        // A new number, and the same name again.
        assert_eq!(refused.offer.resource.id, 3);
    }
    desk.lend(21, 5);
}

#[test]
fn a_popout_shares_the_source_of_its_bar() {
    let mut desk = Desk::new(true);
    let popout = desk.lend(23, 3).offer;
    let bar = desk.lend(22, 2).offer;
    assert_eq!((popout.binding_generation, bar.binding_generation), (1, 2));
    assert_eq!(desk.paint(21, 1).err(), Some(TAKEN));
    desk.copy(&popout);
    desk.copy(&bar);
    assert_eq!(desk.ended(), Some((1, 1, LoanEnd::Accepted)));
    desk.ended();
    // Its picture keeps the one pair of destinations, after the popout as well.
    let end = desk.ask(73, Want::Release(23));
    desk.result(&end, 3, 0, (23, 1));
    for _ in 0..2 {
        let next = desk
            .connection
            .ask_for_allocation(&want(74, Want::Popout(22)));
        assert_eq!(next, Err(NOT_NOW));
        desk.pass();
    }
    desk.released(&popout);
    let next = desk.ask(74, Want::Popout(22));
    assert_eq!(next.0.parent.id, 22);
}

/// Session may settle a loan before the answer to the write is read.
#[test]
fn a_loan_is_open_until_its_write_is_answered() {
    let mut desk = Desk::new(false);
    let lent = desk.offer(21, 1);
    // One write at a time. The fill stays good.
    let mut other = desk.paint(22, 2).unwrap();
    assert_eq!(desk.connection.offer_pixels(&mut other), Err(TAKEN));
    desk.copy(&lent.offer);
    assert_eq!(desk.ended(), None);
    assert_eq!(desk.paint(21, 9).err(), Some(TAKEN));
    desk.peer.answer_write(lent.tag, 128);
    desk.pass();
    assert_eq!(desk.ended(), Some((1, 1, LoanEnd::Accepted)));
    let (number, _) = desk.connection.offer_pixels(&mut other).unwrap();
    assert_eq!((number, desk.colours(2)), (2, [2; 2]));
}

#[test]
fn a_target_has_two_pictures_and_uses_their_names_again() {
    let mut desk = Desk::new(false);
    let mut pictures = Vec::new();
    for colour in [1, 2] {
        let offer = desk.lend(21, colour).offer;
        desk.copy(&offer);
        // The end is to be seen before the source is used again.
        assert_eq!(desk.paint(21, 9).err(), Some(TAKEN));
        assert!(desk.ended().is_some());
        pictures.push(offer);
    }
    assert_eq!(
        pictures.iter().map(name).collect::<Vec<_>>(),
        [(1, 1, 1), (2, 2, 1)]
    );
    assert_eq!(desk.paint(21, 9).err(), Some(TAKEN));
    desk.released(&pictures[0]);
    let third = desk.lend(21, 3).offer;
    assert_eq!(name(&third), (3, 1, 2));
    desk.status(&third, false);
    desk.give_back(&third, false);
    desk.pass();
    assert_eq!(desk.ended(), Some((3, 1, LoanEnd::Cancelled)));
    // The generation is spent.
    assert_eq!(name(&desk.lend(21, 4).offer), (4, 1, 3));
}

#[test]
fn a_target_that_changes_while_it_is_painted_is_not_offered() {
    let mut desk = Desk::new(true);
    let mut old = desk.paint(23, 3).unwrap();
    // The bar waits for the source that its popout is painted in.
    assert_eq!(desk.paint(21, 1).err(), Some(TAKEN));
    let end = desk.ask(73, Want::Release(23));
    desk.result(&end, 3, 0, (23, 1));
    let refused = desk.connection.offer_pixels(&mut old);
    assert!(matches!(refused, Err(ShellClientError::InvalidArgument(_))));
    desk.connection.abort_pixels(&mut old).unwrap();
    assert!(desk.connection.abort_pixels(&mut old).is_err());
    assert!(no_change(&desk.paint(23, 3)));
    // Nothing was offered, so no number and no popout stand in the way.
    assert_eq!(name(&desk.lend(21, 1).offer), (1, 1, 1));
    assert!(desk.peer.pixel_offers.is_empty());
    desk.ask(74, Want::Popout(22));
}

#[test]
fn a_new_generation_is_painted_again() {
    let mut desk = Desk::new(false);
    let mut old = desk.paint(21, 1).unwrap();
    let change = desk.ask(73, Want::Change(21));
    let row = target(&change, (21, 2), 1, 1);
    desk.peer.discovery = targets([EPOCH, 3, 3], &[row]);
    desk.result(&change, 1, 0, (21, 2));
    let refused = desk.connection.offer_pixels(&mut old);
    assert!(matches!(refused, Err(ShellClientError::InvalidArgument(_))));
    desk.connection.abort_pixels(&mut old).unwrap();
    let offer = desk.lend(21, 2).offer;
    assert_eq!((offer.allocation.generation, name(&offer)), (2, (1, 1, 1)));
}

/// What the caller has not consumed comes first, as with every other event.
#[test]
fn a_loan_settles_in_its_place_in_the_journal() {
    let mut desk = Desk::new(false);
    let offer = desk.lend(21, 1).offer;
    desk.connection.set_automatic_event_delivery(false).unwrap();
    desk.copy(&offer);
    assert!(desk.connection.journal_event().is_some());
    assert_eq!(desk.ended(), None);
    assert_eq!(desk.connection.consume_journal_event(), Ok(true));
    desk.pass();
    assert_eq!(desk.ended(), Some((1, 1, LoanEnd::Accepted)));
}

#[test]
fn sources_have_to_fit_limits() {
    let (mut connection, _peer) = two_bindings();
    let source = |_| ExclusivePanel::for_tests().unwrap().0;
    let sources = |count| (0..count).map(source).collect();
    for count in [0, 2, 4] {
        assert!(connection.give_pixel_sources(sources(count)).is_err());
    }
    connection.give_pixel_sources(sources(3)).unwrap();
    let again = connection.give_pixel_sources(sources(3));
    assert!(again.is_err());
}

#[test]
fn a_loan_that_goes_wrong_ends_the_connection() {
    type Edit<'a> = (&'a str, &'a dyn Fn(&mut Desk, Lent));
    let edits: [Edit; 8] = [
        ("a short write", &|desk, lent| {
            desk.peer.answer_write(lent.tag, 127)
        }),
        ("another error", &|desk, lent| {
            desk.peer.answer_error(lent.tag, 5)
        }),
        ("a refusal after a request", &|desk, lent| {
            desk.request(&lent.offer);
            desk.pass();
            desk.peer.answer_error(lent.tag, ESTALE);
        }),
        ("another number", &|desk, mut lent| {
            lent.offer.number += 1;
            desk.request(&lent.offer);
        }),
        ("an end before a copy", &|desk, lent| {
            desk.give_back(&lent.offer, true)
        }),
        ("a picture that is not held", &|desk, lent| {
            let released = ContentResourceReleased {
                grant: GRANT,
                resource: lent.offer.resource,
                reason: 0,
            };
            desk.resource(900, ShellContentRecord::ResourceReleased(released));
        }),
        ("a gap", &|desk, lent| {
            desk.peer.take_sequence();
            desk.request(&lent.offer);
        }),
        // Nothing more has to come before this one is refused.
        ("another length", &|desk, _| {
            let mut event = b"SP1Q".to_vec();
            event.extend(97u32.to_le_bytes());
            desk.peer.take_sequence();
            desk.peer.push(event);
        }),
    ];
    for (name, edit) in edits {
        let mut desk = Desk::new(false);
        let lent = desk.offer(21, 1);
        edit(&mut desk, lent);
        println!("{name}");
        fail(&mut desk.connection, &mut desk.peer);
        assert!(desk.connection.paint_pixels(22).is_err(), "{name}");
    }
}

#[path = "file_wire_streams.rs"]
mod streams;
