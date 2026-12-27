//! One pixel ring after another, memory that is used again, and windows that
//! are hidden meanwhile. The same harness as for one frame.
use super::*;

/// A larger ring is made beside a ready one and takes over. The first one's
/// memory is given back and used again, without a new handle or a new charge.
/// Its images were all written before it was ready, as in `draw`.
#[test]
fn a_larger_ring_takes_over_and_the_first_memory_is_used_again() {
    let [first, second, _] = drawings();
    let whole = first.damage;
    let mut fourth = picture();
    fourth[..4].fill(33);
    let mut third = second.pixels.clone();
    third[4..8].fill(44);
    let drawn = [first.pixels, second.pixels, third, fourth];
    let images = drawn.clone();
    let directory = Directory::new("larger");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        let (pipe, root) = attached(peer);
        let mut app = Application::begin(pipe, root, &path);
        let accepted = |told: Record| {
            assert!(
                matches!(&told, Record::Outcome(o) if o.result == OutcomeResult::Accepted),
                "{told:?}"
            );
        };
        let old = app.request(7, CAPACITY, None);
        let memory = app.memory(&old);
        for (slot, pixels) in [(1, &images[0]), (2, &images[1]), (0, &images[3])] {
            old.fill(&memory, slot, pixels, 2);
        }
        let ring = old.record.ring;
        app.mapped(ring);
        accepted(app.offer(13, ring, 1, whole));

        let larger = app.request(8, 2 * CAPACITY, None);
        let memory = app.memory(&larger);
        larger.fill(&memory, 1, &images[2], 2);
        accepted(app.offer(14, ring, 2, whole));
        app.mapped(larger.record.ring);
        accepted(app.offer(15, larger.record.ring, 1, whole));

        let epochs = app.epochs;
        app.write(app.ring, &bytes!(RingReturn { epochs, ring }));
        app.closed(ring, RingClosedReason::Returned);
        let again = app.request(9, CAPACITY, Some(ring));
        assert!(again.record.reused && again.record.ring != ring);
        app.ready();
        let packet = receive_image_datagram(app.channel.as_fd()).unwrap();
        assert!(packet.is_none(), "no second handle");
        accepted(app.offer(16, again.record.ring, 0, whole));
        app.retire();
    });
    let served = serve(host, &directory.0, grant());
    client.join().unwrap();
    assert_eq!(served.shown.len(), 4);
    for ((frame, bytes), drawn) in served.shown.iter().zip(&drawn) {
        assert!(bytes == drawn, "frame {frame}");
    }
    // Two sources of 6 and 10 MiB. The images are all credited.
    assert_eq!(served.left, 16 * 1024 * 1024);
}

/// The grant has room for two sources and the images of one ring. Returned
/// memory that gets no images stays, and is used once there is room.
#[test]
fn memory_whose_reuse_got_no_images_is_used_later() {
    let mut channel = *grant().channel();
    channel.max_grant_bytes = 17 * 1024 * 1024;
    let grant = PixelGrant::new(channel).unwrap();
    let directory = Directory::new("refused");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        let (pipe, root) = attached(peer);
        let mut app = Application::begin(pipe, root, &path);
        let epochs = app.epochs;
        let first = app.request(7, CAPACITY, None);
        let memory = app.memory(&first);
        first.fill(&memory, 1, &picture(), 2);
        let ring = first.record.ring;
        app.mapped(ring);
        app.write(app.ring, &bytes!(RingReturn { epochs, ring }));
        app.closed(ring, RingClosedReason::Returned);

        let other = app.request(8, CAPACITY, None);
        app.memory(&other);
        app.mapped(other.record.ring);
        let refused = app.answer(9, CAPACITY, Some(ring));
        assert!(
            matches!(&refused, Record::RingRefused(refused)
                if refused.reason == RingRefusedReason::LimitReached),
            "{refused:?}"
        );

        let other = other.record.ring;
        app.write(
            app.ring,
            &bytes!(RingDiscard {
                epochs,
                ring: other
            }),
        );
        app.closed(other, RingClosedReason::Discarded);
        let again = app.request(10, CAPACITY, Some(ring));
        assert!(again.record.reused);
        app.ready();
        let whole = Drawing::whole(Vec::new(), SIZE).damage;
        let told = app.offer(13, again.record.ring, 1, whole);
        assert!(
            matches!(&told, Record::Outcome(o) if o.result == OutcomeResult::Accepted),
            "{told:?}"
        );
        app.retire();
    });
    let served = serve(host, &directory.0, grant);
    client.join().unwrap();
    assert_eq!(served.shown.len(), 1);
    assert!(served.shown[0].1 == picture(), "every pixel");
}

fn accepted(told: &Record) {
    assert!(
        matches!(told, Record::Outcome(o) if o.result == OutcomeResult::Accepted),
        "{told:?}"
    );
}

const HIDDEN_SIZES: [(u32, u32); 5] = [SIZE, (300, 200), (640, 480), SMALLER, (700, 500)];
const WITHDRAWN: PresentedResult = PresentedResult::NeverShown(NeverShownCause::Withdrawn);

fn hidden(until: u64, sizes: &[(u64, (u32, u32))]) -> Course<'_> {
    Course {
        until,
        sizes,
        ..VISIBLE
    }
}

fn plain(at: usize, size: (u32, u32)) -> Drawing {
    let pixels = [at as u8, 20, 30, 255].repeat((size.0 * size.1) as usize);
    Drawing::whole(pixels, size)
}

/// Each size has a ring of its own, and only its first answer. The one before
/// goes back when the next is accepted, so there is always room for a ring.
#[test]
fn a_hidden_window_goes_through_five_sizes_and_shows_the_last() {
    let directory = Directory::new("hidden");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        let (pipe, root) = attached(peer);
        let mut app = Application::begin(pipe, root, &path);
        let epochs = app.epochs;
        let mut before: Option<RingRef> = None;
        for (at, size) in HIDDEN_SIZES.into_iter().enumerate() {
            while app.configured.1 != size {
                app.configure();
            }
            let drawing = plain(at, size);
            let granted = app.request(7 + at as u64, drawing.pixels.len(), None);
            let memory = app.memory(&granted);
            granted.fill(&memory, 1, &drawing.pixels, 2);
            let ring = granted.record.ring;
            app.mapped(ring);
            let frame = 13 + at as u64;
            let told = app.settle(frame, ring, 1, drawing.damage);
            assert!(
                matches!(&told, Record::Outcome(o) if o.result == OutcomeResult::Accepted),
                "{told:?}"
            );
            if before.is_some() {
                assert_eq!(app.presented(), (frame - 1, WITHDRAWN));
            }
            app.write(app.ring, &bytes!(RingDiscard { epochs, ring }));
            app.closed(ring, RingClosedReason::Discarded);
            before = Some(ring);
        }
        let (frame, result) = app.presented();
        assert!(frame == 17 && matches!(result, PresentedResult::Shown { .. }));
        app.retire();
    });
    let sizes: Vec<_> = (13..).zip(HIDDEN_SIZES[1..].iter().copied()).collect();
    let served = serve_as(host, &directory.0, grant(), hidden(17, &sizes));
    client.join().unwrap();
    assert_eq!(served.withdrawn, [13, 14, 15, 16]);
    let [(17, bytes)] = &served.shown[..] else {
        panic!("only the last");
    };
    assert!(*bytes == plain(4, HIDDEN_SIZES[4]).pixels, "every pixel");
}

/// One ring has two private images. Both are taken by the first size. The offer
/// for the second size gets that of the second frame, after Engine's answer,
/// and only then is the first answer outdated.
#[test]
fn a_hidden_window_changes_its_size_inside_one_ring() {
    let drawings = [plain(1, SIZE), plain(2, SIZE), plain(3, SMALLER)];
    let last = drawings[2].pixels.clone();
    let directory = Directory::new("hidden-one");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        let (pipe, root) = attached(peer);
        let mut app = Application::begin(pipe, root, &path);
        let granted = app.request(7, CAPACITY, None);
        let memory = app.memory(&granted);
        for (slot, drawing) in (0..).zip(&drawings) {
            granted.fill(&memory, slot, &drawing.pixels, 2);
        }
        let ring = granted.record.ring;
        app.mapped(ring);
        for (slot, drawing) in (0..2).zip(&drawings) {
            app.settle(13 + u64::from(slot), ring, slot, drawing.damage);
        }
        app.configure();
        app.submit(15, ring, 2, drawings[2].damage);
        assert_eq!(app.presented(), (14, WITHDRAWN), "before the copy");
        accepted(&app.outcome());
        assert_eq!(app.presented(), (13, WITHDRAWN));
        assert_eq!(app.presented().0, 15);
        app.retire();
    });
    let served = serve_as(host, &directory.0, grant(), hidden(15, &[(14, SMALLER)]));
    client.join().unwrap();
    assert_eq!(served.withdrawn, [14, 13]);
    assert_eq!(served.shown, [(15, last)]);
}

/// The old ring is discarded once a larger one is ready, while its frame still
/// waits for Engine. That frame is shown late and told of once.
#[test]
fn a_frame_is_shown_after_its_ring_was_discarded_for_a_larger_one() {
    let directory = Directory::new("late");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        let (pipe, root) = attached(peer);
        let mut app = Application::begin(pipe, root, &path);
        let epochs = app.epochs;
        let whole = plain(0, SIZE).damage;
        let mut rings = Vec::new();
        for (request, capacity, at) in [(7, CAPACITY, 1), (8, 2 * CAPACITY, 2)] {
            let granted = app.request(request, capacity, None);
            let memory = app.memory(&granted);
            granted.fill(&memory, 0, &plain(at, SIZE).pixels, 2);
            let ring = granted.record.ring;
            app.mapped(ring);
            if let Some(&ring) = rings.first() {
                app.write(app.ring, &bytes!(RingDiscard { epochs, ring }));
                app.closed(ring, RingClosedReason::Discarded);
            }
            accepted(&app.settle(12 + at as u64, ring, 0, whole));
            rings.push(ring);
        }
        for frame in [13, 14] {
            let (told, result) = app.presented();
            assert!(told == frame && matches!(result, PresentedResult::Shown { .. }));
        }
        app.retire();
    });
    let served = serve_as(host, &directory.0, grant(), hidden(14, &[]));
    client.join().unwrap();
    let expected = [(13, plain(1, SIZE).pixels), (14, plain(2, SIZE).pixels)];
    assert!(served.shown == expected, "every pixel");
    assert_eq!((served.withdrawn.len(), served.kept), (0, 0));
    assert_eq!(served.left, 16 * 1024 * 1024, "both sources");
}

/// The first frame has a ring of its own. The second, of the same size, is in a
/// larger ring with the first answer to the new size, and the last offer waits
/// there. It gets the second one's image. The first one's is too small for it
/// and never goes to that ring.
#[test]
fn a_hidden_window_changes_its_ring_and_then_its_size() {
    const LARGER: (u32, u32) = (900, 600);
    let drawings = [plain(1, SIZE), plain(2, SIZE)]
        .into_iter()
        .chain([plain(3, LARGER), plain(4, LARGER)]);
    let drawings: Vec<_> = drawings.collect();
    let expected = [drawings[2].pixels.clone(), drawings[3].pixels.clone()];
    let directory = Directory::new("hidden-larger");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        let (pipe, root) = attached(peer);
        let mut app = Application::begin(pipe, root, &path);
        let first = app.request(7, CAPACITY, None);
        let memory = app.memory(&first);
        first.fill(&memory, 0, &drawings[0].pixels, 2);
        app.mapped(first.record.ring);
        accepted(&app.settle(13, first.record.ring, 0, drawings[0].damage));

        let larger = app.request(8, drawings[2].pixels.len(), None);
        let memory = app.memory(&larger);
        for (slot, drawing) in (0..).zip(&drawings[1..]) {
            larger.fill(&memory, slot, &drawing.pixels, 2);
        }
        let ring = larger.record.ring;
        app.mapped(ring);
        accepted(&app.settle(14, ring, 0, drawings[1].damage));
        app.configure();
        accepted(&app.settle(15, ring, 1, drawings[2].damage));
        assert_eq!(app.presented(), (13, WITHDRAWN));
        app.submit(16, ring, 2, drawings[3].damage);
        assert_eq!(app.presented(), (14, WITHDRAWN), "before the copy");
        accepted(&app.outcome());
        assert_eq!((app.presented().0, app.presented().0), (15, 16));
        app.retire();
    });
    let served = serve_as(host, &directory.0, grant(), hidden(16, &[(14, LARGER)]));
    client.join().unwrap();
    assert_eq!(served.withdrawn, [13, 14]);
    let [third, fourth] = expected;
    assert!(served.shown == [(15, third), (16, fourth)], "every pixel");
}

/// The client changes every pixel and states only one of them, so that a whole
/// copy can be told from a partial one. After the withdrawal of 14 every copy is
/// whole, until Engine says that it drew the whole window for a later frame.
#[test]
fn copies_are_whole_from_a_withdrawal_until_a_whole_frame_was_shown() {
    for whole in [true, false] {
        let mut channel = *grant().channel();
        channel.max_slots = 4;
        let grant = PixelGrant::new(channel).unwrap();
        let directory = Directory::new(&format!("duty-{whole}"));
        let (host, peer) = UnixStream::pair().unwrap();
        let path = directory.0.clone();
        let client = std::thread::spawn(move || {
            let (pipe, root) = attached(peer);
            let mut app = Application::begin(pipe, root, &path);
            app.slots = 4;
            let granted = app.request(7, CAPACITY, None);
            let memory = app.memory(&granted);
            for slot in 0..4 {
                granted.fill(&memory, slot, &plain(slot as usize, SIZE).pixels, 2);
            }
            let ring = granted.record.ring;
            app.mapped(ring);
            let all = plain(0, SIZE).damage;
            let little = Damage {
                width: 1,
                height: 1,
                ..all
            };
            accepted(&app.settle(13, ring, 0, all));
            accepted(&app.settle(14, ring, 1, little));
            app.submit(15, ring, 2, little);
            assert_eq!(app.presented(), (14, WITHDRAWN));
            accepted(&app.outcome());
            assert_eq!((app.presented().0, app.presented().0), (13, 15));
            accepted(&app.offer(16, ring, 3, little));
        });
        let course = Course {
            whole,
            ..hidden(15, &[])
        };
        let served = serve_as(host, &directory.0, grant, course);
        client.join().unwrap();
        let frames: Vec<_> = served.shown.iter().map(|(frame, _)| *frame).collect();
        assert_eq!(frames, [13, 15, 16]);
        assert!(served.shown[1].1 == plain(2, SIZE).pixels, "a whole copy");
        let last = served.shown[2].1 == plain(3, SIZE).pixels;
        assert_eq!(last, !whole, "the last copy is whole");
        assert_eq!(served.newest, [16], "for the next Engine");
    }
}

/// A client library's own program, built elsewhere. It keeps its mapping, so it
/// can write into memory that is used again. Three or four frames of 810 by 528
/// pixels in one size: from a ring, from it again while a larger one is made,
/// from the larger one, and from the first memory again.
#[test]
#[ignore = "set SOPHIA_FRAME_PEER to a program that takes --joined-rings-v2 DIR"]
fn a_separate_program_changes_its_ring_and_uses_memory_again() {
    let mut channel = *grant().channel();
    // The second case has room for the smaller of the two larger requests.
    for (option, bytes, frames, left) in [
        ("--joined-rings-v2", channel.max_grant_bytes, 4, 12),
        ("--joined-budget-v2", 18 * 1024 * 1024, 3, 10),
    ] {
        channel.max_grant_bytes = bytes;
        let grant = PixelGrant::v2(channel, 0).unwrap();
        let course = Course {
            first: ((540, 352), 180),
            ..VISIBLE
        };
        let (served, output) = run_peer(option, grant, course);
        assert!(output.status.success(), "{option}: {output:?}");
        assert_eq!(served.shown.len(), frames, "{option}");
        for ((frame, bytes), at) in served.shown.iter().zip(1..) {
            assert_eq!(*frame, at, "{option}");
            assert!(*bytes == pattern(at as u32), "{option}: frame {at}");
        }
        assert_eq!((served.closed, served.left), (1, left * 1024 * 1024));
    }
}

/// What that program draws.
fn pattern(frame: u32) -> Vec<u8> {
    let pixel = |x, y| [x + 17 * frame, y + 31 * frame, x + y + 47 * frame, 255].map(|v| v as u8);
    (0..SIZE.1)
        .flat_map(|y| (0..SIZE.0).flat_map(move |x| pixel(x, y)))
        .collect()
}

/// Returned memory outlives its window, and a discard ends Session's handle.
#[test]
fn returned_memory_is_used_by_a_later_window_and_ends_with_a_discard() {
    let directory = Directory::new("later");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        let (pipe, root) = attached(peer);
        let mut app = Application::begin(pipe, root, &path);
        let epochs = app.epochs;
        let first = app.request(7, CAPACITY, None);
        let memory = app.memory(&first);
        first.fill(&memory, 1, &picture(), 2);
        let ring = first.record.ring;
        app.mapped(ring);
        app.write(app.ring, &bytes!(RingReturn { epochs, ring }));
        app.closed(ring, RingClosedReason::Returned);
        app.retire();

        app.another(2);
        let again = app.request(1, CAPACITY, Some(ring)).record.ring;
        app.ready();
        let whole = Drawing::whole(Vec::new(), SIZE).damage;
        let told = app.offer(13, again, 1, whole);
        assert!(
            matches!(&told, Record::Outcome(o) if o.result == OutcomeResult::Accepted),
            "{told:?}"
        );
        app.write(
            app.ring,
            &bytes!(RingReturn {
                epochs,
                ring: again
            }),
        );
        app.closed(again, RingClosedReason::Returned);
        app.write(
            app.ring,
            &bytes!(RingDiscard {
                epochs,
                ring: again
            }),
        );
        app.retire();
    });
    let served = serve(host, &directory.0, grant());
    client.join().unwrap();
    assert!(served.shown[0].1 == picture(), "every pixel");
    assert_eq!((served.closed, served.kept), (2, 0));
    assert_eq!(served.left, 6 * 1024 * 1024, "one source");
}

/// The grant has room for three sources and the images of two rings. A ring
/// that a newer one replaced keeps no unused image, though it was not returned.
#[test]
fn unused_images_of_a_replaced_ring_make_room() {
    let mut channel = *grant().channel();
    channel.max_grant_bytes = 26 * 1024 * 1024;
    let grant = PixelGrant::new(channel).unwrap();
    let directory = Directory::new("replaced");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        let (pipe, root) = attached(peer);
        let mut app = Application::begin(pipe, root, &path);
        for request in [7, 8] {
            let ring = app.request(request, CAPACITY, None);
            app.memory(&ring);
            app.mapped(ring.record.ring);
        }
        app.another(2);
        app.request(1, CAPACITY, None);
    });
    serve(host, &directory.0, grant);
    client.join().unwrap();
}
