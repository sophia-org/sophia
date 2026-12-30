//! Real application files and Engine queue. The bounded byte stream and
//! presentation decision are supplied here. No ring or public frame records.
use super::*;
use sophia_runtime::private_transfer::{Failure, Offer, Request, Step};

#[path = "application_receiver.rs"]
mod receiver;
#[path = "application_transfer_workload.rs"]
mod workload;

const EXTENT: (u32, u32) = (9, 5);
const BYTES: usize = 9 * 5 * 4;

struct Owner {
    wire: Connection<WindowExport>,
    stream: UnixStream,
    files: WindowExport,
    images: ApplicationImages,
    // One grant on ID. A closed lane stays in the table without a receiver.
    receivers: BTreeMap<WindowName, Option<receiver::Transfer>>,
    queue: WindowImageQueue,
}

struct Lane {
    window: WindowName,
    surface: SurfaceId,
    serial: u64,
    sender: UnixStream,
}

impl Owner {
    fn connect(name: &str) -> (Self, Application) {
        Self::connect_with(
            name,
            &ImageBudget::new(LAUNCH_ACCOUNT_BYTES),
            Arc::new(|| {}),
        )
    }

    fn connect_with(
        name: &str,
        account: &ImageBudget,
        released: Arc<dyn Fn() + Send + Sync>,
    ) -> (Self, Application) {
        let directory = Directory::new(name);
        let endpoint = socket();
        let address = rustix::net::SocketAddrUnix::new(directory.0.join("image.sock")).unwrap();
        rustix::net::bind(&endpoint, &address).unwrap();
        rustix::net::listen(&endpoint, 1).unwrap();
        let (client, stream) = UnixStream::pair().unwrap();
        stream.set_nonblocking(true).unwrap();
        let mut files = WindowExport::new();
        files
            .admit(ID, admission(), ImagePath::Granted(grant()))
            .unwrap();
        let engine = EngineInstance::next().unwrap();
        let mut next = 0;
        let images = ApplicationImages::new(
            grant(),
            account,
            engine,
            Box::new(move || {
                next += 1;
                SurfaceId::new(next, 1)
            }),
            released,
        );
        let mut owner = Self {
            wire: Connection::new(ID, None, Limits::default()),
            stream,
            files,
            images,
            receivers: BTreeMap::new(),
            queue: WindowImageQueue::new(engine),
        };
        let app = owner.exchange(Some(endpoint), move || {
            let (pipe, root) = attached(client);
            let mut app = Application::new(pipe, root);
            app.join_channel(&directory.0);
            app
        });
        assert!(owner.images.is_open());
        (owner, app)
    }

    // Drive only the real 9P exchanges, independently of the supplied frame clock.
    fn exchange<T: Send>(
        &mut self,
        listener: Option<OwnedFd>,
        client: impl FnOnce() -> T + Send,
    ) -> T {
        std::thread::scope(|scope| {
            let app = scope.spawn(client);
            let end = Instant::now() + LIMIT;
            let mut channel = None;
            let mut input = [0; 8192];
            while !app.is_finished() {
                assert!(Instant::now() < end, "application exchange stalled");
                self.files.set_time(monotonic_usec());
                match self.stream.read(&mut input) {
                    Ok(0) => break,
                    Ok(n) => {
                        assert_eq!(self.wire.receive(&mut self.files, &input[..n]).unwrap(), n)
                    }
                    Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock),
                }
                if let Some(endpoint) = &listener
                    && !self.images.is_open()
                {
                    if channel.is_none() {
                        let flags =
                            rustix::net::SocketFlags::CLOEXEC | rustix::net::SocketFlags::NONBLOCK;
                        match rustix::net::accept_with(endpoint, flags) {
                            Ok(fd) => channel = Some(fd),
                            Err(e) => assert_eq!(e, rustix::io::Errno::AGAIN),
                        }
                    }
                    if let Some(fd) = &channel
                        && let Some(packet) = receive_image_datagram(fd.as_fd()).unwrap()
                    {
                        assert_eq!(
                            packet.bytes(),
                            application_hello(grant().version(), &EPOCHS)
                        );
                        assert_eq!(packet.descriptor_count(), 0);
                        self.images
                            .opened(&mut self.files, ID, channel.take().unwrap());
                    }
                }
                for event in self.images.turn(&mut self.files, ID) {
                    let ImageEvent::Opened(window, surface) = event else {
                        panic!("unexpected image event")
                    };
                    self.queue.open(surface);
                    assert!(self.files.configure(ID, window, EXTENT, 120));
                }
                self.wire.retry_waiting(&mut self.files).unwrap();
                let output = self.wire.output();
                if !output.is_empty() {
                    let sent = self.stream.write(output).unwrap();
                    self.wire.sent(sent);
                }
                std::thread::yield_now();
            }
            app.join().unwrap()
        })
    }

    fn bind(&mut self, app: &Application) -> Lane {
        self.bind_with(app, receiver::Backing::Supplied).unwrap()
    }

    fn bind_with(
        &mut self,
        app: &Application,
        backing: receiver::Backing,
    ) -> Result<Lane, Failure> {
        let window = app.window;
        let (serial, (width, height)) = app.configured;
        let capacity = width as usize * height as usize * 4;
        let (input, sender) = UnixStream::pair().unwrap();
        sender.set_nonblocking(true).unwrap();
        self.transfer_bind(window, serial, input, capacity, backing)?;
        Ok(Lane {
            window,
            surface: self.images.windows[&window].surface,
            serial,
            sender,
        })
    }
}

fn offer(frame: u64, now: Instant) -> Offer {
    let (width, height) = (EXTENT.0 as i32, EXTENT.1 as i32);
    Offer {
        layout: WindowImageLayout {
            frame,
            size: Size { width, height },
            stride: EXTENT.0 * 4,
            format: 1,
        },
        damage: Rect {
            x: 0,
            y: 0,
            width,
            height,
        },
        deadline: now + Duration::from_millis(50),
    }
}

fn picture(mark: u8) -> Vec<u8> {
    (0..BYTES / 4)
        .flat_map(|i| [i as u8, mark, 19, 255])
        .collect()
}

impl Lane {
    fn begin(&self, owner: &mut Owner, frame: u64, now: Instant) -> Result<Request, Failure> {
        owner.transfer_begin(self.window, self.serial, offer(frame, now), now)
    }

    fn send(&mut self, request: Request, pixels: &[u8]) {
        assert_eq!(request.bytes, BYTES);
        let mut bytes = request.frame.to_le_bytes().to_vec();
        bytes.extend((request.bytes as u64).to_le_bytes());
        bytes.extend(pixels);
        self.sender.write_all(&bytes).unwrap();
    }

    fn turn(&self, owner: &mut Owner, now: Instant) -> Result<Step, Failure> {
        owner.transfer_turn(self.window, now)
    }

    fn complete(&mut self, owner: &mut Owner, frame: u64, now: Instant, pixels: &[u8]) {
        let request = self.begin(owner, frame, now).unwrap();
        assert_eq!(request.frame, frame);
        self.send(request, pixels);
        assert_eq!(self.turn(owner, now), Ok(Step::Complete));
    }

    fn receive(
        &mut self,
        owner: &mut Owner,
        request: Request,
        payload: &[u8],
        now: Instant,
    ) -> usize {
        assert_eq!(request.bytes, payload.len());
        self.sender.write_all(&request.frame.to_le_bytes()).unwrap();
        self.sender
            .write_all(&(request.bytes as u64).to_le_bytes())
            .unwrap();
        let mut sent = 0;
        let mut turns = 0;
        loop {
            turns += 1;
            assert!(
                turns <= payload.len() / 1024 + 32,
                "transfer made no progress"
            );
            if sent < payload.len() {
                match self.sender.write(&payload[sent..]) {
                    Ok(n) => sent += n,
                    Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock),
                }
            }
            match self.turn(owner, now).unwrap() {
                Step::Complete => break,
                Step::Progress => (),
                step => panic!("unexpected receive result {step:?}"),
            }
        }
        assert_eq!(sent, payload.len());
        turns
    }

    fn publish(&self, owner: &mut Owner) -> Result<ImageEvent, Failure> {
        owner.transfer_publish(self.window)
    }

    fn show(&mut self, owner: &mut Owner, frame: u64, now: Instant, pixels: &[u8]) {
        self.complete(owner, frame, now, pixels);
        self.present(owner, frame, pixels);
    }

    fn present(&self, owner: &mut Owner, frame: u64, pixels: &[u8]) -> Option<Rect> {
        let ImageEvent::Accepted(name, image) = self.publish(owner).unwrap() else {
            panic!("no accepted image")
        };
        assert_eq!(name, self.window);
        assert_eq!(image.id().window, self.surface);
        assert_eq!(image.id().frame, frame);
        assert_eq!(image.bytes(), pixels);
        let id = image.id();
        owner.queue.accept(image).unwrap();
        let used = owner.queue.use_next(self.surface, true).unwrap();
        assert_eq!(used.image.id(), id);
        assert_eq!(used.image.bytes(), pixels);
        assert_eq!(owner.queue.shown(id).unwrap().image, id);
        assert!(owner.queue.shown(id).is_none());
        used.damage
    }
}

// Alternate the two destinations. The second has no baseline yet, the
// third reuses the first, and skipping frame four loses the baseline.
fn check_repair(name: &str, width: u32, height: u32) {
    let (mut owner, mut app) = Owner::connect(name);
    assert!(owner.files.configure(ID, app.window, (width, height), 120));
    owner.exchange(None, || app.configure());
    let mut lane = owner.bind(&app);
    let stride = width as usize * 4;
    let mut pixels = vec![255; stride * height as usize];
    let whole = Rect {
        x: 0,
        y: 0,
        width: width as i32,
        height: height as i32,
    };
    let patch = Rect {
        x: 13,
        y: 9,
        width: 64,
        height: 64,
    };
    for frame in [1, 2, 3, 5] {
        let now = Instant::now();
        let mut update = offer(frame, now);
        update.layout.size = Size {
            width: whole.width,
            height: whole.height,
        };
        update.layout.stride = width * 4;
        update.damage = if frame == 1 { whole } else { patch };
        let request = owner
            .transfer_begin(app.window, lane.serial, update, now)
            .unwrap();
        assert_eq!(request.area, if frame == 3 { patch } else { whole });
        let mut changed = Vec::new();
        for y in patch.y..patch.y + patch.height {
            let start = y as usize * stride + patch.x as usize * 4;
            let row = &mut pixels[start..start + patch.width as usize * 4];
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                pixel.copy_from_slice(&[x as u8, y as u8, frame as u8, 255]);
            }
            changed.extend_from_slice(row);
        }
        if frame == 5 {
            // The missed frame changed a pixel outside the reported patch.
            pixels[0] = 0;
        }
        let payload = if frame == 3 { &changed } else { &pixels };
        let turns = lane.receive(&mut owner, request, payload, now);
        eprintln!(
            "{width}x{height} repair frame={frame} requested={} turns={turns}",
            request.bytes
        );
        assert!(turns > 1, "even the patch spans several row vectors");
        lane.present(&mut owner, frame, &pixels);
    }
}

#[test]
fn alternating_destinations_repair_a_patch_and_refresh_after_a_gap() {
    check_repair("repair", 193, 119);
}

#[test]
#[ignore = "software pixel comparison at the three t466 sizes"]
fn full_size_window_transfers_match_every_pixel() {
    for (width, height) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
        check_repair("full-size", width, height);
    }
}

#[test]
fn a_partial_pixel_expires_without_blocking_the_other_window_or_replacing_the_last_frame() {
    let (mut owner, mut app) = Owner::connect("partial");
    let mut slow = owner.bind(&app);
    owner.exchange(None, || app.create(2));
    let mut fast = owner.bind(&app);
    assert_ne!(slow.surface, fast.surface);
    let now = Instant::now();
    let first = picture(1);
    slow.show(&mut owner, 1, now, &first);
    let original = owner.queue.current(slow.surface).unwrap().id();
    let request = slow.begin(&mut owner, 2, now).unwrap();
    slow.send(request, &picture(2)[..BYTES - 1]);
    assert_eq!(slow.turn(&mut owner, now), Ok(Step::Progress));
    assert_eq!(slow.turn(&mut owner, now), Ok(Step::Waiting));
    assert!(matches!(slow.publish(&mut owner), Err(Failure::Incomplete)));

    fast.show(&mut owner, 1, now, &picture(3));
    let due = offer(2, now).deadline;
    assert_eq!(
        slow.turn(&mut owner, due - Duration::from_nanos(1)),
        Ok(Step::Waiting)
    );
    assert_eq!(slow.turn(&mut owner, due), Err(Failure::Deadline));
    assert!(matches!(slow.publish(&mut owner), Err(Failure::Closed)));
    assert_eq!(slow.begin(&mut owner, 3, due), Err(Failure::Closed));
    assert!(owner.queue.use_next(slow.surface, true).is_none());
    let current = owner.queue.current(slow.surface).unwrap();
    assert_eq!(current.id(), original);
    assert_eq!(current.bytes(), first);
    fast.show(&mut owner, 2, due, &picture(4));
}

#[test]
fn final_reader_prevents_reuse_and_survives_owner_shutdown() {
    let (mut owner, app) = Owner::connect("retained");
    let mut lane = owner.bind(&app);
    let now = Instant::now();
    lane.show(&mut owner, 1, now, &picture(1));
    let reader = owner.queue.current(lane.surface).unwrap().clone();
    lane.show(&mut owner, 2, now, &picture(2));
    assert_eq!(lane.begin(&mut owner, 3, now), Err(Failure::Busy));
    assert_eq!(reader.bytes(), picture(1));
    drop(reader);
    lane.show(&mut owner, 3, now, &picture(3));
    let last = owner.queue.current(lane.surface).unwrap().clone();
    let budget = owner.images.budget.clone();
    drop(owner);
    assert!(budget.used() > 0);
    assert_eq!(last.bytes(), picture(3));
    drop(last);
    assert_eq!(budget.used(), 0);
}

#[cfg(all(feature = "experimental-resident-transfer", target_os = "linux"))]
#[test]
#[ignore = "isolated Linux registration and last-reader wake"]
fn resident_window_holds_its_launch_debit_and_wakes_only_on_final_release() {
    use receiver::Backing::Resident;
    let wake = sophia_wake::Wake::new().unwrap();
    let notify = wake.notifier();
    let launch = ImageBudget::new(LAUNCH_ACCOUNT_BYTES);
    let (mut owner, app) =
        Owner::connect_with("resident-first", &launch, Arc::new(move || notify.notify()));
    let mut lane = owner.bind_with(&app, Resident).unwrap();
    let charge = launch.used();
    assert_eq!(owner.images.budget.used(), charge);
    let spare = launch.reserve(LAUNCH_ACCOUNT_BYTES - charge).unwrap();
    let now = Instant::now();
    lane.show(&mut owner, 1, now, &picture(1));
    let first = owner.queue.current(lane.surface).unwrap().clone();
    let other = first.clone();
    lane.show(&mut owner, 2, now, &picture(2));
    wake.clear().unwrap();
    drop(first);
    assert_eq!(lane.begin(&mut owner, 3, now), Err(Failure::Busy));
    assert!(!wake.wait(Some(Instant::now())).unwrap());
    std::thread::spawn(move || {
        assert_eq!(other.bytes(), picture(1));
        drop(other);
    })
    .join()
    .unwrap();
    assert!(
        wake.wait(Some(Instant::now() + Duration::from_secs(2)))
            .unwrap()
    );
    wake.clear().unwrap();
    lane.show(&mut owner, 3, now, &picture(3));
    let reader = owner.queue.current(lane.surface).unwrap().clone();
    let grant = owner.images.budget.clone();
    drop(owner);
    launch.check_disposals();
    let extent = sophia_linux_peer::ResidentPixels::extent(BYTES).unwrap() as u64;
    let one_image = extent.max((BYTES as u64).next_multiple_of(4096) + 4096);
    assert_eq!(grant.used(), one_image);
    assert_eq!(launch.used(), LAUNCH_ACCOUNT_BYTES - charge + grant.used());

    let (mut next, replacement) = Owner::connect_with("resident-next", &launch, Arc::new(|| {}));
    assert!(matches!(
        next.bind_with(&replacement, Resident),
        Err(Failure::Budget)
    ));
    assert_eq!(next.images.budget.used(), 0);
    assert_eq!(reader.bytes(), picture(3));
    drop(reader);
    launch.check_disposals();
    assert_eq!(grant.used(), 0);
    // Leave the new grant one byte short, then admit it with exactly enough.
    let last = launch.reserve(1).unwrap();
    assert!(matches!(
        next.bind_with(&replacement, Resident),
        Err(Failure::Budget)
    ));
    drop(last);
    let mut resumed = next.bind_with(&replacement, Resident).unwrap();
    assert_eq!(launch.used(), LAUNCH_ACCOUNT_BYTES);
    resumed.show(&mut next, 1, now, &picture(4));
    drop(next);
    drop(spare);
    launch.check_disposals();
    assert_eq!(launch.take_disposal_fault(), None);
    assert_eq!(launch.used(), 0);
}

#[test]
fn revocation_between_complete_and_publish_denies_the_frame() {
    let (mut owner, app) = Owner::connect("revoked");
    let mut lane = owner.bind(&app);
    lane.complete(&mut owner, 1, Instant::now(), &picture(8));
    assert!(owner.files.revoke(ID));
    assert!(matches!(lane.publish(&mut owner), Err(Failure::Stale)));
    assert!(matches!(lane.publish(&mut owner), Err(Failure::Closed)));
    assert!(owner.queue.current(lane.surface).is_none());
}

#[test]
fn a_new_configure_needs_a_whole_answer_even_when_the_size_is_unchanged() {
    let (mut owner, mut app) = Owner::connect("whole-answer");
    let mut lane = owner.bind(&app);
    let now = Instant::now();
    lane.show(&mut owner, 1, now, &picture(1));
    let first = lane.serial;
    assert!(owner.files.configure(ID, app.window, EXTENT, 120));
    owner.exchange(None, || app.configure());
    lane.serial = app.configured.0;
    assert!(lane.serial > first);
    let mut partial = offer(2, now);
    partial.damage.width -= 1;
    assert_eq!(
        owner.transfer_begin(app.window, lane.serial, partial, now),
        Err(Failure::Invalid)
    );
    lane.complete(&mut owner, 2, now, &picture(2));
    assert_eq!(
        owner
            .files
            .transfer_configure(ID, app.window, grant(), first),
        Some(EXTENT)
    );
    lane.present(&mut owner, 2, &picture(2));
    assert_eq!(
        owner
            .files
            .transfer_configure(ID, app.window, grant(), first),
        None
    );
}

#[test]
fn retiring_a_configure_after_receipt_rejects_even_an_identically_sized_frame() {
    let (mut owner, mut app) = Owner::connect("configure");
    let mut lane = owner.bind(&app);
    // The oldest unanswered size stays live. The third replaces the second.
    let mut next = |owner: &mut Owner| {
        assert!(owner.files.configure(ID, app.window, EXTENT, 120));
        owner.exchange(None, || app.configure());
        app.configured.0
    };
    let second = next(&mut owner);
    assert!(second > lane.serial);
    lane.serial = second;
    lane.complete(&mut owner, 1, Instant::now(), &picture(4));
    assert!(next(&mut owner) > second);
    assert_eq!(
        owner
            .files
            .transfer_configure(ID, lane.window, grant(), second),
        None
    );
    assert!(matches!(lane.publish(&mut owner), Err(Failure::Stale)));
    assert!(owner.queue.current(lane.surface).is_none());
}

// The compound Session test owns the clock, never the window's grant
// or image. Keep the real application connection open until teardown.
#[cfg(feature = "experimental-panel-transfer")]
pub(crate) struct WindowPeer {
    owner: Owner,
    lane: Lane,
    _app: Application,
    now: Instant,
}

#[cfg(feature = "experimental-panel-transfer")]
impl WindowPeer {
    pub(crate) fn open(name: &str) -> Self {
        let (mut owner, app) = Owner::connect(name);
        #[cfg(all(feature = "experimental-resident-transfer", target_os = "linux"))]
        let lane = owner.bind_with(&app, receiver::Backing::Resident).unwrap();
        #[cfg(not(all(feature = "experimental-resident-transfer", target_os = "linux")))]
        let lane = owner.bind(&app);
        Self {
            owner,
            lane,
            _app: app,
            now: Instant::now(),
        }
    }

    pub(crate) fn draw(&mut self, n: u64) {
        self.lane
            .show(&mut self.owner, n, self.now, &picture(n as u8));
    }

    pub(crate) fn withhold_suffix(&mut self, n: u64) {
        let request = self.lane.begin(&mut self.owner, n, self.now).unwrap();
        self.lane.send(request, &picture(n as u8)[..BYTES - 1]);
        assert_eq!(
            self.lane.turn(&mut self.owner, self.now),
            Ok(Step::Progress)
        );
        assert_eq!(self.lane.turn(&mut self.owner, self.now), Ok(Step::Waiting));
        assert!(matches!(
            self.lane.publish(&mut self.owner),
            Err(Failure::Incomplete)
        ));
        self.retained(n - 1);
    }

    pub(crate) fn retained(&mut self, n: u64) {
        assert!(self.owner.queue.use_next(self.lane.surface, true).is_none());
        let current = self.owner.queue.current(self.lane.surface).unwrap();
        assert_eq!(current.id().frame, n);
        assert_eq!(current.bytes(), picture(n as u8));
    }

    pub(crate) fn expire(mut self, n: u64) {
        let due = offer(n, self.now).deadline;
        assert_eq!(
            self.lane
                .turn(&mut self.owner, due - Duration::from_nanos(1)),
            Ok(Step::Waiting)
        );
        assert_eq!(self.lane.turn(&mut self.owner, due), Err(Failure::Deadline));
        assert!(matches!(
            self.lane.publish(&mut self.owner),
            Err(Failure::Closed)
        ));
        self.retained(n - 1);
        let budget = self.owner.images.budget.clone();
        drop(self);
        #[cfg(feature = "experimental-resident-transfer")]
        {
            budget.check_disposals();
            assert_eq!(budget.take_disposal_fault(), None);
        }
        assert_eq!(budget.used(), 0);
    }
}
