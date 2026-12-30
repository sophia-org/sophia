//! The same Session owner and revision 10 neighbour as the ring tests.
//! One private panel uses the ordinary grant, allocation and retirement
//! records with the private offer, request and release on the same 9P wire.
use crate::{live_session::tests::shell_file_peer as raw, test_image_authority as authority};
include!("neighbours.rs");

#[cfg(feature = "experimental-resident-transfer")]
#[path = "../../../sophia-runtime/tests/support/ring_workload/worker.rs"]
mod worker;

const CONTROL: u32 = 7;
// The resident build shares one process lock allowance. Isolate its
// worker observation and do not compete for the same locked pages.
static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn word(record: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(record[at..at + 8].try_into().unwrap())
}

// Match each first-frame record against the SDK vectors. Only assigned
// epochs and journal positions vary between Session runs.
fn check_record(tag: &str, bytes: &[u8], grant: ContentGrant, sequence: Option<u64>) {
    let hex = include_str!("../../../../protocol/golden/sophia-shell-transfer-v1.tsv")
        .lines()
        .find_map(|line| line.split_once('\t').filter(|(name, _)| *name == tag))
        .unwrap()
        .1;
    assert_eq!(hex.len(), 2 * bytes.len());
    let mut expected: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    for (at, value) in [
        (8, grant.connection_epoch),
        (16, grant.content_grant_epoch),
        (24, grant.content_grant_epoch),
    ] {
        expected[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }
    if let Some(seq) = sequence {
        expected[32..40].copy_from_slice(&seq.to_le_bytes());
    }
    assert_eq!(expected, bytes);
}

struct PrivatePanel {
    retained: bool,
    peer: raw::Peer,
    stream: UnixStream,
    grant: ContentGrant,
    sequence: u64,
    returned: u64,
}

impl PrivatePanel {
    fn connect(path: &Path, grant: ContentGrant) -> Self {
        Self::connect_profile(path, grant, false)
    }

    fn connect_profile(path: &Path, grant: ContentGrant, retained: bool) -> Self {
        Self::before_allocation(path, grant, retained).allocate()
    }

    fn negotiate(path: &Path, grant: ContentGrant, retained: bool) -> raw::Peer {
        let frame_bit = if retained { 1 << 18 } else { 0 };
        let mut peer = raw::Peer::connect(path);
        peer.authenticate();
        let negotiate = encode_shell_file_negotiate(
            ShellFileHeader {
                kind: ShellFileKind::Negotiate,
                connection_epoch: grant.connection_epoch,
                submission_id: 1,
                sequence: 0,
            },
            ShellV1ClientHello {
                minimum_revision: 18,
                maximum_revision: 18,
                required_capabilities: 0x0800_0781 | frame_bit,
            },
        )
        .unwrap();
        peer.submit_acknowledged(&negotiate, 1);
        let negotiated = peer.next_event();
        let welcome = decode_shell_file_negotiated(&negotiated).unwrap().welcome;
        assert_eq!(
            (welcome.selected_revision, welcome.capabilities),
            (18, 0x0800_0783 | frame_bit)
        );
        peer.ack(&negotiated);
        if retained {
            // The test peer uses this solely as the submission layout selector.
            peer.set_revision(SHELL_FRAME_REVISION);
        }
        peer
    }

    fn before_allocation(path: &Path, grant: ContentGrant, retained: bool) -> Self {
        let peer = Self::negotiate(path, grant, retained);
        let stream = UnixStream::connect(path.with_file_name("pixel-v1.sock")).unwrap();
        stream.set_write_timeout(Some(WAIT)).unwrap();
        Self {
            retained,
            peer,
            stream,
            grant,
            sequence: 2,
            returned: 0,
        }
    }

    fn allocate(self) -> Self {
        let mut panel = self;
        let grant = panel.grant;
        panel.submit(2, allocation(grant));
        let result = decode_shell_file_allocation_result(&panel.event()).unwrap();
        assert_eq!(result.transaction.raw(), 1_000_002);
        panel.peer.open(CONTROL, b"pixel-transfer-v1", 2);
        let discovery = panel.peer.read(CONTROL, 0);
        assert_eq!(&discovery[..4], b"ST1D");
        assert_eq!(discovery.len(), 88);
        let fields: Vec<_> = (8..88).step_by(8).map(|at| word(&discovery, at)).collect();
        assert_eq!(
            fields,
            [
                grant.connection_epoch,
                grant.content_grant_epoch,
                grant.content_grant_epoch,
                1,
                1,
                1,
                1,
                1,
                WIDTH as u64,
                HEIGHT as u64
            ]
        );
        check_record("ST1D", &discovery, grant, None);
        panel
    }

    fn submit(&mut self, id: u64, record: ShellContentRecord) {
        let bytes = submission(self.grant, id, record);
        assert_eq!(self.peer.submit(&bytes).0, 119);
        let receipt = decode_shell_file_submitted_at_revision(&self.event(), 8).unwrap();
        assert_eq!(receipt.submission_id, id);
        self.peer.clear();
    }

    fn event(&mut self) -> Vec<u8> {
        self.next(None).unwrap()
    }

    fn collect(&mut self, count: u64) {
        if self.returned < count {
            assert_eq!(self.next(Some(count)), None);
        }
        assert_eq!(self.returned, count);
    }

    fn next(&mut self, stop: Option<u64>) -> Option<Vec<u8>> {
        loop {
            let bytes = self
                .peer
                .try_event_with(|rest| {
                    let at = if rest.starts_with(b"ST1") { 4 } else { 0 };
                    u32::from_le_bytes(rest[at..at + 4].try_into().unwrap()) as usize
                })
                .unwrap();
            self.sequence += 1;
            let kind = if bytes.starts_with(b"ST1") {
                assert_eq!(bytes.len(), 96);
                assert_eq!(word(&bytes, 8), self.grant.connection_epoch);
                assert_eq!(word(&bytes, 16), self.grant.content_grant_epoch);
                assert_eq!(word(&bytes, 24), self.grant.content_grant_epoch);
                assert_eq!(word(&bytes, 32), self.sequence);
                None
            } else {
                let layout = if self.retained {
                    SHELL_FRAME_REVISION
                } else {
                    8
                };
                let header =
                    decode_shell_file_record_at_revision(&bytes, ShellFileClass::Event, layout)
                        .unwrap()
                        .header;
                assert_eq!(header.connection_epoch, self.grant.connection_epoch);
                assert_eq!(header.sequence, self.sequence);
                Some(header.kind)
            };
            let ack = encode_shell_file_ack(ShellFileAck {
                connection_epoch: self.grant.connection_epoch,
                sequence: self.sequence,
            })
            .unwrap();
            assert_eq!(self.peer.write(4, &ack).0, 119);
            match kind {
                Some(ShellFileKind::ObjectPublished) => {}
                Some(ShellFileKind::ResourceReleased) => {
                    let r = decode_shell_file_resource_released(&bytes).unwrap();
                    let ShellContentRecord::ResourceReleased(r) = r.record else {
                        unreachable!()
                    };
                    self.returned += 1;
                    assert_eq!((r.grant, r.resource), (self.grant, resource(self.returned)));
                    if Some(self.returned) == stop {
                        return None;
                    }
                }
                _ => return Some(bytes),
            }
        }
    }

    fn transfer_event(&mut self, magic: &[u8; 4], n: u64) -> Vec<u8> {
        let bytes = self.event();
        assert_eq!(&bytes[..4], magic);
        assert_eq!(
            (word(&bytes, 40), word(&bytes, 48), word(&bytes, 56)),
            (n, n, 1)
        );
        bytes
    }

    fn draw(&mut self, n: u64) {
        self.draw_with_pause(n, || {});
    }

    fn draw_with_pause(&mut self, n: u64, before_last_byte: impl FnOnce()) {
        let mut offer = b"ST1O".to_vec();
        offer.extend(128u32.to_le_bytes());
        for v in [
            self.grant.connection_epoch,
            self.grant.content_grant_epoch,
            self.grant.content_grant_epoch,
            n,
            n,
            1,
            1,
            1,
            1,
            1,
            1,
        ] {
            offer.extend(v.to_le_bytes());
        }
        for v in [WIDTH, HEIGHT, WIDTH * 4, 1, 0, 0, WIDTH, HEIGHT] {
            offer.extend(v.to_le_bytes());
        }
        if n == 1 {
            check_record("ST1O", &offer, self.grant, None);
        }
        assert_eq!(
            self.peer.write(CONTROL, &offer),
            (119, 128u32.to_le_bytes().to_vec())
        );
        let request = self.transfer_event(b"ST1Q", n);
        if n == 1 {
            check_record("ST1Q", &request, self.grant, Some(self.sequence));
        }
        assert_eq!(word(&request, 80), FRAME_BYTES);
        let mut bytes = vec![0; FRAME_BYTES as usize];
        paint(n, &mut bytes);
        self.stream.write_all(&n.to_le_bytes()).unwrap();
        self.stream.write_all(&FRAME_BYTES.to_le_bytes()).unwrap();
        let (last, prefix) = bytes.split_last().unwrap();
        self.stream.write_all(prefix).unwrap();
        before_last_byte();
        self.stream.write_all(std::slice::from_ref(last)).unwrap();
        let status = decode_shell_file_resource_status(&self.event()).unwrap();
        assert_eq!(status.transaction.raw(), n);
        let ShellContentRecord::ResourceStatus(status) = status.record else {
            unreachable!()
        };
        assert_eq!((status.grant, status.resource), (self.grant, resource(n)));
        assert_eq!(
            (status.status, status.reason, status.admitted_bytes),
            (2, 0, FRAME_BYTES)
        );
        let release = self.transfer_event(b"ST1R", n);
        if n == 1 {
            check_record("ST1R", &release, self.grant, Some(self.sequence));
        }
        assert_eq!(word(&release, 88), 0);
        if self.retained {
            return;
        }
        self.submit(
            n + 2,
            ShellContentRecord::ResourceRetire(ContentResourceRetire {
                grant: self.grant,
                resource: resource(n),
            }),
        );
    }
}

impl Session {
    fn begin_private(&mut self, pid: u32) -> (ComponentConnectionKey, PathBuf) {
        self.begin_panel_profile(pid, false)
    }

    fn begin_panel_profile(
        &mut self,
        pid: u32,
        retained: bool,
    ) -> (ComponentConnectionKey, PathBuf) {
        #[cfg(feature = "experimental-resident-transfer")]
        self.owner.prepare_panel_listener(1).unwrap();
        let key = self.owner.reserve_attempt(1).unwrap();
        self.owner.select_trial(key).unwrap();
        #[cfg(feature = "experimental-native-frame-transaction")]
        {
            self.owner.connections[1].trial.as_mut().unwrap().retained = retained;
        }
        #[cfg(not(feature = "experimental-native-frame-transaction"))]
        assert!(!retained);
        // Keep one image until the next one is ready. A third image must
        // wait for a return because the private receiver has two places.
        self.begin_reserved(key, pid, true, 1)
    }

    fn private(&mut self, frames: u64) -> Running {
        let (key, path) = self.begin_private(std::process::id());
        let (tell, told) = channel();
        let (go, gone) = channel();
        let thread = std::thread::spawn(move || {
            let mut panel = PrivatePanel::connect(&path, key.grant);
            tell.send(0).unwrap();
            gone.recv().unwrap();
            for n in 1..=frames {
                panel.draw(n);
            }
            tell.send(frames).unwrap();
            panel.collect(frames);
            panel.peer.no_event();
            tell.send(frames).unwrap();
            let _ = gone.recv();
        });
        let mut running = Running { go, told, thread };
        assert_eq!(self.told(&mut running), 0);
        running
    }
}

fn expected_panel_image() -> u64 {
    let floor = FRAME_BYTES.next_multiple_of(4096) + 4096;
    #[cfg(feature = "experimental-resident-transfer")]
    let floor =
        floor.max(sophia_linux_peer::ResidentPixels::extent(FRAME_BYTES as usize).unwrap() as u64);
    floor
}

fn expected_panel_queue() -> u64 {
    let floor = 128 * 1024;
    #[cfg(feature = "experimental-resident-transfer")]
    let floor = {
        let (probe, _) = UnixStream::pair().unwrap();
        floor.max(rustix::net::sockopt::socket_recv_buffer_size(&probe).unwrap() as u64)
    };
    floor
}

#[test]
fn pending_pixel_stream_spends_once_before_allocation_and_returns_on_close() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    // Cancel the first attempt with a peer already in the listen queue.
    // Run the second with space for precisely one stream and two images.
    for cancel in [true, false] {
        let mut session = Session::new(if cancel { "q-cancel" } else { "q-join" });
        let bytes = session.owner.panel_accounts.bytes.clone();
        let unrelated = bytes.reserve(777).unwrap();
        let sources = session.owner.panel_accounts.sources.clone();
        let (key, path) = session.begin_private(std::process::id());
        let pixel = path.with_file_name("pixel-v1.sock");
        let panel = session.join(std::thread::spawn(move || {
            PrivatePanel::before_allocation(&path, key.grant, false)
        }));
        assert!(pixel.exists());
        let queue = expected_panel_queue();
        assert_eq!(bytes.used(), queue + 777);
        assert_eq!(sources.used(), 0);
        let images = 2 * expected_panel_image();
        let rest = bytes.reserve((64 << 20) - 777 - queue - images).unwrap();
        let panel = if cancel {
            panel
        } else {
            let panel = session.join(std::thread::spawn(move || panel.allocate()));
            assert!(!pixel.exists());
            assert_eq!(bytes.used(), 64 << 20);
            assert_eq!(sources.used(), 1);
            panel
        };
        session.owner.close(key).unwrap();
        assert!(!pixel.exists());
        #[cfg(feature = "experimental-resident-transfer")]
        bytes.check_disposals();
        assert_eq!(
            (bytes.used(), sources.used()),
            ((64 << 20) - queue - images, 0)
        );
        drop(rest);
        assert_eq!(bytes.used(), 777);
        drop(unrelated);
        drop(panel);
        session.close();
    }
}

#[test]
fn a_stalled_neighbour_leaves_the_private_panel_running() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    stalled("private-stalled", Session::private);
}

#[test]
fn a_busy_neighbour_and_the_private_panel_both_progress() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    flood("private-flood", Session::private);
}

fn quiet(owner: &ShellComponentConnections, length: Duration) -> bool {
    let mut fds = owner.poll_fds();
    assert!(!fds.is_empty());
    assert!(!owner.output_pending());
    assert_eq!(owner.authentication_wait(Instant::now()), Duration::MAX);
    rustix::event::poll(&mut fds, Some(&length.try_into().unwrap())).unwrap() == 0
}

#[test]
fn a_settled_private_panel_sleeps_until_the_next_offer() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    let mut session = Session::new("private-idle");
    let (key, path) = session.begin_private(std::process::id());
    session.held[0].keep = 0;
    let connect = || {
        session.join(std::thread::spawn(move || {
            PrivatePanel::connect(&path, key.grant)
        }))
    };
    #[cfg(feature = "experimental-resident-transfer")]
    let (mut panel, worker) = worker::Worker::of("pixel-release", connect);
    #[cfg(not(feature = "experimental-resident-transfer"))]
    let mut panel = connect();
    let mut panel = session.join(std::thread::spawn(move || {
        for n in 1..=12 {
            panel.draw(n);
        }
        panel.collect(12);
        panel.peer.no_event();
        panel
    }));
    assert_eq!(session.accepted(1), 12);
    let settle = Instant::now() + Duration::from_millis(50);
    while Instant::now() < settle {
        session.turn();
    }
    #[cfg(feature = "experimental-resident-transfer")]
    let before = worker.usage();
    assert!(quiet(&session.owner, Duration::from_millis(500)));
    #[cfg(feature = "experimental-resident-transfer")]
    {
        let used = worker.usage().since(before);
        assert_eq!((used.cpu_ns, used.switches, used.minor_faults), (0, 0, 0));
    }

    // A real next offer must break the same wait, even without periodic turns.
    let sender = std::thread::spawn(move || {
        panel.draw(13);
        panel.collect(13);
        panel
    });
    assert!(!quiet(&session.owner, WAIT));
    let panel = session.join(sender);
    assert_eq!(session.accepted(1), 13);
    session.close();
    drop(panel);
}

const CHILD: &str = "SOPHIA_TEST_PRIVATE_PANEL_CHILD";

#[test]
fn private_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    let (epoch, path) = line.trim_end().split_once(' ').unwrap();
    let epoch = epoch.parse().unwrap();
    let grant = ContentGrant {
        connection_epoch: epoch,
        content_grant_epoch: epoch,
    };
    if std::env::var_os(CHILD).as_deref() == Some(std::ffi::OsStr::new("allocation")) {
        let mut peer = PrivatePanel::negotiate(Path::new(path), grant, false);
        let mut signal = String::new();
        std::io::stdin().read_line(&mut signal).unwrap();
        assert_eq!(signal, "allocate\n");
        assert_eq!(peer.submit(&submission(grant, 2, allocation(grant))).0, 119);
        signal.clear();
        std::io::stdin().read_line(&mut signal).unwrap();
        return;
    }
    let mut panel = PrivatePanel::connect(Path::new(path), grant);
    for n in 1..=4000 {
        panel.draw(n);
    }
    panic!("the owner never stopped the producer");
}

#[test]
fn a_killed_private_panel_keeps_only_the_last_reader_charged() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    let mut session = Session::new("private-killed");
    let stop = Arc::new(AtomicBool::new(false));
    let neighbour = session.panel(0, 4000, &stop);
    let alone = session.owner.accounting().reserved_bytes;
    neighbour.go.send(()).unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "shell_component_connections::panel::tests::progress::private_child",
        ])
        .env(CHILD, "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let (key, path) = session.begin_private(child.id());
    let epoch = key.grant.connection_epoch;
    assert_eq!(key.grant.content_grant_epoch, epoch);
    writeln!(child.stdin.take().unwrap(), "{epoch} {}", path.display()).unwrap();
    while session.accepted(1) < 20 {
        session.turn();
    }
    let sources = session.owner.connections[1].panel_budget.sources.clone();
    let bytes = session.owner.panel_accounts.bytes.clone();
    assert!(bytes.used() >= 2 * FRAME_BYTES + 128 * 1024);
    assert_eq!(sources.used(), 1);
    child.kill().unwrap();
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&child.wait().unwrap()),
        Some(9)
    );
    let at_death = session.accepted(0);
    loop {
        let ended = session.pass();
        if !ended.is_empty() {
            // Either the wire reports EOF or the private transfer turns
            // after the wire has recorded the disconnect.
            assert_eq!(ended.len(), 1);
            assert_eq!(ended[0].0, key);
            match &ended[0].1 {
                ShellTransportError::NotConnected => {}
                ShellTransportError::Io(reason) if reason == "peer_closed" => {}
                error => panic!("unexpected producer exit {error:?}"),
            }
            break;
        }
    }
    session.owner.close(key).unwrap();
    while session.owner.collect().reserved_bytes != alone + FRAME_BYTES {
        session.turn();
    }
    assert_eq!(session.owner.accounting().retired_epochs, 1);
    assert_eq!(sources.used(), 1);
    #[cfg(feature = "experimental-resident-transfer")]
    bytes.check_disposals();
    let charged = bytes.used();
    assert_eq!(charged, expected_panel_image());
    let sibling = &session.owner.connections[0].panel_budget.bytes;
    assert!(sibling.reserve(64 * 1024 * 1024 - charged + 1).is_err());
    let rest = sibling.reserve(64 * 1024 * 1024 - charged).unwrap();
    let mut held = session.held.pop().unwrap();
    assert_eq!((held.key, held.leases.len()), (key, 1));
    held.release(0);
    let after = session.owner.collect();
    assert_eq!((after.reserved_bytes, after.retired_epochs), (alone, 0));
    #[cfg(feature = "experimental-resident-transfer")]
    bytes.check_disposals();
    assert_eq!(bytes.used(), 64 * 1024 * 1024 - charged);
    drop(rest);
    assert_eq!(bytes.used(), 0);
    assert_eq!(
        (sources.used(), session.owner.panel_accounts.sources.used()),
        (0, 0)
    );
    while session.accepted(0) < at_death + FRAMES {
        session.turn();
    }
    stop.store(true, Ordering::Relaxed);
    session.finish(0, neighbour);
    session.close();
}

#[cfg(feature = "experimental-native-frame-transaction")]
#[path = "private_panel_frames.rs"]
mod frames;
#[path = "private_panel_peers.rs"]
pub(crate) mod peers;
