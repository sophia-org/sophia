//! One frame of an application, from its Create to Presented: the real 9P core
//! on a real stream, the real image socket and the real memory. The login is
//! supplied here, nothing is shown, and no guarantee of the host is proved.
#![cfg(test)]
use super::super::image_budget::LAUNCH_ACCOUNT_BYTES;
use super::*;
use sophia_9p::{Connection, Limits};
use sophia_9p_authority::windows::ImagePath;
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;
use sophia_engine::WindowImageQueue;
use sophia_protocol::application_files::{
    AppReply, AppRequest, WindowAck, WindowEvent, WindowInput,
};
use sophia_protocol::pixel_ring::{
    Channel, Checked, Damage, Epochs, Family, FrameOffer, OutcomeResult, PixelFormat,
    PresentedResult, Record, RingClosedReason, RingDiscard, RingGeometry, RingGranted, RingLayout,
    RingMapped, RingRequest, RingReturn, Role, SlotUse, window_target,
};
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    NamespaceCapabilities, NamespaceContext, NamespaceId, NamespaceProfile,
};
use sophia_runtime::image_channel::application_hello;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

const ID: ConnectionId = ConnectionId(1);
const LIMIT: Duration = Duration::from_secs(10);
pub(in crate::namespace_launch) const SIZE: (u32, u32) = (810, 528);
pub(in crate::namespace_launch) const SMALLER: (u32, u32) = (401, 299);
const CAPACITY: usize = 810 * 528 * 4;
const EPOCHS: Epochs = Epochs {
    connection_epoch: 201,
    content_grant_epoch: 202,
    channel_generation: 203,
};

macro_rules! bytes {
    ($record:expr) => {
        Checked::new(Role::Application, $record).unwrap().encode()
    };
}

struct Directory(PathBuf);
impl Directory {
    fn new(name: &str) -> Self {
        let name = format!("sophia-images-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(in crate::namespace_launch) fn grant() -> PixelGrant {
    let mut endpoint = [0; 64];
    endpoint[..10].copy_from_slice(b"image.sock");
    PixelGrant::new(Channel {
        serial: 0,
        epochs: EPOCHS,
        max_slot_bytes: 33_177_600,
        max_grant_bytes: 268_435_456,
        max_width: 3840,
        max_height: 2160,
        max_slots: 3,
        hello_timeout_ms: 5000,
        validation_timeout_ms: 5000,
        endpoint_length: 10,
        endpoint,
    })
    .unwrap()
}

fn admission() -> ClientAdmissionContext {
    let namespace = NamespaceContext::new(
        NamespaceId::from_raw(3),
        NamespaceProfile::Confined,
        NamespaceCapabilities::NONE,
    );
    ClientAdmissionContext::new(
        ClientAdmissionId::from_raw(1),
        namespace.unwrap(),
        ClientAuthProvenance::new(ClientAuthenticationMethod::PeerCredentials, 1).unwrap(),
    )
    .unwrap()
}

/// What Engine would have shown, in order, and what the account still pays.
struct Served {
    shown: Vec<(u64, Vec<u8>)>,
    closed: usize,
    left: u64,
    wakes: usize,
}

/// Serves one application until it hangs up. Every accepted frame counts as
/// shown at once.
fn serve(mut stream: UnixStream, directory: &Path, grant: PixelGrant) -> Served {
    let end = Instant::now() + LIMIT;
    let endpoint = socket();
    let address = rustix::net::SocketAddrUnix::new(directory.join("image.sock")).unwrap();
    rustix::net::bind(&endpoint, &address).unwrap();
    rustix::net::listen(&endpoint, 1).unwrap();

    let mut files = WindowExport::new();
    files
        .admit(ID, admission(), ImagePath::Granted(grant))
        .unwrap();
    let mut wire = Connection::new(ID, None, Limits::default());
    let account = ImageBudget::new(LAUNCH_ACCOUNT_BYTES);
    let engine = EngineInstance::next().unwrap();
    let mut queue = WindowImageQueue::new(engine);
    let mut next = 0;
    let surface = Box::new(move || {
        next += 1;
        SurfaceId::new(next, 1)
    });
    let wakes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = wakes.clone();
    let released = Arc::new(move || {
        counted.fetch_add(1, Ordering::Relaxed);
    });
    let mut images = ApplicationImages::new(grant, &account, engine, surface, released);
    let (mut shown, mut surfaces, mut closed) = (Vec::new(), BTreeMap::new(), 0);
    stream
        .set_read_timeout(Some(Duration::from_millis(2)))
        .unwrap();
    let mut input = [0; 8192];
    loop {
        assert!(Instant::now() < end, "the application did not end");
        files.set_time(monotonic_usec());
        files.expire();
        match stream.read(&mut input) {
            Ok(0) => break,
            Ok(length) => {
                assert_eq!(wire.receive(&mut files, &input[..length]).unwrap(), length);
            }
            Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock),
        }
        let flags = rustix::net::SocketFlags::CLOEXEC | rustix::net::SocketFlags::NONBLOCK;
        if images.channel.is_none()
            && let Ok(channel) = rustix::net::accept_with(&endpoint, flags)
        {
            let hello = loop {
                assert!(Instant::now() < end, "no Hello");
                if let Some(packet) = receive_image_datagram(channel.as_fd()).unwrap() {
                    break packet;
                }
            };
            assert_eq!(hello.bytes(), application_hello(grant.version(), &EPOCHS));
            assert_eq!(hello.descriptor_count(), 0);
            images.opened(&mut files, ID, channel);
        }
        for event in images.turn(&mut files, ID) {
            match event {
                ImageEvent::Opened(name, surface) => {
                    queue.open(surface);
                    surfaces.insert(name, surface);
                    assert!(files.configure(ID, name, SIZE, 120));
                }
                ImageEvent::Accepted(name, image) => {
                    let frame = image.layout().frame;
                    queue.accept(image).unwrap();
                    let used = queue.use_next(surfaces[&name], true).unwrap();
                    shown.push((frame, used.image.bytes().to_vec()));
                    assert!(queue.shown(used.image.id()).is_some());
                    let result = PresentedResult::Shown {
                        time_usec: monotonic_usec(),
                        refresh_count: frame,
                    };
                    assert!(files.frame_presented(ID, name, frame, result));
                }
                ImageEvent::Closed(_, surface) => {
                    queue.close(surface);
                    closed += 1;
                }
            }
        }
        wire.retry_waiting(&mut files).unwrap();
        let output = wire.output();
        let sent = output.len();
        // A client that has ended reads no more.
        if stream.write_all(output).is_err() {
            break;
        }
        wire.sent(sent);
    }
    drop((queue, images));
    Served {
        shown,
        closed,
        left: account.used(),
        wakes: wakes.load(Ordering::Relaxed),
    }
}

fn socket() -> OwnedFd {
    rustix::net::socket_with(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::SEQPACKET,
        rustix::net::SocketFlags::CLOEXEC | rustix::net::SocketFlags::NONBLOCK,
        None,
    )
    .unwrap()
}

/// An application with one window. It writes its pixels through the handle and
/// not through a mapping, which Session cannot tell apart before it protects
/// the memory.
struct Application {
    pipe: Pipeline,
    root: Fid,
    requests: Fid,
    events: Fid,
    ring: Fid,
    frames: Fid,
    channel: OwnedFd,
    epochs: Epochs,
    window: WindowName,
    /// The last size it was given, with its serial.
    configured: (u64, (u32, u32)),
}

/// A ring that was granted, and its memory if a handle came with it.
struct Granted {
    record: RingGranted,
    layout: RingLayout,
}

impl Granted {
    fn fill(&self, memory: &std::fs::File, slot: u32, pixels: &[u8], generation: u64) {
        let pixel_offset = self.layout.pixel_offset(slot).unwrap();
        memory.write_all_at(pixels, pixel_offset).unwrap();
        let slot = self.layout.slot_offset(slot).unwrap();
        memory
            .write_all_at(&generation.to_le_bytes(), slot)
            .unwrap();
    }
}

impl Application {
    fn call(&mut self, tag: sophia_9p_client::records::Tag) -> Reply {
        self.pipe.wait(tag, Instant::now() + LIMIT).unwrap()
    }

    fn open(&mut self, path: &[&[u8]], flags: u32) -> Fid {
        let (tag, fid) = self.pipe.walk(self.root, path).unwrap();
        assert!(matches!(self.call(tag), Reply::Walk(qids) if qids.len() == path.len()));
        let tag = self.pipe.lopen(fid, flags).unwrap();
        assert!(matches!(self.call(tag), Reply::Lopen { .. }));
        fid
    }

    fn write(&mut self, file: Fid, record: &[u8]) {
        let tag = self.pipe.write(file, 0, record).unwrap();
        let reply = self.call(tag);
        assert!(
            matches!(&reply, Reply::Write(length) if *length as usize == record.len()),
            "{reply:?}"
        );
    }

    fn read(&mut self, file: Fid, length: u32) -> Vec<u8> {
        let tag = self.pipe.read(file, 0, length).unwrap();
        match self.call(tag) {
            Reply::Read(record) => record,
            other => panic!("{other:?}"),
        }
    }

    fn record(&mut self, file: Fid, family: Family, length: u32) -> Record {
        let record = self.read(file, length);
        Record::decode(Role::Application, family, &record).unwrap()
    }

    /// Waits for the next size and takes it.
    fn configure(&mut self) {
        let event = WindowEvent::decode(&self.read(self.events, 48)).unwrap();
        let WindowEvent::Configure {
            serial,
            width,
            height,
            ..
        } = event
        else {
            panic!("a size");
        };
        self.write(self.events, &WindowAck { serial }.encode().unwrap());
        self.configured = (serial, (width, height));
    }

    /// Creates its window and takes its first size.
    fn new(pipe: Pipeline, root: Fid) -> Self {
        let mut app = Self {
            pipe,
            root,
            requests: root,
            events: root,
            ring: root,
            frames: root,
            channel: socket(),
            epochs: EPOCHS,
            window: WindowName::from_raw(1).unwrap(),
            configured: (0, (0, 0)),
        };
        app.requests = app.open(&[b"app-v1"], 2);
        let create = AppRequest::Create {
            request: 1,
            width: 0,
            height: 0,
        };
        app.write(app.requests, &create.encode().unwrap());
        let created = app.read(app.requests, 48);
        let AppReply::Created { window, .. } = AppReply::decode(&created).unwrap() else {
            panic!("a window");
        };
        app.window = window;
        app.events = app.open(&[b"windows", window.as_bytes(), b"events"], 2);
        app.configure();
        app
    }

    /// The same, and joins the image channel.
    fn begin(pipe: Pipeline, root: Fid, directory: &Path) -> Self {
        let mut app = Self::new(pipe, root);
        let window = app.window;
        app.ring = app.open(&[b"windows", window.as_bytes(), b"pixel-ring-v1"], 2);
        app.frames = app.open(&[b"windows", window.as_bytes(), b"frames"], 2);
        let settings = app.open(&[b"pixel-channel-v1"], 0);
        let Record::Channel(channel) = app.record(settings, Family::Channel, 160) else {
            panic!("Channel comes first");
        };
        app.epochs = channel.epochs;
        let name = &channel.endpoint[..channel.endpoint_length as usize];
        let path = directory.join(std::str::from_utf8(name).unwrap());
        let address = rustix::net::SocketAddrUnix::new(path).unwrap();
        rustix::net::connect(&app.channel, &address).unwrap();
        let hello = application_hello(1, &channel.epochs);
        let flags = rustix::net::SendFlags::empty();
        assert_eq!(rustix::net::send(&app.channel, &hello, flags), Ok(40));
        let ready = app.record(settings, Family::Channel, 160);
        assert!(matches!(ready, Record::ChannelReady(_)));
        app
    }

    fn request(&mut self, request: u64, capacity: usize, returned: Option<RingRef>) -> Granted {
        match self.answer(request, capacity, returned) {
            Record::RingGranted(record) => Granted {
                layout: record.geometry.layout(Role::Application).unwrap(),
                record: *record,
            },
            other => panic!("{other:?}"),
        }
    }

    fn answer(&mut self, request: u64, capacity: usize, returned: Option<RingRef>) -> Record {
        let request = RingRequest {
            epochs: self.epochs,
            request,
            target: window_target(self.window.as_bytes()).unwrap(),
            geometry: RingGeometry {
                slots: 3,
                capacity: capacity as u64,
            },
            format: PixelFormat::Bgra,
            returned,
        };
        self.write(self.ring, &bytes!(request));
        self.record(self.ring, Family::Event, 120)
    }

    fn closed(&mut self, ring: RingRef, reason: RingClosedReason) {
        let closed = self.record(self.ring, Family::Event, 120);
        assert!(
            matches!(&closed, Record::RingClosed(closed)
                if closed.ring == ring && closed.reason == reason),
            "{closed:?}"
        );
    }

    /// The one handle to the memory of a new ring.
    fn memory(&mut self, granted: &Granted) -> std::fs::File {
        let mut packet = receive_image_datagram(self.channel.as_fd())
            .unwrap()
            .unwrap();
        let source = Record::decode(Role::Application, Family::Source, packet.bytes()).unwrap();
        let ring = granted.record.ring;
        assert!(matches!(source, Record::RingSource(source) if source.ring == ring));
        assert_eq!(packet.descriptor_count(), 1);
        let memory = std::fs::File::from(packet.take_descriptor(0).unwrap());
        let length = memory.metadata().unwrap().len();
        assert_eq!(length, granted.layout.source_bytes());
        memory
    }

    fn mapped(&mut self, ring: RingRef) {
        let epochs = self.epochs;
        self.write(self.ring, &bytes!(RingMapped { epochs, ring }));
        self.ready();
    }

    fn ready(&mut self) {
        let ready = self.record(self.ring, Family::Event, 120);
        assert!(matches!(ready, Record::RingReady(_)), "{ready:?}");
    }

    /// Offers one image, and reads all that is told about it.
    fn offer(&mut self, frame: u64, ring: RingRef, slot: u32, damage: Damage) -> Record {
        let (configure, (width, height)) = self.configured;
        let offer = FrameOffer {
            frame,
            configure,
            width,
            height,
            damage,
            source: SlotUse {
                ring: ring.id as u32,
                slot,
                generation: 2,
            },
        };
        self.write(self.frames, &bytes!(offer));
        let outcome = self.record(self.frames, Family::Frames, 80);
        let released = self.record(self.frames, Family::Frames, 80);
        assert!(matches!(released, Record::Released(released) if released.source == offer.source));
        if matches!(outcome, Record::Outcome(outcome) if outcome.result == OutcomeResult::Accepted)
        {
            let presented = self.record(self.frames, Family::Frames, 80);
            assert!(matches!(presented, Record::Presented(told) if told.frame == frame));
        }
        outcome
    }

    fn retire(&mut self) {
        let window = self.window;
        self.write(
            self.requests,
            &AppRequest::Retire { window }.encode().unwrap(),
        );
        let retired = AppReply::decode(&self.read(self.requests, 48)).unwrap();
        assert!(matches!(retired, AppReply::Retired { .. }));
    }
}

/// One image that the application draws.
pub(in crate::namespace_launch) struct Drawing {
    pub pixels: Vec<u8>,
    pub size: (u32, u32),
    /// What differs from the image before it.
    pub damage: Damage,
}

impl Drawing {
    pub(in crate::namespace_launch) fn whole(pixels: Vec<u8>, size: (u32, u32)) -> Self {
        let damage = Damage {
            x: 0,
            y: 0,
            width: size.0,
            height: size.1,
        };
        Self {
            pixels,
            size,
            damage,
        }
    }
}

/// Draws on a stream that has not logged in, and gives the last outcome.
fn application(
    stream: UnixStream,
    directory: &Path,
    drawings: &[Drawing],
    generation: u64,
) -> Record {
    let (pipe, root) = attached(stream);
    draw(pipe, root, directory, drawings, generation)
}

fn attached(stream: UnixStream) -> (Pipeline, Fid) {
    let limits = PipelineLimits {
        msize: 8192,
        max_outstanding: 2,
        max_fids: 12,
        max_buffered_output: 16384,
        max_buffered_input: 16384,
    };
    let mut pipe = Pipeline::over(stream, limits, LIMIT).unwrap();
    let (tag, root) = pipe.attach(b"", b"").unwrap();
    assert!(matches!(
        pipe.wait(tag, Instant::now() + LIMIT),
        Ok(Reply::Attach(_))
    ));
    (pipe, root)
}

/// The same, on a stream that has logged in. Frames count from 13. Each waits
/// until the one before it was presented, and until the window has its size.
///
/// Every image is in its own slot before the ring is ready, because the memory
/// is closed after that.
pub(in crate::namespace_launch) fn draw(
    pipe: Pipeline,
    root: Fid,
    directory: &Path,
    drawings: &[Drawing],
    generation: u64,
) -> Record {
    let mut app = Application::begin(pipe, root, directory);
    let granted = app.request(7, CAPACITY, None);
    let memory = app.memory(&granted);
    // The first image is in slot 1, so that a wrong offset would show.
    let slots = [1, 2, 0];
    assert!(drawings.len() <= slots.len());
    for (drawing, slot) in drawings.iter().zip(slots) {
        granted.fill(&memory, slot, &drawing.pixels, generation);
    }
    app.mapped(granted.record.ring);
    let late = memory.write_all_at(&[1], granted.layout.pixel_offset(1).unwrap());
    assert!(late.is_err(), "the handle writes no more");

    let mut last = None;
    for ((drawing, slot), frame) in drawings.iter().zip(slots).zip(13..) {
        while app.configured.1 != drawing.size {
            app.configure();
        }
        last = Some(app.offer(frame, granted.record.ring, slot, drawing.damage));
    }
    app.retire();
    last.expect("something to draw")
}

/// Opens a window without an image and gives what it heard after its first size,
/// up to the end of the pointer's second visit, with the text of the keymap.
pub(in crate::namespace_launch) fn listen(
    pipe: Pipeline,
    root: Fid,
) -> (Vec<u8>, Vec<WindowEvent>) {
    let mut app = Application::new(pipe, root);
    let keymap = app.open(&[b"keymap"], 0);
    let header = app.read(keymap, 16);
    let generation = u32::from_le_bytes(header[..4].try_into().unwrap());
    let tag = app
        .pipe
        .read(keymap, u64::from(generation) << 32, 4096)
        .unwrap();
    let Ok(Reply::Read(text)) = app.pipe.wait(tag, Instant::now() + LIMIT) else {
        panic!("the keymap");
    };
    let mut heard = Vec::new();
    loop {
        let bytes = app.read(app.events, 48);
        let event = WindowEvent::decode(&bytes).unwrap();
        let serial = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        app.write(app.events, &WindowAck { serial }.encode().unwrap());
        heard.push(event);
        let left = heard.iter().filter(|event| {
            let input = WindowInput::Leave;
            matches!(event, WindowEvent::Input { input: heard, .. } if *heard == input)
        });
        if left.count() == 2 {
            return (text.to_vec(), heard);
        }
    }
}

/// Premultiplied, and different at every place that a wrong offset would read.
pub(in crate::namespace_launch) fn picture() -> Vec<u8> {
    (0..CAPACITY / 4)
        .flat_map(|pixel| [pixel as u8, (pixel >> 8) as u8, (pixel >> 16) as u8, 255])
        .collect()
}

/// The picture, then a change within it, then an image for a smaller window.
pub(in crate::namespace_launch) fn drawings() -> [Drawing; 3] {
    let first = picture();
    let damage = Damage {
        x: 7,
        y: 5,
        width: 64,
        height: 32,
    };
    let mut second = first.clone();
    for y in damage.y..damage.y + damage.height {
        let row = ((y * SIZE.0 + damage.x) * 4) as usize;
        second[row..][..damage.width as usize * 4].fill(255);
    }
    let small = [9, 60, 200, 255].repeat((SMALLER.0 * SMALLER.1) as usize);
    [
        Drawing::whole(first, SIZE),
        Drawing {
            pixels: second,
            size: SIZE,
            damage,
        },
        Drawing::whole(small, SMALLER),
    ]
}

fn run_application(name: &str, pixels: Vec<u8>, generation: u64) -> (Served, Record) {
    let directory = Directory::new(name);
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || {
        // Session listens before it serves the first record.
        let drawings = [Drawing::whole(pixels, SIZE)];
        application(peer, &path, &drawings, generation)
    });
    let served = serve(host, &directory.0, grant());
    (served, client.join().unwrap())
}

#[test]
fn a_frame_travels_from_the_application_to_engine() {
    let (served, outcome) = run_application("frame", picture(), 2);
    assert!(matches!(outcome, Record::Outcome(o) if o.result == OutcomeResult::Accepted));
    assert_eq!(served.shown.len(), 1);
    let (frame, bytes) = &served.shown[0];
    assert_eq!(*frame, 13);
    assert!(*bytes == picture(), "every pixel");
    assert_eq!(served.closed, 1);
    assert_eq!(served.wakes, 1, "Engine gave the image back");
    // Only the source stays, because its handle was sent.
    assert_eq!(served.left, 6 * 1024 * 1024);
}

/// Two private images take turns, so the third frame goes over the first. It
/// needs the changes of the second too, and brings along nothing else: the
/// application drew one pixel more than it said.
#[test]
fn a_third_frame_is_copied_by_damage_alone_over_the_first() {
    let [first, second, _] = drawings();
    let at = |x: u32, y: u32| ((y * SIZE.0 + x) * 4) as usize;
    let damage = Damage {
        x: 1,
        y: 1,
        width: 1,
        height: 1,
    };
    let mut third = second.pixels.clone();
    third[at(1, 1)..][..4].fill(77);
    let expected = third.clone();
    third[at(0, 40)..][..4].fill(99);
    let drawn = [first.pixels.clone(), second.pixels.clone(), expected];
    let drawings = [
        first,
        second,
        Drawing {
            pixels: third,
            size: SIZE,
            damage,
        },
    ];
    let directory = Directory::new("partial");
    let (host, peer) = UnixStream::pair().unwrap();
    let path = directory.0.clone();
    let client = std::thread::spawn(move || application(peer, &path, &drawings, 2));
    let served = serve(host, &directory.0, grant());
    let last = client.join().unwrap();
    assert!(matches!(last, Record::Outcome(o) if o.result == OutcomeResult::Accepted));
    assert_eq!(served.shown.len(), 3);
    for ((frame, bytes), drawn) in served.shown.iter().zip(&drawn) {
        assert!(bytes == drawn, "frame {frame}");
    }
}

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

#[test]
fn a_frame_of_another_generation_or_broken_pixels_reaches_no_engine() {
    use sophia_protocol::pixel_ring::OutcomeCause::{GenerationChanged, PixelFormat};
    let mut broken = picture();
    let last = broken.len() - 1;
    broken[last] = 0;
    broken[last - 1] = 1;
    for (name, pixels, generation, cause) in [
        ("generation", picture(), 4, GenerationChanged),
        ("format", broken, 2, PixelFormat),
    ] {
        let (served, outcome) = run_application(name, pixels, generation);
        assert!(
            matches!(outcome, Record::Outcome(o) if o.result == OutcomeResult::Refused(cause)),
            "{outcome:?}"
        );
        assert!(served.shown.is_empty());
    }
}

/// A client library's own program, built elsewhere, with its own mapping.
#[test]
#[ignore = "set SOPHIA_FRAME_PEER to a program that takes --joined-frame DIR"]
fn a_frame_of_a_separate_program_travels_to_engine() {
    let (served, output) = run_peer("--joined-frame", grant());
    one_picture(&served, &output);
}

/// The same frame in version 2, where this host promises nothing.
#[test]
#[ignore = "set SOPHIA_FRAME_PEER to a program that takes --joined-frame-v2 DIR"]
fn a_version_two_frame_of_a_separate_program_travels_to_engine() {
    let grant = PixelGrant::v2(*grant().channel(), 0).unwrap();
    let (served, output) = run_peer("--joined-frame-v2", grant);
    one_picture(&served, &output);
    for (option, message) in [
        (
            "--joined-frame-v2-no-opt-in",
            "DEMO Create NotPermitted without opt-in",
        ),
        (
            "--joined-frame-v2-early-create",
            "DEMO Create NotPermitted before Hello",
        ),
    ] {
        let (served, output) = run_peer(option, grant);
        assert_eq!(output.status.code(), Some(1), "{option}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(message), "{option}: {error}");
        assert!(served.shown.is_empty());
        assert_eq!((served.closed, served.left), (0, 0), "nothing was reserved");
    }
}

fn run_peer(option: &str, grant: PixelGrant) -> (Served, std::process::Output) {
    let program = std::env::var_os("SOPHIA_FRAME_PEER").expect("the peer's path");
    let directory = Directory::new(option);
    let (host, peer) = UnixStream::pair().unwrap();
    let child = std::process::Command::new(program)
        .arg(option)
        .arg(&directory.0)
        .env_clear()
        .stdin(std::process::Stdio::from(OwnedFd::from(peer)))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let served = serve(host, &directory.0, grant);
    (served, child.wait_with_output().unwrap())
}

fn one_picture(served: &Served, output: &std::process::Output) {
    assert!(output.status.success(), "{output:?}");
    assert_eq!(served.shown.len(), 1);
    let (frame, bytes) = &served.shown[0];
    assert_eq!((*frame, bytes.len()), (13, CAPACITY));
    assert!(bytes.iter().any(|byte| *byte != bytes[0]), "a picture");
    assert_eq!(served.closed, 1);
}
