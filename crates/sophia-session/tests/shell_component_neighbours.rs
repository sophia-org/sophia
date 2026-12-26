//! A panel sending pixel ring frames beside a misbehaving neighbour, through
//! Session's own connection owner. Authority is supplied; the protected launch
//! is tested elsewhere. The only time limits are liveness deadlines.
use sophia_config::ShellComponentRole;
use sophia_protocol::{shell_files::*, *};
use sophia_runtime::owned_ring_protocol::Event;
use sophia_runtime::*;
use sophia_session::shell_component_connections::*;
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[path = "../../sophia-runtime/tests/support/image_test_authority.rs"]
mod authority;
#[path = "../../sophia-runtime/tests/support/ring_workload/client.rs"]
mod client;
#[path = "../../sophia-runtime/tests/support/shell_file_peer.rs"]
mod raw;
use client::{RingClient, SLOTS, WAIT, WIDTH, check_pixels, paint};

const HEIGHT: u32 = 24;
const FRAME_BYTES: u64 = (WIDTH * HEIGHT * 4) as u64;
const FRAMES: u64 = 200;
/// Beside a flood every owner pass costs a full read of requests.
const FLOOD_FRAMES: u64 = 50;
/// Below the grant's 4096 resource ids. Reaching it fails the frame count.
const ENDLESS: u64 = 4000;
const OUTPUT: ContentOutputId = ContentOutputId {
    id: 1,
    generation: 1,
};
const ALLOCATION: ContentAllocationId = ContentAllocationId {
    id: 1,
    generation: 1,
};
/// Set for the process that `killed_panel` starts and kills.
const CHILD: &str = "SOPHIA_TEST_KILLED_PANEL";

fn resource(frame: u64) -> ContentResourceId {
    ContentResourceId {
        id: frame,
        generation: 1,
    }
}

/// The client half: a ring, one granted allocation, and frames.
struct Panel {
    client: RingClient,
    grant: ContentGrant,
    submissions: u64,
    receipts: u64,
    allocated: bool,
    /// The frame each slot still holds, and whether it was accepted.
    slots: [Option<(u64, bool)>; SLOTS],
    /// Accepted, and not yet retired by this client.
    accepted: VecDeque<u64>,
    settled: u64,
    returned: u64,
}

impl Panel {
    fn connect(path: &Path, grant: ContentGrant, role: ShellComponentRole) -> Self {
        let capabilities = match role {
            ShellComponentRole::Edge => {
                SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION
                    | SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
            }
            _ => SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER,
        };
        let mut panel = Self {
            client: RingClient::connect(path, grant, capabilities, HEIGHT),
            grant,
            submissions: 1,
            receipts: 1,
            allocated: false,
            slots: [None; SLOTS],
            accepted: VecDeque::new(),
            settled: 0,
            returned: 0,
        };
        panel.submit(ShellContentRecord::AllocationRequest(
            ContentAllocationRequest {
                grant,
                output: OUTPUT,
                allocation_request_id: 1,
                operation: 1,
                role: 1,
                edge: 1,
                prior: ContentAllocationId::default(),
                parent: ContentAllocationId::default(),
                parent_presentation_epoch: 0,
                anchor_parent_rect: ContentPixelRect::default(),
                desired_width: WIDTH,
                desired_height: HEIGHT,
                margins: ContentMargins::default(),
            },
        ));
        while !panel.allocated {
            panel.pump();
        }
        panel
    }

    /// Keeps both slots in flight until `frames` or `stop`, then returns how
    /// many frames settled, each exactly once and accepted.
    fn stream(mut self, frames: u64, stop: &AtomicBool) -> (Self, u64) {
        let mut frame = 0;
        while frame < frames && !stop.load(Ordering::Relaxed) {
            frame += 1;
            let slot = (frame % SLOTS as u64) as usize;
            while self.slots[slot].is_some() {
                self.settle();
            }
            let generation = 2 * frame;
            let request = OwnedCopyImageRequest {
                slot: OwnedSlotIdentity {
                    offer: frame,
                    slot,
                    generation,
                },
                resource: resource(frame),
                allocation: ALLOCATION,
                output: OUTPUT,
                topology_generation: 1,
                width: WIDTH,
                height: HEIGHT,
            };
            self.client
                .offer(request, generation, |pixels| paint(frame, pixels));
            self.slots[slot] = Some((frame, false));
        }
        while self.slots != [None; SLOTS] || !self.accepted.is_empty() {
            self.settle();
        }
        assert_eq!(self.settled, frame);
        (self, frame)
    }

    fn settle(&mut self) {
        if let Some(frame) = self.accepted.pop_front() {
            self.submit(ShellContentRecord::ResourceRetire(ContentResourceRetire {
                grant: self.grant,
                resource: resource(frame),
            }));
        } else {
            self.pump();
        }
    }

    fn submit(&mut self, record: ShellContentRecord) {
        self.submissions += 1;
        let header = ShellFileHeader {
            kind: match record {
                ShellContentRecord::AllocationRequest(_) => ShellFileKind::AllocationRequest,
                _ => ShellFileKind::ResourceRetire,
            },
            connection_epoch: self.grant.connection_epoch,
            submission_id: self.submissions,
            sequence: 0,
        };
        let body = ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(1_000_000 + self.submissions),
            record,
        };
        let bytes = match header.kind {
            ShellFileKind::AllocationRequest => encode_shell_file_allocation_request(header, body),
            _ => encode_shell_file_resource_retire(header, &body),
        }
        .unwrap();
        assert_eq!(self.client.peer.submit(&bytes).0, 119);
        while self.receipts < self.submissions {
            self.pump();
        }
        self.client.peer.clear();
    }

    fn pump(&mut self) {
        let bytes = self.client.event();
        if let Some(event) = Event::decode(&bytes) {
            let held = self.slots[event.slot.slot].take();
            assert_eq!(held, Some((event.slot.offer, true)), "{event:?}");
            assert_eq!((event.reason, event.changed_generation), (0, false));
            return;
        }
        let kind = decode_shell_file_record_at_revision(&bytes, ShellFileClass::Event, 10)
            .unwrap()
            .header
            .kind;
        match kind {
            ShellFileKind::Submitted => self.receipts += 1,
            ShellFileKind::AllocationResult => self.allocated = true,
            ShellFileKind::ResourceReleased => self.returned += 1,
            ShellFileKind::ResourceStatus => {
                let decoded = decode_shell_file_resource_status_at_revision(&bytes, 10).unwrap();
                let ShellContentRecord::ResourceStatus(status) = decoded.record else {
                    panic!("resource status holds {:?}", decoded.record);
                };
                let frame = status.resource.id;
                assert_eq!(status.status, 2, "{status:?}");
                let held = &mut self.slots[(frame % SLOTS as u64) as usize];
                assert_eq!(held.replace((frame, true)), Some((frame, false)));
                self.settled += 1;
                self.accepted.push_back(frame);
            }
            kind => panic!("unexpected journal record {kind:?}"),
        }
    }

    /// Runs after Session dropped its last lease.
    fn all_returned(mut self) -> Self {
        while self.returned < self.settled {
            self.pump();
        }
        self
    }
}

/// What Session's renderer side holds for one component.
struct Held {
    key: ComponentConnectionKey,
    published: bool,
    accepted: u64,
    /// The frames that may be in flight. Two copies found finished in one
    /// owner pass may be accepted in either order.
    awaited: [u64; SLOTS],
    leases: VecDeque<(u64, ContentResourceLease)>,
}

impl Held {
    fn lease(&mut self, transport: &ShellTransportConnection<'_>) {
        let mut slot = 0;
        while slot < SLOTS {
            let frame = self.awaited[slot];
            match transport.lease_content_resource(self.key.grant, resource(frame)) {
                Ok(lease) => {
                    self.accepted += 1;
                    self.leases.push_back((frame, lease));
                    self.awaited[slot] = self.awaited.into_iter().max().unwrap() + 1;
                }
                Err(_) => slot += 1,
            }
        }
    }

    /// A frame stays leased while later frames overwrite its slot, and is
    /// compared only then.
    fn release(&mut self, keep: usize) {
        while self.leases.len() > keep {
            let (frame, lease) = self.leases.pop_front().unwrap();
            check_pixels(frame, HEIGHT, lease.cpu_bytes().unwrap()).unwrap();
        }
    }
}

struct Running {
    /// Starts the stream; dropping it afterwards lets the client leave.
    go: Sender<()>,
    /// Zero when connected, then the frame count twice: once all have
    /// settled, and once all are released.
    told: Receiver<u64>,
    thread: JoinHandle<()>,
}

const ROLES: [(&str, ShellComponentRole); 2] = [
    ("neighbour", ShellComponentRole::Edge),
    ("panel", ShellComponentRole::Bar),
];

struct Session {
    owner: ShellComponentConnections,
    directory: PathBuf,
    held: Vec<Held>,
    deadline: Instant,
}

impl Session {
    fn new(name: &str) -> Self {
        let directory =
            std::env::temp_dir().join(format!("session-neighbours-{}-{name}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let mut owner = ShellComponentConnections::new().unwrap();
        for (id, role) in ROLES {
            let uid = rustix::process::geteuid().as_raw();
            owner.add(id, role, &directory.join(id), uid).unwrap();
        }
        Self {
            owner,
            directory,
            held: Vec::new(),
            deadline: Instant::now() + 3 * WAIT,
        }
    }

    fn begin(&mut self, slot: usize, peer_pid: u32) -> (ComponentConnectionKey, PathBuf) {
        let key = self.owner.reserve_attempt(slot).unwrap();
        self.owner
            .begin_authenticated_negotiation(
                key,
                &ProtectionDomainEvidence {
                    backend: ProtectionBackendKind::Bubblewrap,
                    supervisor_pid: std::process::id(),
                    peer_pid,
                    roles: [ProtectionDomainRole::MetadataShell].into(),
                },
                WAIT,
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: slot == 0,
                },
                Box::new(authority::Factory),
            )
            .unwrap();
        self.held.push(Held {
            key,
            published: false,
            accepted: 0,
            awaited: [1, 2],
            leases: VecDeque::new(),
        });
        (key, self.owner.socket_path(slot).unwrap().to_owned())
    }

    /// Connects a panel on its own thread, where its ring's mapping stays.
    fn panel(&mut self, slot: usize, frames: u64, stop: &Arc<AtomicBool>) -> Running {
        let (key, path) = self.begin(slot, std::process::id());
        let (tell, told) = channel();
        let (go, gone) = channel();
        let stop = stop.clone();
        let thread = std::thread::spawn(move || {
            let panel = Panel::connect(&path, key.grant, ROLES[slot].1);
            tell.send(0).unwrap();
            gone.recv().unwrap();
            let (panel, frames) = panel.stream(frames, &stop);
            tell.send(frames).unwrap();
            let panel = panel.all_returned();
            tell.send(frames).unwrap();
            // Stay connected until Session has closed this grant.
            let _ = gone.recv();
            drop(panel);
        });
        let mut running = Running { go, told, thread };
        self.told(&mut running);
        running
    }

    fn told(&mut self, running: &mut Running) -> u64 {
        loop {
            match running.told.try_recv() {
                Ok(frames) => return frames,
                Err(std::sync::mpsc::TryRecvError::Empty) => self.turn(),
                Err(error) => panic!("the panel failed first: {error}"),
            }
        }
    }

    /// The neighbour as a bare stream, admitted with a ring like any other.
    /// The descriptor keeps that ring registered.
    fn neighbour_stream(&mut self) -> (ComponentConnectionKey, UnixStream, OwnedFd) {
        let (key, path) = self.begin(0, std::process::id());
        let thread = std::thread::spawn(move || {
            Panel::connect(&path, key.grant, ROLES[0].1)
                .client
                .into_stream()
        });
        let (stream, image) = self.join(thread);
        (key, stream, image)
    }

    fn join<T>(&mut self, client: JoinHandle<T>) -> T {
        while !client.is_finished() {
            self.turn();
        }
        client.join().unwrap()
    }

    /// One owner pass; no connection may fail in it.
    fn turn(&mut self) {
        assert_eq!(self.pass(), []);
    }

    /// One owner pass in Session's order: wires and images, then records.
    /// Returns the connections that ended.
    fn pass(&mut self) -> Vec<(ComponentConnectionKey, ShellTransportError)> {
        assert!(Instant::now() < self.deadline, "Session stalled");
        for (_, result) in self.owner.poll_negotiations(65_536).into_iter().flatten() {
            result.unwrap();
        }
        let mut ended: Vec<_> = self.owner.turn_connected().into_iter().flatten().collect();
        let now = self.owner.content_clock_msec();
        for held in &mut self.held {
            if ended.iter().any(|(key, _)| *key == held.key)
                || self.owner.phase(held.key) != Ok(ComponentConnectionPhase::Connected)
            {
                continue;
            }
            let served = self
                .owner
                .with_connection(held.key, |transport| {
                    // Before the retire records, so that none is missed.
                    held.lease(transport);
                    serve_records(transport, now, &mut held.published)
                })
                .unwrap();
            ended.extend(served.err().map(|error| (held.key, error)));
            held.release(SLOTS);
        }
        let mut fds = self.owner.poll_fds();
        let wait = Duration::from_millis(1).try_into().unwrap();
        match rustix::event::poll(&mut fds, Some(&wait)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => ended,
            Err(error) => panic!("wait: {error}"),
        }
    }

    fn accepted(&self, slot: usize) -> u64 {
        self.held
            .iter()
            .find(|h| h.key.slot == slot)
            .unwrap()
            .accepted
    }

    /// Turns until the panel's whole stream has settled, returns every lease,
    /// sees the client told of each, and closes it.
    fn finish(&mut self, slot: usize, mut panel: Running) {
        let frames = self.told(&mut panel);
        let held = self.held.iter_mut().find(|h| h.key.slot == slot).unwrap();
        assert_eq!(held.accepted, frames);
        held.release(0);
        let key = held.key;
        self.told(&mut panel);
        self.owner.close(key).unwrap();
        drop(panel.go);
        self.join(panel.thread);
    }

    fn close(mut self) {
        for held in &self.held {
            self.owner.close(held.key).unwrap();
        }
        while !self.owner.collect().quiescent() {
            self.pass();
        }
        self.owner.finish_after_backend_drop(()).unwrap();
        drop(self.owner);
        std::fs::remove_dir(&self.directory).unwrap();
    }
}

fn serve_records(
    transport: &mut ShellTransportConnection<'_>,
    now: u64,
    published: &mut bool,
) -> Result<(), ShellTransportError> {
    if !std::mem::replace(published, true) {
        transport.publish_content_output_facts(
            TransactionId::from_raw(1),
            1,
            vec![ContentOutputFactsEntry {
                output: OUTPUT,
                local_width: WIDTH,
                local_height: 1080,
                scale_numerator: 1,
                scale_denominator: 1,
                scale_generation: 1,
            }],
        )?;
    }
    transport.service_content_resources(now)?;
    transport.service_content_allocation_requests(&[], now)?;
    if transport.next_content_allocation_request().is_none() {
        return Ok(());
    }
    let (width, height) = (WIDTH, HEIGHT);
    let snapshot = ContentAllocationSnapshot {
        native_opening: None,
        output: OUTPUT,
        allocation: ALLOCATION,
        scale_generation: 1,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: ContentMargins::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width,
            height,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width,
            height,
        },
        parent: ContentAllocationId::default(),
        anchor_parent_rect: ContentPixelRect::default(),
        allowed_reservation_extent: height,
    };
    transport.grant_content_allocation(1, snapshot, &[])
}

/// Many whole Tgetattr requests on the root, each answered with more bytes
/// than it has.
fn requests() -> Vec<u8> {
    let mut one = 19u32.to_le_bytes().to_vec();
    one.push(24);
    one.extend([0, 0]);
    one.extend(1u32.to_le_bytes());
    one.extend(0x7ffu64.to_le_bytes());
    // Far more tags than Session leaves unanswered, so none recurs early.
    (1..=u16::MAX - 1)
        .flat_map(|tag| {
            one[5..7].copy_from_slice(&tag.to_le_bytes());
            one.clone()
        })
        .collect()
}

#[test]
fn a_neighbour_that_stops_reading_does_not_hold_the_panel() {
    let mut session = Session::new("stalled");
    let (neighbour, mut stream, _image) = session.neighbour_stream();
    let panel = session.panel(1, FRAMES, &Arc::default());
    stream.set_nonblocking(true).unwrap();
    let requests = requests();
    let mut sent = 0;
    let mut refused = 0;
    // Refused twice with an owner pass between: that pass took nothing.
    while refused < 2 {
        match stream.write(&requests[sent..]) {
            Ok(count) => (sent, refused) = (sent + count, 0),
            Err(error) if error.kind() == ErrorKind::WouldBlock => refused += 1,
            Err(error) => panic!("neighbour: {error}"),
        }
        assert!(sent < requests.len(), "Session never stopped taking");
        session.turn();
    }

    panel.go.send(()).unwrap();
    session.finish(1, panel);

    assert_eq!(session.accepted(1), FRAMES);
    let refused = stream.write(&requests[sent..]).unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::WouldBlock, "it read nothing");
    assert_eq!(
        session.owner.phase(neighbour),
        Ok(ComponentConnectionPhase::Connected)
    );
    session.close();
}

#[test]
fn a_neighbour_sending_as_fast_as_it_can_does_not_hold_the_panel() {
    let mut session = Session::new("flood");
    let (neighbour, stream, _image) = session.neighbour_stream();
    let panel = session.panel(1, FLOOD_FRAMES, &Arc::default());
    // If Session never left this neighbour the test must still end.
    stream.set_write_timeout(None).unwrap();
    stream.set_read_timeout(None).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let answered = Arc::new(AtomicU64::new(0));
    let writer = std::thread::spawn({
        let (mut stream, stop) = (stream.try_clone().unwrap(), stop.clone());
        let end = Instant::now() + 2 * WAIT;
        move || {
            let requests = requests();
            while !stop.load(Ordering::Relaxed) && Instant::now() < end {
                stream.write_all(&requests).unwrap();
            }
        }
    });
    let reader = std::thread::spawn({
        let (mut stream, answered) = (stream, answered.clone());
        move || {
            let mut bytes = vec![0; 1 << 16];
            while let Ok(count @ 1..) = stream.read(&mut bytes) {
                answered.fetch_add(count as u64, Ordering::Relaxed);
            }
        }
    });
    while answered.load(Ordering::Relaxed) == 0 {
        session.turn();
    }

    let before = answered.load(Ordering::Relaxed);
    panel.go.send(()).unwrap();
    session.finish(1, panel);
    let after = answered.load(Ordering::Relaxed);

    assert!(!writer.is_finished(), "the flood ended first");
    // At least a full read of replies for every frame, so it was a flood.
    assert!(
        after - before > FLOOD_FRAMES * 65_536,
        "only {}",
        after - before
    );
    assert_eq!(
        session.owner.phase(neighbour),
        Ok(ComponentConnectionPhase::Connected)
    );
    stop.store(true, Ordering::Relaxed);
    session.join(writer);
    session.close();
    reader.join().unwrap();
}

/// The panel that `a_killed_panel_returns_every_charge` starts. Alone it does
/// nothing.
#[test]
fn killed_panel() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    // Session admits this process by its pid before it may connect.
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    let (epoch, path) = line.trim_end().split_once(' ').unwrap();
    let epoch = epoch.parse().unwrap();
    let grant = ContentGrant {
        connection_epoch: epoch,
        content_grant_epoch: epoch,
    };
    let panel = Panel::connect(Path::new(path), grant, ShellComponentRole::Bar);
    panel.stream(ENDLESS, &AtomicBool::new(false));
}

#[test]
fn a_killed_panel_returns_every_charge_and_leaves_its_neighbour_alone() {
    let mut session = Session::new("killed");
    let stop = Arc::new(AtomicBool::new(false));
    let neighbour = session.panel(0, ENDLESS, &stop);
    let alone = session.owner.accounting().reserved_bytes;
    neighbour.go.send(()).unwrap();

    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "killed_panel"])
        .env(CHILD, "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let (key, path) = session.begin(1, child.id());
    let epoch = key.grant.connection_epoch;
    assert_eq!(key.grant.content_grant_epoch, epoch, "sent as one number");
    writeln!(child.stdin.take().unwrap(), "{epoch} {}", path.display()).unwrap();
    while session.accepted(1) < 20 {
        session.turn();
    }
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(9)
    );

    let at_death = session.accepted(0);
    loop {
        let ended = session.pass();
        if !ended.is_empty() {
            assert_eq!(ended, [(key, ShellTransportError::NotConnected)]);
            break;
        }
    }
    session.owner.close(key).unwrap();
    // Only the two leased frames stay charged, and their pixels stay.
    while session.owner.collect().reserved_bytes != alone + SLOTS as u64 * FRAME_BYTES {
        session.turn();
    }
    assert_eq!(session.owner.accounting().retired_epochs, 1);
    let mut held = session.held.pop().unwrap();
    assert_eq!((held.key, held.leases.len()), (key, SLOTS));
    held.release(0);
    let after = session.owner.collect();
    assert_eq!((after.reserved_bytes, after.retired_epochs), (alone, 0));

    while session.accepted(0) < at_death + FRAMES {
        session.turn();
    }
    stop.store(true, Ordering::Relaxed);
    session.finish(0, neighbour);
    session.close();
}
