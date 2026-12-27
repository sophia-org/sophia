//! One pixel ring after another: a larger one beside a ready one, and memory
//! that is given back, used again or discarded.
use super::*;
use sophia_protocol::pixel_ring::{RingClosedReason, RingGranted};

const LARGER: (u32, u32) = (1024, 600);
const SMALL: (u32, u32) = (401, 299);
const LARGER_BYTES: u64 = 1024 * 600 * 4;

impl App {
    fn ask(&self, request: u64, capacity: u64, returned: Option<RingRef>) -> Vec<u8> {
        bytes!(RingRequest {
            geometry: RingGeometry { slots: 2, capacity },
            returned,
            ..self.request_record(request)
        })
    }

    /// Asks for a ring and sees it through to its RingReady, which stays unread
    /// if `read` is false.
    fn follow(&mut self, request: u64, capacity: u64, read: bool) -> RingRef {
        self.control(self.ask(request, capacity, None)).unwrap();
        let work = self.create();
        assert!(self.export.ring_created(ID, &work, Ok(())));
        let old = std::mem::replace(&mut self.ring, work.ring);
        self.control(self.mapped()).unwrap();
        assert_eq!(self.export.pixel_work(ID), Some(PixelWork::Secure(work)));
        assert!(self.export.ring_secured(ID, &work, Ok(())));
        if read {
            assert!(matches!(self.ring_event(), Record::RingGranted(_)));
            assert!(matches!(self.ring_event(), Record::RingReady(_)));
        }
        old
    }

    fn give_back(&mut self, ring: RingRef) -> Result<(), u32> {
        let epochs = EPOCHS;
        self.control(bytes!(RingReturn { epochs, ring }))
    }

    fn discard(&mut self, ring: RingRef) -> Result<(), u32> {
        let epochs = EPOCHS;
        self.control(bytes!(RingDiscard { epochs, ring }))
    }

    fn closed(&mut self) -> (RingRef, RingClosedReason) {
        match self.ring_event() {
            Record::RingClosed(closed) => (closed.ring, closed.reason),
            other => panic!("{other:?}"),
        }
    }

    fn granted(&mut self) -> RingGranted {
        match self.ring_event() {
            Record::RingGranted(granted) => *granted,
            other => panic!("{other:?}"),
        }
    }

    /// The ring is given back, and Session told to keep its source.
    fn returned(&mut self, ring: RingRef) {
        self.give_back(ring).unwrap();
        assert_eq!(self.closed(), (ring, RingClosedReason::Returned));
        let work = self.export.pixel_work(ID);
        assert!(
            matches!(work, Some(PixelWork::Keep { work, returned }) if (work.ring, returned) == (ring, ring))
        );
    }

    /// Session has images for a ring in returned memory, or refuses.
    fn reuse(&mut self, old: RingRef) -> RingWork {
        match self.export.pixel_work(ID) {
            Some(PixelWork::Reuse { work, returned }) if returned == old => work,
            other => panic!("{other:?}"),
        }
    }

    /// Goes on with another window of the same connection, and gives the one
    /// before for `back`.
    fn another_window(&mut self, request: u64) -> (WindowName, RingRef, u64, u32) {
        let name = self.peer.window(&mut self.export, request);
        assert_eq!(self.export.pixel_work(ID), Some(PixelWork::Opened(name)));
        let shift = 40 * request as u32;
        self.peer
            .events(&mut self.export, shift + EVENTS_FID, name)
            .unwrap();
        for (fid, file) in [(RING_FID, RING), (FRAMES_FID, FRAMES)] {
            let path = [WINDOWS, name.as_bytes(), file];
            self.peer
                .open(&mut self.export, shift + fid, &path)
                .unwrap();
        }
        let before = (self.name, self.ring, self.configure, self.shift);
        (self.name, self.shift) = (name, shift);
        self.configure(SIZE);
        before
    }

    fn back(&mut self, window: (WindowName, RingRef, u64, u32)) {
        (self.name, self.ring, self.configure, self.shift) = window;
    }

    /// Reads every record of frames that is there.
    fn told_all(&mut self) {
        while !self.peer.waits(&mut self.export, self.shift + FRAMES_FID) {}
    }

    fn whole(&self, frame: u64, slot: u32, generation: u64, size: (u32, u32)) -> FrameOffer {
        FrameOffer {
            width: size.0,
            height: size.1,
            damage: part(0, 0, size.0, size.1),
            ..self.frame(frame, slot, generation)
        }
    }
}

const SHOWN: PresentedResult = PresentedResult::Shown {
    time_usec: 1,
    refresh_count: 1,
};
const ACCEPTED: OutcomeResult = OutcomeResult::Accepted;

/// Until the larger ring is ready the old one draws on, and a refusal changes
/// nothing. From then on it takes nothing more, but what it has is copied first,
/// and a release of its slot frees no slot of the new one.
#[test]
fn a_larger_ring_takes_over_when_it_is_ready_and_the_old_one_settles() {
    let mut app = App::ready();
    app.accept(1, 0, 2);
    app.control(app.ask(8, LARGER_BYTES, None)).unwrap();
    let refused = app.create();
    let limit = Err(RingRefusedReason::LimitReached);
    assert!(!app.export.ring_created(ID, &refused, limit));
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::End(refused)));
    assert_eq!(app.refused(), RingRefusedReason::LimitReached);
    app.accept(2, 0, 4);

    app.offer(app.frame(3, 0, 6)).unwrap();
    app.control(app.ask(9, LARGER_BYTES, None)).unwrap();
    let work = app.create();
    assert!(app.export.ring_created(ID, &work, Ok(())));
    let old = app.ring;
    assert_eq!(app.control(app.ask(10, 4096, None)), Err(EAGAIN));
    app.offer(app.frame(4, 1, 2)).unwrap();
    let waits = app.frame(4, 1, 2);

    app.ring = work.ring;
    app.control(app.mapped()).unwrap();
    assert!(app.export.ring_secured(ID, &work, Ok(())));
    while app.export.pixel_work(ID).is_some() {}
    app.offer(waits).unwrap();
    let late = FrameOffer { frame: 5, ..waits };
    let late = FrameOffer {
        source: SlotUse {
            generation: 4,
            ..late.source
        },
        ..late
    };
    assert_eq!(app.offer(late), Err(ESTALE), "a newer ring is ready");
    assert!(app.export.ring_draws(ID, app.name, old));

    // The size of the new ring, in the slots with the numbers of the old one.
    app.configure(LARGER);
    app.offer(app.whole(5, 0, 2, LARGER)).unwrap();
    app.offer(app.whole(6, 1, 2, LARGER)).unwrap();
    let only = |ring| move |asked: RingRef| asked == ring;
    let next = app.export.next_copy(ID, app.name, only(app.ring));
    assert_eq!(next, None, "in the order of the offers");
    let copy = app.export.next_copy(ID, app.name, only(old)).unwrap();
    assert_eq!((copy.frame, copy.ring), (4, old), "3 was replaced");
    app.give_back(old).unwrap();
    assert_eq!(app.give_back(old), Ok(()), "a repeat");
    assert_eq!(app.export.pixel_work(ID), None, "its copy runs");
    assert!(app.copied(4, Ok(())));
    assert!(!app.export.ring_draws(ID, app.name, old));
    assert!(matches!(
        app.export.pixel_work(ID),
        Some(PixelWork::Keep { returned, .. }) if returned == old
    ));
    assert_eq!(app.offer(waits), Err(ESTALE), "its ring has ended");

    let copy = app.copy().unwrap();
    assert_eq!((copy.frame, copy.ring), (5, app.ring));
    assert!(app.copied(5, Ok(())));
    assert!(matches!(app.ring_event(), Record::RingGranted(_)));
    assert!(matches!(app.ring_event(), Record::RingReady(_)));
    assert_eq!(app.closed(), (old, RingClosedReason::Returned));
    assert!(app.export.frame_presented(ID, app.name, 4, SHOWN));

    assert_eq!(app.outcome(), (3, OutcomeResult::Superseded));
    assert_eq!(app.released(), (0, 6));
    let again = app.whole(7, 0, 4, LARGER);
    assert_eq!(app.offer(again), Err(EAGAIN), "the slot of the new ring");
    assert_eq!(app.outcome(), (4, ACCEPTED));
    assert_eq!(app.released(), (1, 2));
    assert_eq!(app.outcome(), (5, ACCEPTED));
    assert_eq!(app.offer(again), Err(EAGAIN));
    assert_eq!(app.released(), (0, 2));
    app.offer(again).unwrap();
}

/// An offer never replaces one of another ring, though both answer one size.
#[test]
fn an_offer_replaces_none_of_the_ring_before() {
    let mut app = App::ready();
    app.accept(1, 0, 2);
    app.offer(app.frame(2, 1, 2)).unwrap();
    app.follow(8, LARGER_BYTES, true);
    app.offer(app.frame(3, 0, 2)).unwrap();
    for frame in [2, 3] {
        assert_eq!(app.copy().unwrap().frame, frame);
        assert!(app.copied(frame, Ok(())));
    }
}

/// The change of a frame that the old ring lost goes to the first of the new.
#[test]
fn a_size_that_was_overtaken_on_the_old_ring_makes_the_next_image_whole() {
    let mut app = App::ready();
    app.accept(1, 0, 2);
    let old_size = app.configure;
    app.offer(app.frame(2, 1, 2)).unwrap();
    let copying = app.copy().unwrap();
    assert_eq!(copying.frame, 2);
    app.configure(SMALL);
    app.follow(8, LARGER_BYTES, true);
    let small = app.whole(3, 0, 2, SMALL);
    app.offer(small).unwrap();
    let before = FrameOffer {
        configure: old_size,
        damage: part(1, 1, 1, 1),
        ..app.frame(4, 1, 2)
    };
    app.offer(before).unwrap();
    assert!(app.copied(2, Ok(())));
    assert_eq!(app.copy().unwrap().frame, 3);
    assert!(app.copied(3, Ok(())));
    assert_eq!(app.copy(), None, "a newer size was answered");
    let source = SlotUse {
        ring: app.ring.id as u32,
        slot: 0,
        generation: 4,
    };
    while !app.peer.waits(&mut app.export, FRAMES_FID) {}
    let small = FrameOffer {
        frame: 5,
        source,
        damage: part(1, 1, 1, 1),
        ..small
    };
    app.offer(small).unwrap();
    assert_eq!(app.copy().unwrap().damage, part(0, 0, SMALL.0, SMALL.1));
}

/// Rings whose records are unread count, also after they ended.
#[test]
fn a_third_ring_waits_for_the_records_of_the_first() {
    let mut app = App::ready();
    app.offer(app.frame(1, 0, 2)).unwrap();
    app.copy().unwrap();
    assert!(app.copied(1, Ok(())));
    let first = app.follow(8, LARGER_BYTES, true);
    app.returned(first);
    let second = app.ring;
    let third = app.ask(9, 4096, None);
    app.discard(second).unwrap();
    assert_eq!(app.discard(second), Err(ESTALE), "the name is used up");
    assert_eq!(app.export.pixel_work(ID).map(ended), Some(Some(second)));
    assert_eq!(app.closed(), (second, RingClosedReason::Discarded));
    let mut stale = app.frame(2, 1, 2);
    stale.source.ring = first.id as u32;
    assert_eq!(app.offer(stale), Err(ESTALE));

    // Only the first still owes: a Presented that has not come yet.
    app.control(third).unwrap();
    let work = app.create();
    assert!(
        !app.export
            .ring_created(ID, &work, Err(RingRefusedReason::Storage))
    );
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::End(work)));
    let fourth = app.ask(10, 4096, None);
    assert_eq!(app.control(fourth.clone()), Err(EAGAIN), "two owe records");
    assert_eq!(app.outcome(), (1, ACCEPTED));
    assert_eq!(app.released(), (0, 2));
    assert_eq!(
        app.control(fourth.clone()),
        Err(EAGAIN),
        "Presented is owed"
    );
    assert!(app.export.frame_presented(ID, app.name, 1, SHOWN));
    assert_eq!(app.control(fourth.clone()), Err(EAGAIN), "and unread");
    assert!(matches!(app.told(), Record::Presented(_)));
    app.control(fourth).unwrap();
}

fn ended(work: PixelWork) -> Option<RingRef> {
    match work {
        PixelWork::End(work) => Some(work.ring),
        _ => None,
    }
}

/// One mapping goes from window to window. It keeps its geometry and goes on
/// with the generations of each slot.
#[test]
fn returned_memory_is_used_again_by_one_window_at_a_time() {
    let mut app = App::ready();
    app.accept(1, 1, 8);
    let old = app.ring;
    let layout = RingGeometry {
        slots: 2,
        capacity: CAPACITY,
    };
    app.returned(old);
    assert_eq!(app.give_back(old), Ok(()), "a repeat");
    assert_eq!(
        app.control(bytes!(RingMapped {
            epochs: EPOCHS,
            ring: old
        })),
        Err(EALREADY)
    );

    let first = app.another_window(2);
    assert_eq!(app.give_back(old), Err(ESTALE), "of another window");
    let ask = |app: &App, slots, capacity, ring| {
        bytes!(RingRequest {
            geometry: RingGeometry { slots, capacity },
            returned: Some(ring),
            ..app.request_record(1)
        })
    };
    let unknown = RingRef {
        id: 99,
        generation: 99,
    };
    assert_eq!(app.control(ask(&app, 2, 4096, unknown)), Err(ESTALE));
    assert_eq!(app.control(ask(&app, 3, 4096, old)), Err(EINVAL));
    assert_eq!(app.control(ask(&app, 2, CAPACITY + 4, old)), Err(EINVAL));
    app.control(ask(&app, 2, 4096, old)).unwrap();
    let work = app.reuse(old);
    assert_eq!(work.geometry, layout, "that of the memory");
    assert!(app.export.ring_created(ID, &work, Ok(())));
    app.ring = work.ring;
    let granted = app.granted();
    assert!(granted.reused && granted.ring != old);
    assert_eq!(granted.geometry, layout);
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::Secure(work)));
    assert_eq!(app.control(app.mapped()), Err(EALREADY), "nothing to map");
    assert_eq!(app.offer(app.frame(1, 1, 10)), Err(EAGAIN));

    let second = app.another_window(3);
    assert_eq!(app.control(ask(&app, 2, 4096, old)), Err(EAGAIN), "claimed");
    assert_eq!(
        app.control(ask(&app, 2, 4096, work.ring)),
        Err(EAGAIN),
        "in use"
    );
    assert_eq!(app.discard(old), Err(EAGAIN));
    assert!(app.export.ring_secured(ID, &work, Ok(())));
    assert_eq!(app.discard(old), Err(ESTALE), "the name has ended");
    assert_eq!(app.control(ask(&app, 2, 4096, old)), Err(ESTALE));

    app.back(second);
    assert!(matches!(app.ring_event(), Record::RingReady(_)));
    app.control(ask(&app, 2, 4096, old)).unwrap();
    assert_eq!(app.offer(app.frame(1, 1, 8)), Err(EALREADY), "it goes on");
    app.accept(1, 1, 10);
    app.accept(2, 0, 2);
    app.back(first);
    assert_eq!(app.give_back(old), Err(ESTALE));
    assert_eq!(app.export.pixel_work(ID), None);
}

/// Only a fault of the memory, or the application itself, costs it. Everything
/// else that ends a request gives it back.
#[test]
fn a_refused_claim_returns_the_memory_unless_it_failed() {
    use RingRefusedReason::{Cancelled, Deadline, LimitReached, Storage};
    for reason in [LimitReached, Deadline, Storage, Cancelled] {
        let mut app = App::ready();
        let old = app.ring;
        app.returned(old);
        app.control(app.ask(8, CAPACITY, Some(old))).unwrap();
        let work = app.reuse(old);
        app.ring = work.ring;
        if reason == LimitReached {
            assert!(!app.export.ring_created(ID, &work, Err(reason)));
        } else {
            assert!(app.export.ring_created(ID, &work, Ok(())));
            app.granted();
            assert_eq!(app.export.pixel_work(ID), Some(PixelWork::Secure(work)));
        }
        match reason {
            Deadline => {
                app.export.set_time(200_000);
                assert!(!app.export.ring_secured(ID, &work, Ok(())));
            }
            Storage => {
                // Its own failure counts, however late it is.
                app.export.set_time(200_000);
                assert!(!app.export.ring_secured(ID, &work, Err(Storage)));
            }
            Cancelled => app.discard(work.ring).unwrap(),
            _ => {}
        }
        assert_eq!(app.refused(), reason);
        let good = matches!(reason, LimitReached | Deadline);
        let told = app.export.pixel_work(ID);
        let again = app.control(app.ask(9, CAPACITY, Some(old)));
        if good {
            assert_eq!(
                told,
                Some(PixelWork::Keep {
                    work,
                    returned: old
                })
            );
            assert_eq!(again, Ok(()));
        } else {
            assert_eq!(told, Some(PixelWork::End(work)));
            assert_eq!(again, Err(ESTALE));
        }
    }
}

/// Returned memory outlives its window, and a claim that a closing window had.
/// It ends with the grant.
#[test]
fn returned_memory_belongs_to_the_connection_until_the_grant_ends() {
    let mut app = App::ready();
    let old = app.ring;
    app.returned(old);
    let first = app.name;
    app.another_window(2);
    app.peer.retire(&mut app.export, first).unwrap();
    app.peer.reply(&mut app.export);
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::Closed(first)));

    app.control(app.ask(1, CAPACITY, Some(old))).unwrap();
    let work = app.reuse(old);
    let second = app.name;
    app.another_window(3);
    app.peer.retire(&mut app.export, second).unwrap();
    app.peer.reply(&mut app.export);
    assert_eq!(
        app.export.pixel_work(ID),
        Some(PixelWork::Keep {
            work,
            returned: old
        })
    );
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::Closed(second)));

    app.control(app.ask(1, CAPACITY, Some(old))).unwrap();
    let claimed = app.reuse(old);
    app.export.end_images(ID, ChannelClosedReason::GrantRevoked);
    assert_eq!(app.refused(), RingRefusedReason::Cancelled);
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::End(claimed)));
    assert_eq!(app.control(app.ask(2, CAPACITY, Some(old))), Err(ESTALE));
}

#[test]
fn the_end_of_the_grant_ends_returned_memory_and_every_ring() {
    let mut app = App::ready();
    app.accept(1, 0, 2);
    let old = app.follow(8, LARGER_BYTES, true);
    let mut waits = app.frame(2, 1, 2);
    waits.source.ring = app.ring.id as u32;
    app.offer(waits).unwrap();
    app.returned(old);
    app.discard(app.ring).unwrap();
    assert_eq!(app.export.pixel_work(ID), None, "an offer waits");
    app.export.end_images(ID, ChannelClosedReason::GrantRevoked);
    assert_eq!(app.export.pixel_work(ID).map(ended), Some(Some(app.ring)));
    assert_eq!(app.export.pixel_work(ID).map(ended), Some(Some(old)));
    assert_eq!(app.export.pixel_work(ID), None);
    let discarded = (app.ring, RingClosedReason::Discarded);
    assert_eq!(app.closed(), discarded, "it keeps its reason");
    assert_eq!(
        app.outcome(),
        (2, OutcomeResult::Refused(OutcomeCause::Cancelled))
    );
    assert!(app.peer.waits(&mut app.export, FRAMES_FID), "no release");
}

/// The 33rd is closed for another reason, and its source goes. A discard makes
/// room, from any window.
#[test]
fn thirty_two_returned_rings_are_kept() {
    let mut app = App::ready();
    let first = app.ring;
    app.returned(first);
    for request in 8..39 {
        app.follow(request, 4096, true);
        app.returned(app.ring);
    }
    app.follow(39, 4096, true);
    app.give_back(app.ring).unwrap();
    assert_eq!(app.closed(), (app.ring, RingClosedReason::Session));
    assert_eq!(app.export.pixel_work(ID).map(ended), Some(Some(app.ring)));

    app.another_window(2);
    app.discard(first).unwrap();
    assert_eq!(app.export.pixel_work(ID).map(ended), Some(Some(first)));
    assert_eq!(app.discard(first), Err(ESTALE));
    app.follow(1, 4096, true);
    app.returned(app.ring);
}

fn unwanted(app: &mut App, full: bool) -> Option<(u64, bool)> {
    let next = app.export.next_unwanted(ID, app.name, |_| !full);
    next.map(|unwanted| (unwanted.frame, unwanted.outdated))
}

fn accept(app: &mut App, offer: FrameOffer) {
    app.offer(offer).unwrap();
    assert_eq!(app.copy().unwrap().frame, offer.frame);
    assert!(app.copied(offer.frame, Ok(())));
    for _ in 0..2 {
        app.told();
    }
}

/// Engine is asked for the first answer to an old size once a newer one was
/// answered, and for any other frame only while an offer waits for its image.
#[test]
fn a_frame_is_unwanted_once_and_a_first_answer_only_when_it_is_outdated() {
    let mut app = App::ready();
    let first = app.frame(1, 0, 2);
    accept(&mut app, first);
    let offer = app.frame(2, 1, 2);
    app.offer(offer).unwrap();
    assert_eq!(unwanted(&mut app, true), None, "the first answer");
    app.copy().unwrap();
    assert!(app.copied(2, Ok(())));
    assert_eq!(unwanted(&mut app, true), None, "no offer waits");
    let offer = app.frame(3, 0, 4);
    app.offer(offer).unwrap();
    assert_eq!(unwanted(&mut app, false), None, "it has an image");
    assert_eq!(unwanted(&mut app, true), Some((2, false)));
    assert_eq!(unwanted(&mut app, true), None, "asked once");
    app.copy().unwrap();
    assert!(app.copied(3, Ok(())));

    // The same in a newer ring, for a newer size. Only the first is outdated.
    app.configure(SMALL);
    app.told_all();
    app.follow(8, LARGER_BYTES, true);
    let offer = app.whole(4, 0, 2, SMALL);
    app.offer(offer).unwrap();
    assert_eq!(unwanted(&mut app, true), None, "nothing of its own ring");
    assert_eq!(app.copy().unwrap().frame, 4);
    assert_eq!(unwanted(&mut app, true), None, "not accepted yet");
    assert!(app.copied(4, Ok(())));
    assert_eq!(unwanted(&mut app, false), Some((1, true)));
    assert_eq!(unwanted(&mut app, false), None);
}

/// A ring can hold a second frame of the old size and, after it, the first
/// answer to the new one. An offer that waits there gets the older one's image.
#[test]
fn a_first_answer_does_not_hide_an_older_frame_that_may_go() {
    let mut app = App::ready();
    let offer = app.frame(1, 0, 2);
    accept(&mut app, offer);
    app.follow(8, LARGER_BYTES, true);
    let offer = app.frame(2, 0, 2);
    accept(&mut app, offer);
    app.configure(SMALL);
    app.told_all();
    let offer = app.whole(3, 1, 2, SMALL);
    accept(&mut app, offer);
    assert_eq!(unwanted(&mut app, true), Some((1, true)));
    assert_eq!(unwanted(&mut app, true), None, "no offer waits");
    let offer = app.whole(4, 0, 4, SMALL);
    app.offer(offer).unwrap();
    assert_eq!(unwanted(&mut app, true), Some((2, false)));
    assert_eq!(unwanted(&mut app, true), None, "never the first answer");
}

/// A program that only grows discards the old ring once the new one is ready.
/// Its last frame may still wait for Engine then. The word of it comes once, by
/// frame number, and leaves the slot with the same number on the new ring busy.
#[test]
fn a_frame_is_presented_after_its_ring_was_discarded_for_a_ready_one() {
    let mut app = App::ready();
    app.accept(1, 0, 2);
    let old = app.follow(8, LARGER_BYTES, true);
    app.offer(app.frame(2, 0, 2)).unwrap();
    app.discard(old).unwrap();
    assert_eq!(app.closed(), (old, RingClosedReason::Discarded));
    assert_eq!(app.export.pixel_work(ID).map(ended), Some(Some(old)));
    assert_eq!(app.discard(old), Err(ESTALE));

    let nothing = |app: &mut App| app.peer.waits(&mut app.export, FRAMES_FID);
    assert!(nothing(&mut app), "not presented yet");
    assert!(app.export.frame_presented(ID, app.name, 1, SHOWN));
    assert!(!app.export.frame_presented(ID, app.name, 1, SHOWN), "once");
    let told = app.told();
    assert!(
        matches!(&told, Record::Presented(told) if (told.frame, told.result) == (1, SHOWN)),
        "{told:?}"
    );
    assert!(nothing(&mut app), "no release");
    let again = app.frame(3, 0, 4);
    assert_eq!(app.offer(again), Err(EAGAIN), "the new ring's slot");

    assert_eq!(app.copy().unwrap().frame, 2);
    assert!(app.copied(2, Ok(())));
    assert_eq!(app.outcome(), (2, ACCEPTED));
    assert_eq!(app.released(), (0, 2));
    app.offer(again).unwrap();
}
