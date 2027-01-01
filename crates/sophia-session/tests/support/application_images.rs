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
use sophia_engine::{WindowImageQueue, WindowImageWithdrawal};
use sophia_protocol::application_files::{
    AppReply, AppRequest, WindowAck, WindowEnd, WindowEvent, WindowInput,
};
use sophia_protocol::pixel_ring::{
    Channel, Checked, Damage, Epochs, Family, FrameOffer, NeverShownCause, OutcomeResult,
    PixelFormat, PresentedResult, Record, RingClosedReason, RingDiscard, RingGeometry, RingGranted,
    RingLayout, RingMapped, RingRequest, RingReturn, Role, SlotUse, window_target,
};
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    NamespaceCapabilities, NamespaceContext, NamespaceId, NamespaceProfile,
};
use sophia_runtime::image_channel::application_hello;
use std::collections::VecDeque;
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
    withdrawn: Vec<u64>,
    closed: usize,
    left: u64,
    /// Handles of returned memory that were still open.
    kept: usize,
    /// The images that stay for the next Engine when this one has gone.
    newest: Vec<u64>,
    wakes: usize,
}

/// Serves one application until it hangs up. Every accepted frame counts as
/// shown at once.
fn serve(stream: UnixStream, directory: &Path, grant: PixelGrant) -> Served {
    serve_as(stream, directory, grant, VISIBLE)
}

/// What happens to the window from outside.
#[derive(Clone, Copy)]
struct Course<'a> {
    /// Its first size, with the scale in 120ths.
    first: ((u32, u32), u32),
    /// It is hidden until this frame is accepted and nothing is asked of Engine.
    until: u64,
    /// While it is hidden, the size that follows each of these frames.
    sizes: &'a [(u64, (u32, u32))],
    /// Whether Engine may say that it drew all of the window for a frame.
    whole: bool,
}

const VISIBLE: Course = Course {
    first: (SIZE, 120),
    until: 0,
    sizes: &[],
    whole: true,
};

fn serve_as(mut stream: UnixStream, directory: &Path, grant: PixelGrant, course: Course) -> Served {
    let Course {
        first,
        until,
        sizes,
        whole,
    } = course;
    let (mut hidden, mut last) = (until > 0, 0);
    let mut unwanted: VecDeque<(u32, UnwantedImage)> = VecDeque::new();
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
    let mut withdrawn = Vec::new();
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
                    assert!(files.configure(ID, name, first.0, first.1));
                }
                ImageEvent::Unwanted(image) => unwanted.push_back((0, image)),
                ImageEvent::Accepted(name, image) if hidden => {
                    last = image.layout().frame;
                    queue.accept(image).unwrap();
                    assert!(
                        unwanted.iter().all(|(_, image)| image.outdated),
                        "the image was not given back yet"
                    );
                    if let Some((_, size)) = sizes.iter().find(|(at, _)| *at == last) {
                        assert!(files.configure(ID, name, *size, 120));
                    }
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
        // Engine's answer takes some turns.
        for (turns, _) in &mut unwanted {
            *turns += 1;
        }
        while let Some((_, image)) = unwanted.pop_front_if(|(turns, _)| *turns > 3) {
            let UnwantedImage { image, .. } = image;
            let name = surfaces.iter().find(|(_, at)| **at == image.window);
            let name = *name.unwrap().0;
            assert_eq!(queue.withdraw(image), WindowImageWithdrawal::Withdrawn);
            let result = PresentedResult::NeverShown(NeverShownCause::Withdrawn);
            images.presented(name, image.frame, result, false);
            assert!(files.frame_presented(ID, name, image.frame, result));
            withdrawn.push(image.frame);
        }
        if hidden && last == until && unwanted.is_empty() {
            hidden = false;
            for (&name, &surface) in &surfaces {
                while let Some(used) = queue.use_next(surface, true) {
                    let id = used.image.id();
                    shown.push((id.frame, used.image.bytes().to_vec()));
                    let full = queue.shown(id).unwrap().full_damage;
                    let result = PresentedResult::Shown {
                        time_usec: monotonic_usec(),
                        refresh_count: id.frame,
                    };
                    images.presented(name, id.frame, result, full && whole);
                    assert!(files.frame_presented(ID, name, id.frame, result));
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
    let kept = images.returned.len();
    drop(queue);
    images.turn(&mut files, ID);
    let windows = images.windows.values();
    let newest = windows.flat_map(|window| window.accepted.iter().map(|one| one.image.frame));
    let newest = newest.collect();
    drop(images);
    Served {
        shown,
        closed,
        withdrawn,
        left: account.used(),
        kept,
        newest,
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
    /// How many a new ring gets.
    slots: u32,
    window: WindowName,
    /// The last size it was given, with its serial.
    configured: (u64, (u32, u32)),
    /// The slot of its last offer.
    offered: SlotUse,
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
        let mut app = Self::attached(pipe, root);
        app.create(1);
        app
    }

    fn attached(pipe: Pipeline, root: Fid) -> Self {
        let mut app = Self {
            pipe,
            root,
            requests: root,
            events: root,
            ring: root,
            frames: root,
            channel: socket(),
            epochs: EPOCHS,
            slots: 3,
            window: WindowName::from_raw(1).unwrap(),
            configured: (0, (0, 0)),
            offered: SlotUse {
                ring: 1,
                slot: 0,
                generation: 2,
            },
        };
        app.requests = app.open(&[b"app-v1"], 2);
        app
    }

    fn create(&mut self, request: u64) {
        let create = AppRequest::Create {
            request,
            width: 0,
            height: 0,
        };
        self.write(self.requests, &create.encode().unwrap());
        let created = self.read(self.requests, 48);
        let AppReply::Created { window, .. } = AppReply::decode(&created).unwrap() else {
            panic!("a window");
        };
        self.window = window;
        self.events = self.open(&[b"windows", window.as_bytes(), b"events"], 2);
        self.configure();
    }

    /// Another window beside this one, whose files stay open.
    fn another(&mut self, request: u64) {
        self.create(request);
        let window = self.window;
        self.ring = self.open(&[b"windows", window.as_bytes(), b"pixel-ring-v1"], 2);
        self.frames = self.open(&[b"windows", window.as_bytes(), b"frames"], 2);
    }

    /// The same, and joins the image channel.
    fn begin(pipe: Pipeline, root: Fid, directory: &Path) -> Self {
        let mut app = Self::new(pipe, root);
        let window = app.window;
        app.ring = app.open(&[b"windows", window.as_bytes(), b"pixel-ring-v1"], 2);
        app.frames = app.open(&[b"windows", window.as_bytes(), b"frames"], 2);
        app.join_channel(directory);
        app
    }

    fn join_channel(&mut self, directory: &Path) {
        self.join_named_channel(directory, b"pixel-channel-v1", 1);
    }

    fn join_named_channel(&mut self, directory: &Path, name: &[u8], version: u16) {
        let settings = self.open(&[name], 0);
        let Record::Channel(channel) = self.record(settings, Family::Channel, 160) else {
            panic!("Channel comes first");
        };
        self.epochs = channel.epochs;
        let name = &channel.endpoint[..channel.endpoint_length as usize];
        let path = directory.join(std::str::from_utf8(name).unwrap());
        let address = rustix::net::SocketAddrUnix::new(path).unwrap();
        rustix::net::connect(&self.channel, &address).unwrap();
        let hello = application_hello(version, &channel.epochs);
        let flags = rustix::net::SendFlags::empty();
        assert_eq!(rustix::net::send(&self.channel, &hello, flags), Ok(40));
        let ready = self.record(settings, Family::Channel, 160);
        assert!(matches!(ready, Record::ChannelReady(_)));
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
                slots: self.slots,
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
        let outcome = self.settle(frame, ring, slot, damage);
        if matches!(outcome, Record::Outcome(outcome) if outcome.result == OutcomeResult::Accepted)
        {
            let (told, _) = self.presented();
            assert_eq!(told, frame);
        }
        outcome
    }

    fn presented(&mut self) -> (u64, PresentedResult) {
        match self.record(self.frames, Family::Frames, 80) {
            Record::Presented(told) => (told.frame, told.result),
            other => panic!("{other:?}"),
        }
    }

    /// The same up to its Released.
    fn settle(&mut self, frame: u64, ring: RingRef, slot: u32, damage: Damage) -> Record {
        self.submit(frame, ring, slot, damage);
        self.outcome()
    }

    fn submit(&mut self, frame: u64, ring: RingRef, slot: u32, damage: Damage) {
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
        self.offered = offer.source;
    }

    /// What is told of the last offer, up to its Released.
    fn outcome(&mut self) -> Record {
        let outcome = self.record(self.frames, Family::Frames, 80);
        let released = self.record(self.frames, Family::Frames, 80);
        assert!(matches!(released, Record::Released(released) if released.source == self.offered));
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

/// Creates a window that gets no first size. Retired says so even when the
/// window ends before its `events` can be opened.
pub(in crate::namespace_launch) fn refused_a_size(pipe: Pipeline, root: Fid) {
    let mut app = Application::attached(pipe, root);
    let create = AppRequest::Create {
        request: 1,
        width: 0,
        height: 0,
    };
    app.write(app.requests, &create.encode().unwrap());
    let created = AppReply::decode(&app.read(app.requests, 48)).unwrap();
    let AppReply::Created { window, .. } = created else {
        panic!("a window");
    };
    let retired = AppReply::decode(&app.read(app.requests, 48)).unwrap();
    assert!(
        matches!(retired, AppReply::Retired { window: ended, cause: WindowEnd::Budget, .. }
            if ended == window),
        "{retired:?}"
    );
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
    let (served, output) = run_peer("--joined-frame", grant(), VISIBLE);
    one_picture(&served, &output);
}

/// The same frame in version 2, where this host promises nothing.
#[test]
#[ignore = "set SOPHIA_FRAME_PEER to a program that takes --joined-frame-v2 DIR"]
fn a_version_two_frame_of_a_separate_program_travels_to_engine() {
    let grant = PixelGrant::v2(*grant().channel(), 0).unwrap();
    let (served, output) = run_peer("--joined-frame-v2", grant, VISIBLE);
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
        let (served, output) = run_peer(option, grant, VISIBLE);
        assert_eq!(output.status.code(), Some(1), "{option}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(message), "{option}: {error}");
        assert!(served.shown.is_empty());
        assert_eq!((served.closed, served.left), (0, 0), "nothing was reserved");
    }
}

fn run_peer(option: &str, grant: PixelGrant, course: Course) -> (Served, std::process::Output) {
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
    let served = serve_as(host, &directory.0, grant, course);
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

#[path = "application_rings.rs"]
mod rings;

#[path = "application_transfer.rs"]
pub(crate) mod transfer;

impl ApplicationImages {
    pub(in crate::namespace_launch) fn trial_window(
        &self,
        name: WindowName,
    ) -> (PixelGrant, SurfaceId, ImageBudget) {
        assert!(self.is_open());
        (self.grant, self.windows[&name].surface, self.budget.clone())
    }
}

#[cfg(t461_pull)]
#[path = "pull_descriptor.rs"]
mod pull_descriptor;
#[cfg(t461_pull)]
#[path = "pull_producer.rs"]
mod pull_producer;
#[cfg(t461_pull)]
pub(in crate::namespace_launch) use pull_producer::transfer_client;

/// The child uses its real channel and answers each Configure. A second
/// Create lets the server see that the last acknowledgment has passed.
#[cfg(not(t461_pull))]
pub(in crate::namespace_launch) fn transfer_client(pipe: Pipeline, root: Fid) {
    let mut app = Application::new(pipe, root);
    app.join_channel(Path::new("."));
    #[cfg(t461_slot)]
    let mut producer = crate::namespace_launch::dispatch::transfer::slot::Producer::new();
    #[cfg(t461_slot)]
    producer.draw(app.epochs, app.window, app.configured);
    for _ in 2..=4 {
        app.configure();
        #[cfg(t461_slot)]
        if app.configured.0 == 3 {
            producer.draw(app.epochs, app.window, app.configured);
        }
    }
    app.write(
        app.requests,
        &AppRequest::Create {
            request: 2,
            width: 0,
            height: 0,
        }
        .encode()
        .unwrap(),
    );
    // A pending read holds the application until revocation ends the stream.
    let pending = app.pipe.read(app.events, 0, 48).unwrap();
    #[cfg(t461_slot)]
    {
        producer.draw(app.epochs, app.window, app.configured);
        producer.ready();
    }
    match app.pipe.wait(pending, Instant::now() + LIMIT) {
        Ok(Reply::Error(errno)) => assert_eq!(errno.0, 116),
        Err(sophia_9p_client::pipeline::PipelineError::Io(
            std::io::ErrorKind::UnexpectedEof
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::BrokenPipe,
        )) => {}
        other => panic!("revoked application read: {other:?}"),
    }
}
