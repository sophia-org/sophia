//! The pixel channel, the pixel ring and `frames` behind the real 9P core.
//! Nothing here maps memory: the tests say what Session would have done.
use super::*;
use sophia_protocol::pixel_ring::{
    Channel, ChannelClosedReason, Checked, Damage, Epochs, Family, FrameOffer, OutcomeCause,
    OutcomeResult, PixelFormat, PresentedResult, Record, RingDiscard, RingGeometry, RingMapped,
    RingRef, RingRefusedReason, RingRequest, RingReturn, Role, SlotUse, v2, window_target,
};

#[path = "window_transfer.rs"]
mod transfer;

const CHANNEL: &[u8] = b"pixel-channel-v1";
const RING: &[u8] = b"pixel-ring-v1";
const EALREADY: u32 = 114;
const EVENTS_FID: u32 = 2;
const RING_FID: u32 = 3;
const FRAMES_FID: u32 = 4;
const CHANNEL_FID: u32 = 5;
const SIZE: (u32, u32) = (810, 528);
const CAPACITY: u64 = 810 * 528 * 4;
const ID: ConnectionId = ConnectionId(1);
const EPOCHS: Epochs = Epochs {
    connection_epoch: 101,
    content_grant_epoch: 102,
    channel_generation: 103,
};

pub(super) fn grant() -> PixelGrant {
    let mut endpoint = [0; 64];
    endpoint[..10].copy_from_slice(b"image.sock");
    PixelGrant::new(Channel {
        serial: 0,
        epochs: EPOCHS,
        max_slot_bytes: 33_177_600,
        max_grant_bytes: 268_435_456,
        max_width: 3840,
        max_height: 2160,
        max_slots: 2,
        hello_timeout_ms: 500,
        validation_timeout_ms: 200,
        endpoint_length: 10,
        endpoint,
    })
    .unwrap()
}

macro_rules! bytes {
    ($record:expr) => {
        Checked::new(Role::Application, $record).unwrap().encode()
    };
}

struct App {
    export: WindowExport,
    peer: Peer,
    name: WindowName,
    ring: RingRef,
    configure: u64,
    /// Added to the fids of its files, for a second window.
    shift: u32,
}

impl App {
    /// A window whose files are open, on an open channel, with one Configure
    /// read and acknowledged.
    fn new() -> Self {
        let mut export = WindowExport::new();
        let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant()));
        let name = peer.window(&mut export, 1);
        assert_eq!(export.pixel_work(ID), Some(PixelWork::Opened(name)));
        peer.events(&mut export, EVENTS_FID, name).unwrap();
        for (fid, file) in [(RING_FID, RING), (FRAMES_FID, FRAMES)] {
            peer.open(&mut export, fid, &[WINDOWS, name.as_bytes(), file])
                .unwrap();
        }
        assert!(export.channel_opened(ID));
        let mut app = Self {
            export,
            peer,
            name,
            ring: RingRef {
                id: 1,
                generation: 1,
            },
            configure: 0,
            shift: 0,
        };
        app.configure(SIZE);
        app
    }

    fn configure(&mut self, size: (u32, u32)) {
        assert!(self.export.configure(ID, self.name, size, 120));
        let event = self.peer.event(&mut self.export, self.shift + EVENTS_FID);
        self.configure = width(event).0;
        self.peer
            .ack(&mut self.export, self.shift + EVENTS_FID, self.configure)
            .unwrap();
    }

    fn ready() -> Self {
        let mut app = Self::new();
        app.control(app.request(7)).unwrap();
        let work = app.create();
        assert!(app.export.ring_created(ID, &work, Ok(())));
        app.control(app.mapped()).unwrap();
        assert_eq!(app.export.pixel_work(ID), Some(PixelWork::Secure(work)));
        assert!(app.export.ring_secured(ID, &work, Ok(())));
        assert!(matches!(app.ring_event(), Record::RingGranted(_)));
        assert!(matches!(app.ring_event(), Record::RingReady(_)));
        app
    }

    fn request(&self, request: u64) -> Vec<u8> {
        bytes!(self.request_record(request))
    }

    fn request_record(&self, request: u64) -> RingRequest {
        RingRequest {
            epochs: EPOCHS,
            request,
            target: window_target(self.name.as_bytes()).unwrap(),
            geometry: RingGeometry {
                slots: 3,
                capacity: CAPACITY,
            },
            format: PixelFormat::Bgra,
            returned: None,
        }
    }

    fn mapped(&self) -> Vec<u8> {
        bytes!(RingMapped {
            epochs: EPOCHS,
            ring: self.ring,
        })
    }

    fn create(&mut self) -> RingWork {
        match self.export.pixel_work(ID) {
            Some(PixelWork::Create(work)) => work,
            other => panic!("{other:?}"),
        }
    }

    fn control(&mut self, data: Vec<u8>) -> Result<(), u32> {
        self.peer
            .write(&mut self.export, self.shift + RING_FID, &data)
    }

    fn ring_event(&mut self) -> Record {
        let data = self
            .peer
            .read(&mut self.export, self.shift + RING_FID)
            .unwrap();
        Record::decode(Role::Application, Family::Event, &data).unwrap()
    }

    fn refused(&mut self) -> RingRefusedReason {
        match self.ring_event() {
            Record::RingRefused(refused) => refused.reason,
            other => panic!("{other:?}"),
        }
    }

    fn frame(&self, frame: u64, slot: u32, generation: u64) -> FrameOffer {
        FrameOffer {
            frame,
            configure: self.configure,
            width: SIZE.0,
            height: SIZE.1,
            damage: Damage {
                x: 0,
                y: 0,
                width: SIZE.0,
                height: SIZE.1,
            },
            source: SlotUse {
                ring: self.ring.id as u32,
                slot,
                generation,
            },
        }
    }

    fn offer(&mut self, offer: FrameOffer) -> Result<(), u32> {
        self.peer
            .write(&mut self.export, self.shift + FRAMES_FID, &bytes!(offer))
    }

    fn told(&mut self) -> Record {
        let data = self
            .peer
            .read(&mut self.export, self.shift + FRAMES_FID)
            .unwrap();
        Record::decode(Role::Application, Family::Frames, &data).unwrap()
    }

    fn outcome(&mut self) -> (u64, OutcomeResult) {
        match self.told() {
            Record::Outcome(outcome) => (outcome.frame, outcome.result),
            other => panic!("{other:?}"),
        }
    }

    fn released(&mut self) -> (u32, u64) {
        match self.told() {
            Record::Released(released) => (released.source.slot, released.source.generation),
            other => panic!("{other:?}"),
        }
    }

    fn copy(&mut self) -> Option<FrameCopy> {
        self.export.next_copy(ID, self.name, |_| true)
    }

    fn copied(&mut self, frame: u64, result: Result<(), OutcomeCause>) -> bool {
        self.export.frame_copied(ID, self.name, frame, result)
    }

    /// One whole frame, accepted, with its records read.
    fn accept(&mut self, frame: u64, slot: u32, generation: u64) {
        self.offer(self.frame(frame, slot, generation)).unwrap();
        assert_eq!(self.copy().unwrap().frame, frame);
        assert!(self.copied(frame, Ok(())));
        assert_eq!(self.outcome(), (frame, OutcomeResult::Accepted));
        assert_eq!(self.released(), (slot, generation));
    }
}

fn part(x: u32, y: u32, width: u32, height: u32) -> Damage {
    Damage {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn the_settings_file_tells_the_grant_and_then_the_state_of_the_channel_now() {
    let mut export = WindowExport::new();
    let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant()));
    peer.walk(&mut export, CHANNEL_FID, &[CHANNEL]).unwrap();
    assert_eq!(peer.lopen(&mut export, CHANNEL_FID, 2), Err(EACCES));
    peer.lopen(&mut export, CHANNEL_FID, 0).unwrap();
    peer.walk(&mut export, 9, &[CHANNEL]).unwrap();
    assert_eq!(peer.lopen(&mut export, 9, 0), Err(BUSY));

    let read = |peer: &mut Peer, export: &mut WindowExport| {
        let data = peer.read(export, CHANNEL_FID).unwrap();
        (!data.is_empty())
            .then(|| Record::decode(Role::Application, Family::Channel, &data).unwrap())
    };
    let Some(Record::Channel(channel)) = read(&mut peer, &mut export) else {
        panic!("Channel comes first");
    };
    assert_eq!((channel.serial, channel.epochs), (1, EPOCHS));
    assert_eq!(&channel.endpoint[..10], b"image.sock");
    assert!(peer.waits(&mut export, CHANNEL_FID), "no Hello yet");
    assert!(export.channel_opened(ID));
    assert!(!export.channel_opened(ID), "one Hello");
    let ready = read(&mut peer, &mut export);
    assert!(matches!(ready, Some(Record::ChannelReady(ready)) if ready.serial == 2));
    assert!(peer.waits(&mut export, CHANNEL_FID));

    export.end_images(ID, ChannelClosedReason::PeerDisconnect);
    export.end_images(ID, ChannelClosedReason::GrantRevoked);
    let closed = |record| match record {
        Some(Record::ChannelClosed(closed)) => closed.reason,
        other => panic!("{other:?}"),
    };
    let reason = closed(read(&mut peer, &mut export));
    assert_eq!(reason, ChannelClosedReason::PeerDisconnect);
    assert_eq!(read(&mut peer, &mut export), None, "the end of the file");
    peer.clunk(&mut export, CHANNEL_FID);
    peer.walk(&mut export, CHANNEL_FID, &[CHANNEL]).unwrap();
    peer.lopen(&mut export, CHANNEL_FID, 0).unwrap();
    assert!(matches!(
        read(&mut peer, &mut export),
        Some(Record::Channel(_))
    ));
    closed(read(&mut peer, &mut export));

    peer.create(&mut export, 1).unwrap();
    assert!(matches!(
        peer.reply(&mut export),
        AppReply::Refused {
            cause: CreateRefusal::NotPermitted,
            ..
        }
    ));
}

/// The bytes of the SDK's transcript, with the identity of this connection.
#[test]
fn the_first_frame_travels_as_in_the_transcript() {
    let mut app = App::new();
    app.control(app.request(7)).unwrap();
    app.control(app.request(7)).unwrap();
    let work = app.create();
    assert_eq!(app.export.pixel_work(ID), None, "a repeat does nothing");
    assert_eq!(work.window, app.name);
    assert_eq!((work.geometry.slots, work.geometry.capacity), (2, CAPACITY));
    assert_eq!(work.layout().source_bytes(), 3_432_448);
    let source = work.source(&grant());
    assert_eq!(source.len(), 72);
    assert!(matches!(
        Record::decode(Role::Application, Family::Source, &source),
        Ok(Record::RingSource(source)) if source.ring == work.ring
    ));
    assert_eq!(app.control(app.mapped()), Err(EAGAIN), "not sent yet");

    assert!(app.export.ring_created(ID, &work, Ok(())));
    let Record::RingGranted(granted) = app.ring_event() else {
        panic!("RingGranted comes first");
    };
    assert_eq!((granted.request, granted.sequence), (7, 1));
    assert_eq!((granted.ring, granted.geometry), (work.ring, work.geometry));
    assert_eq!(app.offer(app.frame(11, 1, 2)), Err(EAGAIN), "not ready");

    app.control(app.mapped()).unwrap();
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::Secure(work)));
    assert!(app.peer.waits(&mut app.export, RING_FID));
    assert!(app.export.ring_secured(ID, &work, Ok(())));
    assert!(matches!(app.ring_event(), Record::RingReady(ready) if ready.request == 7));

    // The refused Offer spent nothing.
    app.offer(app.frame(11, 1, 2)).unwrap();
    app.offer(app.frame(11, 1, 2)).unwrap();
    let copy = app.copy().unwrap();
    assert_eq!((copy.frame, copy.generation), (11, 2));
    assert_eq!(copy.slot, work.layout().slot_offset(1).unwrap());
    assert_eq!((copy.width, copy.height), SIZE);
    assert_eq!(app.copy(), None, "one copy at a time, and once");
    assert!(app.peer.waits(&mut app.export, FRAMES_FID));
    assert!(app.copied(11, Ok(())));
    assert!(!app.copied(11, Ok(())));
    assert_eq!(app.outcome(), (11, OutcomeResult::Accepted));
    assert_eq!(app.released(), (1, 2));

    let shown = PresentedResult::Shown {
        time_usec: 999,
        refresh_count: 77,
    };
    assert!(app.export.frame_presented(ID, app.name, 11, shown));
    assert!(!app.export.frame_presented(ID, app.name, 11, shown));
    assert!(matches!(
        app.told(),
        Record::Presented(told) if told.frame == 11 && told.serial == 3 && told.result == shown
    ));
    assert!(app.peer.waits(&mut app.export, FRAMES_FID));
}

#[test]
fn control_records_are_checked_in_the_contracts_order() {
    let mut app = App::new();
    let with = |change: fn(&mut RingRequest)| {
        let mut request = app.request_record(7);
        change(&mut request);
        bytes!(request)
    };
    let other_window = with(|request| request.target += 1);
    let other_epoch = with(|request| request.epochs.content_grant_epoch += 1);
    let returned = with(|request| {
        request.returned = Some(RingRef {
            id: 9,
            generation: 9,
        });
    });
    assert_eq!(app.control(vec![0; 96]), Err(EINVAL));
    assert_eq!(app.control(other_window), Err(EINVAL));
    assert_eq!(app.control(other_epoch), Err(ESTALE));
    assert_eq!(app.control(returned), Err(ESTALE));
    assert_eq!(app.control(app.mapped()), Err(ESTALE), "no ring yet");
    assert_eq!(app.export.pixel_work(ID), None);

    // None of them spent the number.
    app.control(app.request(7)).unwrap();
    assert_eq!(app.control(app.request(6)), Err(EALREADY));
    assert_eq!(app.control(app.request(8)), Err(EAGAIN), "one ring");
    let work = app.create();
    assert!(app.export.ring_created(ID, &work, Ok(())));
    app.control(app.mapped()).unwrap();
    app.control(app.mapped()).unwrap();
    // A file that was closed knows no repeat.
    app.peer.clunk(&mut app.export, RING_FID);
    let path = [WINDOWS, app.name.as_bytes(), RING].map(<[u8]>::to_vec);
    let path: Vec<&[u8]> = path.iter().map(Vec::as_slice).collect();
    app.peer.open(&mut app.export, RING_FID, &path).unwrap();
    assert_eq!(app.control(app.mapped()), Err(EALREADY));
    assert!(matches!(app.ring_event(), Record::RingGranted(_)));
}

#[test]
fn a_request_needs_an_open_channel_and_its_limits() {
    let mut export = WindowExport::new();
    let mut small = *grant().channel();
    small.max_slot_bytes = CAPACITY - 4;
    let grant = PixelGrant::new(small).unwrap();
    let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant));
    let name = peer.window(&mut export, 1);
    let path = [WINDOWS, name.as_bytes(), RING];
    peer.open(&mut export, RING_FID, &path).unwrap();
    let request = |capacity| {
        bytes!(RingRequest {
            epochs: EPOCHS,
            request: 1,
            target: window_target(name.as_bytes()).unwrap(),
            geometry: RingGeometry { slots: 2, capacity },
            format: PixelFormat::Bgrx,
            returned: None,
        })
    };
    let fits = request(4096);
    assert_eq!(peer.write(&mut export, RING_FID, &fits), Err(EAGAIN));
    assert!(export.channel_opened(ID));
    let above = request(CAPACITY);
    assert_eq!(peer.write(&mut export, RING_FID, &above), Err(EINVAL));
    peer.write(&mut export, RING_FID, &fits).unwrap();

    assert!(
        !export.configure(ID, name, SIZE, 120),
        "no ring could hold it"
    );
    assert!(!export.configure(ID, name, (3841, 1), 120));
    assert!(!export.configure(ID, name, (u32::MAX, u32::MAX), u32::MAX));
    assert!(export.configure(ID, name, (100, 100), 120));
}

#[test]
fn a_ring_that_does_not_become_ready_in_time_is_refused_and_its_source_dropped() {
    let mut app = App::new();
    app.control(app.request(1)).unwrap();
    let first = app.create();
    app.export.set_time(199_999);
    app.export.expire();
    assert_eq!(app.export.pixel_work(ID), None);
    app.export.set_time(200_000);
    app.export.expire();
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::End(first)));
    assert!(!app.export.ring_created(ID, &first, Ok(())), "too late");
    assert_eq!(app.refused(), RingRefusedReason::Deadline);

    // Late work counts as late also where nobody looked at the time between.
    app.control(app.request(2)).unwrap();
    let second = app.create();
    assert_ne!(second.ring, first.ring);
    app.ring = second.ring;
    assert!(app.export.ring_created(ID, &second, Ok(())));
    app.control(app.mapped()).unwrap();
    app.export.set_time(400_000);
    assert!(!app.export.ring_secured(ID, &second, Ok(())));
    assert!(matches!(app.ring_event(), Record::RingGranted(_)));
    assert_eq!(app.refused(), RingRefusedReason::Deadline);
}

#[test]
fn a_refusal_of_the_host_or_the_client_ends_the_request() {
    let mut app = App::new();
    app.control(app.request(1)).unwrap();
    let work = app.create();
    let limit = Err(RingRefusedReason::LimitReached);
    assert!(!app.export.ring_created(ID, &work, limit));
    assert_eq!(app.export.pixel_work(ID), Some(PixelWork::End(work)));
    assert_eq!(app.refused(), RingRefusedReason::LimitReached);

    app.control(app.request(2)).unwrap();
    let work = app.create();
    app.ring = work.ring;
    assert!(app.export.ring_created(ID, &work, Ok(())));
    let ring = app.ring;
    let returned = bytes!(RingReturn {
        epochs: EPOCHS,
        ring,
    });
    assert_eq!(app.control(returned), Err(EAGAIN));
    let discard = bytes!(RingDiscard {
        epochs: EPOCHS,
        ring,
    });
    app.control(discard.clone()).unwrap();
    assert_eq!(app.control(discard), Err(ESTALE), "the identity is used up");
    while app.export.pixel_work(ID).is_some() {}
    assert!(matches!(app.ring_event(), Record::RingGranted(_)));
    assert_eq!(app.refused(), RingRefusedReason::Cancelled);
}

#[test]
fn offers_are_checked_in_the_contracts_order_and_a_failed_one_spends_nothing() {
    let mut app = App::ready();
    let good = app.frame(1, 0, 2);
    let with = |change: fn(&mut FrameOffer)| {
        let mut offer = good;
        change(&mut offer);
        offer
    };
    for (offer, errno) in [
        (with(|offer| offer.source.ring = 9), ESTALE),
        (with(|offer| offer.source.slot = 2), EINVAL),
        (with(|offer| offer.configure = 99), EINVAL),
        (with(|offer| offer.width -= 1), EINVAL),
        (with(|offer| offer.damage.width -= 1), EINVAL),
        (with(|offer| offer.damage.x = 1), EINVAL),
        (with(|offer| offer.damage = part(0, 0, 0, 0)), EINVAL),
    ] {
        assert_eq!(app.offer(offer), Err(errno), "{offer:?}");
    }
    assert_eq!(app.copy(), None);
    app.offer(good).unwrap();
    assert_eq!(app.offer(app.frame(1, 1, 2)), Err(EALREADY), "frame");
    assert_eq!(app.offer(app.frame(2, 0, 2)), Err(EALREADY), "generation");
    assert_eq!(app.offer(app.frame(2, 0, 4)), Err(EAGAIN), "slot in use");
    app.offer(app.frame(2, 1, 2)).unwrap();
}

/// Reading Released frees the slot, and not that it was queued.
#[test]
fn a_slot_is_free_once_its_release_was_read() {
    let mut app = App::ready();
    app.offer(app.frame(1, 0, 2)).unwrap();
    assert!(app.copy().is_some());
    assert!(!app.copied(1, Err(OutcomeCause::PixelFormat)));
    assert_eq!(app.offer(app.frame(2, 0, 4)), Err(EAGAIN));
    let refused = OutcomeResult::Refused(OutcomeCause::PixelFormat);
    assert_eq!(app.outcome(), (1, refused));
    assert_eq!(app.offer(app.frame(2, 0, 4)), Err(EAGAIN));
    assert_eq!(app.released(), (0, 2));
    app.offer(app.frame(2, 0, 4)).unwrap();
    // A frame that was not accepted owes no Presented.
    let never = PresentedResult::Shown {
        time_usec: 1,
        refresh_count: 1,
    };
    assert!(!app.export.frame_presented(ID, app.name, 1, never));
}

#[test]
fn a_newer_frame_replaces_an_unread_one_but_never_the_first_answer() {
    let mut app = App::ready();
    app.offer(app.frame(1, 0, 2)).unwrap();
    app.offer(app.frame(2, 1, 2)).unwrap();
    assert!(app.peer.waits(&mut app.export, FRAMES_FID), "both stand");
    assert_eq!(app.copy().unwrap().frame, 1);
    assert!(app.copied(1, Ok(())));
    assert_eq!(app.outcome(), (1, OutcomeResult::Accepted));
    assert_eq!(app.released(), (0, 2));

    // Frame 2 is unread and no first answer any more.
    let mut third = app.frame(3, 0, 4);
    third.damage = part(10, 20, 5, 5);
    app.offer(third).unwrap();
    assert_eq!(app.outcome(), (2, OutcomeResult::Superseded));
    assert_eq!(app.released(), (1, 2));
    let mut fourth = app.frame(4, 1, 4);
    fourth.damage = part(0, 0, 0, 0);
    let whole = app.frame(0, 0, 0).damage;
    app.offer(fourth).unwrap();
    let copy = app.copy().unwrap();
    assert_eq!((copy.frame, copy.damage), (4, whole), "what 2 had changed");
    assert_eq!(app.outcome(), (3, OutcomeResult::Superseded));
}

#[test]
fn damage_of_replaced_frames_is_joined() {
    let mut app = App::ready();
    app.accept(1, 0, 2);
    let mut second = app.frame(2, 0, 4);
    second.damage = part(10, 20, 5, 5);
    app.offer(second).unwrap();
    let mut third = app.frame(3, 1, 2);
    third.damage = part(12, 10, 30, 2);
    app.offer(third).unwrap();
    let copy = app.copy().unwrap();
    assert_eq!((copy.damage, copy.skipped), (part(10, 10, 32, 15), true));
}

#[test]
fn an_offer_answers_a_live_size_and_an_older_one_loses_to_a_newer() {
    let mut app = App::ready();
    app.accept(1, 0, 2);
    let first = app.configure;
    app.configure((400, 300));
    let second = app.configure;
    app.configure((401, 300));
    let third = app.configure;
    app.configure((402, 300));
    let sized = |app: &App, frame, slot, generation, configure, width, height| FrameOffer {
        configure,
        width,
        height,
        damage: part(0, 0, width, height),
        ..app.frame(frame, slot, generation)
    };
    let retired = sized(&app, 2, 0, 4, third, 401, 300);
    assert_eq!(app.offer(retired), Err(ESTALE));
    let small = FrameOffer {
        configure: second,
        ..app.frame(2, 0, 4)
    };
    assert_eq!(app.offer(small), Err(EINVAL), "the size of another one");
    let newer = sized(&app, 2, 0, 4, second, 400, 300);
    app.offer(newer).unwrap();
    let older = FrameOffer {
        configure: first,
        ..app.frame(3, 1, 2)
    };
    app.offer(older).unwrap();
    assert_eq!(app.copy().unwrap().frame, 2);
    assert!(app.copied(2, Ok(())));
    assert_eq!(app.copy(), None, "a newer size was answered before it");
    assert_eq!(app.outcome(), (2, OutcomeResult::Accepted));
    assert_eq!(app.released(), (0, 4));
    let cancelled = OutcomeResult::Refused(OutcomeCause::Cancelled);
    assert_eq!(app.outcome(), (3, cancelled));
    assert_eq!(app.released(), (1, 2));
    // What frame 3 had changed is not known in this size.
    let mut next = sized(&app, 4, 0, 6, second, 400, 300);
    next.damage = part(0, 0, 0, 0);
    app.offer(next).unwrap();
    assert_eq!(app.copy().unwrap().damage, part(0, 0, 400, 300));
}

#[test]
fn the_end_of_the_grant_refuses_what_waits_and_closes_the_ring_without_releases() {
    let mut app = App::ready();
    app.accept(1, 0, 2);
    app.offer(app.frame(2, 0, 4)).unwrap();
    assert!(app.copy().is_some());
    app.offer(app.frame(3, 1, 2)).unwrap();
    app.export.end_images(ID, ChannelClosedReason::GrantRevoked);
    assert!(matches!(
        app.export.pixel_work(ID),
        Some(PixelWork::End(work)) if work.ring == app.ring
    ));
    assert!(!app.copied(2, Ok(())), "a late copy is not accepted");
    let cancelled = OutcomeResult::Refused(OutcomeCause::Cancelled);
    assert_eq!(app.outcome(), (2, cancelled));
    assert_eq!(app.outcome(), (3, cancelled));
    assert!(matches!(app.ring_event(), Record::RingClosed(_)));
    assert_eq!(app.offer(app.frame(4, 0, 6)), Err(ESTALE));
    assert_eq!(app.control(app.request(8)), Err(ESTALE));
    // The accepted frame is still reported.
    let shown = PresentedResult::Shown {
        time_usec: 1,
        refresh_count: 1,
    };
    assert!(app.export.frame_presented(ID, app.name, 1, shown));
    assert!(matches!(app.told(), Record::Presented(told) if told.frame == 1));
}

#[test]
fn a_closed_window_takes_its_ring_along() {
    let mut app = App::ready();
    app.offer(app.frame(1, 0, 2)).unwrap();
    app.peer.retire(&mut app.export, app.name).unwrap();
    let closed = PixelWork::Closed(app.name);
    assert_eq!(app.export.pixel_work(ID), Some(closed));
    assert_eq!(app.copy(), None);
    assert_eq!(app.peer.read(&mut app.export, FRAMES_FID), Err(ESTALE));
    assert_eq!(app.control(app.request(8)), Err(ESTALE));
    assert!(matches!(
        app.peer.reply(&mut app.export),
        AppReply::Retired { .. }
    ));
    let next = app.peer.window(&mut app.export, 2);
    // Login numbers end in 7.
    for file in [EVENTS, LABEL, RING, FRAMES] {
        let path = [WINDOWS, next.as_bytes(), file];
        let reply = app.peer.walk(&mut app.export, 20, &path).unwrap();
        let qid = &reply[2 + 2 * 13 + 5..][..8];
        assert_ne!(qid[0] & 7, 7);
        app.peer.clunk(&mut app.export, 20);
    }
    assert_ne!(next, app.name);
}

const CHANNEL_2: &[u8] = b"pixel-channel-v2";
const RING_2: &[u8] = b"pixel-ring-v2";

fn grant_v2(guarantees: u64) -> PixelGrant {
    PixelGrant::v2(*grant().channel(), guarantees).unwrap()
}

/// A connection sees the files of its own version, and no trace of the other.
#[test]
fn each_version_has_its_own_files() {
    for (grant, own, other) in [
        (grant(), [CHANNEL, RING], [CHANNEL_2, RING_2]),
        (grant_v2(0), [CHANNEL_2, RING_2], [CHANNEL, RING]),
    ] {
        let mut export = WindowExport::new();
        let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant));
        assert!(export.channel_opened(ID));
        let name = peer.window(&mut export, 1);
        peer.walk(&mut export, 20, &[own[0]]).unwrap();
        peer.walk(&mut export, 21, &[WINDOWS, name.as_bytes(), own[1]])
            .unwrap();
        assert_eq!(peer.walk(&mut export, 22, &[other[0]]), Err(ENOENT));
        let ring = [WINDOWS, name.as_bytes(), other[1]];
        assert_eq!(peer.walk(&mut export, 22, &ring), Err(ENOENT));
    }
}

/// Before the Hello a Create of version 2 is refused, and reserves nothing.
#[test]
fn version_two_creates_a_window_only_after_the_hello() {
    let mut export = WindowExport::new();
    let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant_v2(0)));
    // More often than there are places.
    for request in 1..=MAX_WINDOWS as u64 + 1 {
        peer.create(&mut export, request).unwrap();
        assert!(matches!(
            peer.reply(&mut export),
            AppReply::Refused {
                cause: CreateRefusal::NotPermitted,
                ..
            }
        ));
        assert_eq!(export.pixel_work(ID), None);
    }
    assert!(export.channel_opened(ID));
    let name = peer.window(&mut export, MAX_WINDOWS as u64 + 2);
    assert_eq!(export.pixel_work(ID), Some(PixelWork::Opened(name)));
}

#[test]
fn version_two_tells_exactly_what_the_host_has_proved() {
    for guarantees in [0, 7, 31] {
        let grant = grant_v2(guarantees);
        let mut export = WindowExport::new();
        let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant));
        assert!(export.channel_opened(ID));
        let name = peer.window(&mut export, 1);
        assert_eq!(export.pixel_work(ID), Some(PixelWork::Opened(name)));
        peer.open(&mut export, RING_FID, &[WINDOWS, name.as_bytes(), RING_2])
            .unwrap();
        let request = RingRequest {
            epochs: EPOCHS,
            request: 7,
            target: window_target(name.as_bytes()).unwrap(),
            geometry: RingGeometry {
                slots: 2,
                capacity: CAPACITY,
            },
            format: PixelFormat::Bgra,
            returned: None,
        };
        // The same request in version 1 is refused and spends nothing.
        let old = bytes!(request);
        assert_eq!(peer.write(&mut export, RING_FID, &old), Err(EINVAL));
        let new = v2::Checked::new(Role::Application, request).unwrap();
        peer.write(&mut export, RING_FID, &new.encode()).unwrap();
        let Some(PixelWork::Create(work)) = export.pixel_work(ID) else {
            panic!("the request asks for a ring");
        };
        let source = work.source(&grant);
        assert!(v2::Record::decode(Role::Application, Family::Source, &source).is_ok());
        assert!(export.ring_created(ID, &work, Ok(())));
        let data = peer.read(&mut export, RING_FID).unwrap();
        match v2::Record::decode(Role::Application, Family::Event, &data) {
            Ok(v2::Record::RingGranted(granted)) => assert_eq!(granted.guarantees, guarantees),
            other => panic!("{other:?}"),
        }
        let mapped = RingMapped {
            epochs: EPOCHS,
            ring: work.ring,
        };
        let mapped = v2::Checked::new(Role::Application, mapped).unwrap();
        peer.write(&mut export, RING_FID, &mapped.encode()).unwrap();
        assert_eq!(export.pixel_work(ID), Some(PixelWork::Secure(work)));
        assert!(export.ring_secured(ID, &work, Ok(())));
        let data = peer.read(&mut export, RING_FID).unwrap();
        assert!(matches!(
            v2::Record::decode(Role::Application, Family::Event, &data),
            Ok(v2::Record::RingReady(ready)) if ready.ring == work.ring
        ));
    }
}

#[path = "window_rings.rs"]
mod rings;

#[test]
fn only_a_live_window_without_a_queued_size_can_refuse_its_initial_grant() {
    let mut export = WindowExport::new();
    let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant()));
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, EVENTS_FID, name).unwrap();
    let large = (3841, 1);
    for (size, scale) in [((0, 1), 120), ((1, 0), 120), (large, 0)] {
        assert_eq!(
            export.try_configure(ID, name, size, scale),
            Err(ConfigureRefusal::Invalid)
        );
    }
    assert_eq!(
        export.try_configure(ConnectionId(2), name, large, 120),
        Err(ConfigureRefusal::NoWindow)
    );
    assert_eq!(
        export.try_configure(ID, name, large, 120),
        Err(ConfigureRefusal::InitialBudget)
    );
    assert!(export.configure(ID, name, SIZE, 120));
    // The first Configure has no serial until read, but the window has a size.
    assert_eq!(
        export.try_configure(ID, name, large, 120),
        Err(ConfigureRefusal::ResizeBudget)
    );
    assert_eq!(width(peer.event(&mut export, EVENTS_FID)), (1, SIZE.0));
    assert!(export.end_window(ID, name, WindowEnd::Requested));
    assert_eq!(
        export.try_configure(ID, name, large, 120),
        Err(ConfigureRefusal::NoWindow)
    );
}

#[test]
fn an_initial_budget_end_reaches_open_events_and_retires_once() {
    let mut export = WindowExport::new();
    let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant()));
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, EVENTS_FID, name).unwrap();
    assert_eq!(
        export.try_configure(ID, name, (3841, 1), 120),
        Err(ConfigureRefusal::InitialBudget)
    );
    export.set_time(1234);
    assert!(export.end_window(ID, name, WindowEnd::Budget));
    assert!(!export.end_window(ID, name, WindowEnd::Budget));
    assert!(matches!(
        peer.event(&mut export, EVENTS_FID),
        WindowEvent::End {
            serial: 1,
            time: 1234,
            cause: WindowEnd::Budget
        }
    ));
    assert_eq!(peer.read(&mut export, EVENTS_FID), Ok(Vec::new()));
    assert!(matches!(
        peer.reply(&mut export),
        AppReply::Retired { window, cause: WindowEnd::Budget, .. } if window == name
    ));
}

#[test]
fn a_ring_window_can_grow_beyond_its_first_configure() {
    let mut app = App::ready();
    app.configure((SIZE.0 + 1, SIZE.1));
    assert_eq!(app.configure, 2);
}
