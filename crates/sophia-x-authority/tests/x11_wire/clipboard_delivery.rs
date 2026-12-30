//! A joined X-to-X clipboard harness: a real source client, a recipient in
//! another namespace and the frontend's files coordinator between them.
#![cfg_attr(not(feature = "test-clipboard-incr"), allow(dead_code))]
use super::*;
use sophia_portal::execution_fence::PortalExecutionFence;
use sophia_protocol::AuthorityListenerId;
use std::{
    io::{Read, Write},
    num::NonZeroUsize,
    os::unix::net::UnixStream,
    sync::{Arc, mpsc},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// These tests run one at a time so they can count sweep threads, which
/// live in this process with the frontend.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Waits until exactly `count` INCR sweep threads run in this process.
pub(super) fn sweepers(count: usize) {
    let live = || {
        std::fs::read_dir("/proc/self/task")
            .unwrap()
            .filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok())
            .filter(|name| name.starts_with("x-clipboard-inc"))
            .count()
    };
    let start = Instant::now();
    while live() != count {
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "{} sweep threads, not {count}",
            live()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) struct Allow(NamespaceContext, NamespaceContext);
impl XClipboardPortalPolicy for Allow {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        [self.0, self.1].into_iter().find(|n| n.id == id)
    }
    fn allow(&self, _: &PortalRequest) -> bool {
        true
    }
}

pub(super) struct Client {
    pub(super) stream: UnixStream,
    pub(super) order: XByteOrder,
    pub(super) window: u32,
    pub(super) events: Vec<[u8; 32]>,
}

impl Client {
    pub(super) fn connect(path: &std::path::Path, order: XByteOrder) -> Self {
        let mut stream = connect_x_socket(path);
        stream
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        stream
            .write_all(&setup_request(order, 11, 0, b"", b""))
            .unwrap();
        let window = read_setup_resource_id_base(&mut stream, order) + 1;
        stream
            .write_all(&create_window_request(order, window, 0, 0, 100, 60))
            .unwrap();
        // Another client may name the window as soon as this returns.
        sync_x_connection(&mut stream, order, window);
        Self {
            stream,
            order,
            window,
            events: Vec::new(),
        }
    }

    /// The next reply; events and errors on the way are kept.
    pub(super) fn reply(&mut self) -> Vec<u8> {
        loop {
            let record = read_x_record(&mut self.stream);
            if record[0] != 1 {
                self.events.push(record);
                continue;
            }
            let extra = read_u32(self.order, &record[4..8]) as usize * 4;
            let mut reply = record.to_vec();
            reply.resize(32 + extra, 0);
            self.stream.read_exact(&mut reply[32..]).unwrap();
            return reply;
        }
    }

    pub(super) fn event(&mut self, kind: u8) -> [u8; 32] {
        self.event_where(|record| record[0] == kind)
    }

    pub(super) fn event_where(&mut self, wanted: impl Fn(&[u8; 32]) -> bool) -> [u8; 32] {
        if let Some(at) = self.events.iter().position(&wanted) {
            return self.events.remove(at);
        }
        loop {
            let record = read_x_record(&mut self.stream);
            if wanted(&record) {
                return record;
            }
            self.events.push(record);
        }
    }

    /// Waits for the PropertyNotify that announces a new value of `property`.
    pub(super) fn new_value(&mut self, property: u32) {
        let order = self.order;
        self.event_where(|record| {
            record[0] == 28 && read_u32(order, &record[8..12]) == property && record[16] == 0
        });
    }

    pub(super) fn atom(&mut self, name: &str) -> u32 {
        self.stream
            .write_all(&intern_atom_request(self.order, false, name))
            .unwrap();
        read_u32(self.order, &self.reply()[8..12])
    }

    /// (type, format, bytes) of a property on this client's window.
    pub(super) fn get(&mut self, property: u32, delete: bool) -> (u32, u8, Vec<u8>) {
        let request =
            get_property_request(self.order, delete, self.window, property, 0, 0, u32::MAX);
        self.stream.write_all(&request).unwrap();
        let reply = self.reply();
        let length = read_u32(self.order, &reply[16..20]) as usize * usize::from(reply[1] / 8);
        (
            read_u32(self.order, &reply[8..12]),
            reply[1],
            reply[32..32 + length].to_vec(),
        )
    }

    pub(super) fn select_property_changes(&mut self) {
        self.stream
            .write_all(&change_window_event_mask_request(
                self.order,
                self.window,
                1 << 22,
            ))
            .unwrap();
    }

    pub(super) fn new_values(&self, property: u32) -> usize {
        self.events
            .iter()
            .filter(|record| {
                record[0] == 28
                    && read_u32(self.order, &record[8..12]) == property
                    && record[16] == 0
            })
            .count()
    }
}

pub(super) struct Delivery {
    pub(super) _serial: std::sync::MutexGuard<'static, ()>,
    pub(super) fence: PortalExecutionFence,
    pub(super) stop: mpsc::SyncSender<XServerFrontendServiceCommand>,
    pub(super) server: Option<std::thread::JoinHandle<Result<(), X11SetupSocketError>>>,
    pub(super) sink: Option<std::thread::JoinHandle<()>>,
    pub(super) paths: Vec<std::path::PathBuf>,
    pub(super) owner: Client,
    pub(super) selection_owner: (u32, u32),
    pub(super) recipient: Client,
    /// Another client in the recipient's namespace.
    pub(super) other: Client,
    pub(super) selection: u32,
    pub(super) utf8: u32,
    pub(super) time: u32,
    /// Where the source stops sending INCR chunks; None sends them all.
    pub(super) incr_limit: Option<usize>,
}

impl Delivery {
    /// `configure` adds per-test frontend options to the joined config.
    pub(super) fn configured(
        selection_name: &str,
        source_order: XByteOrder,
        order: XByteOrder,
        configure: impl FnOnce(XServerFrontendConfig) -> XServerFrontendConfig,
    ) -> Self {
        let serial_guard = SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        sweepers(0);
        let serial = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("xrcv-{}-{serial}", std::process::id()));
        let target_path = path.with_extension("group");
        let source = NamespaceContext::new(
            NamespaceId::from_raw(880),
            NamespaceProfile::Confined,
            NamespaceCapabilities::NONE.with_publish(NamespacePortalCapability::Clipboard),
        )
        .unwrap();
        let target = NamespaceContext::new(
            NamespaceId::from_raw(881),
            NamespaceProfile::ClassicShared,
            NamespaceCapabilities::NONE.with_request(NamespacePortalCapability::Clipboard),
        )
        .unwrap();
        let fence = PortalExecutionFence::default();
        let config = XServerFrontendConfig::new_with_namespace_context(&path, source)
            .unwrap()
            .with_listener(AuthorityListenerId(7), &target_path, target)
            .unwrap()
            .with_admission_policy(Arc::new(ListenerXAdmissionPolicy::new(source, target)))
            .with_clipboard_portal(XClipboardPortal {
                broker_generation: 1,
                policy: Arc::new(Allow(source, target)),
                fence: fence.clone(),
            });
        let config = configure(config);
        let (transactions, receive) = mpsc::sync_channel(4);
        let (stop, commands) = mpsc::sync_channel(1);
        let server = std::thread::spawn(move || {
            run_x_server_frontend_routed_until_stopped(
                config,
                transactions,
                XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap()),
                commands,
            )
        });
        let sink = std::thread::spawn(move || while receive.recv().is_ok() {});
        wait_for_socket(&path);
        wait_for_socket(&target_path);
        let mut owner = Client::connect(&path, source_order);
        let utf8 = owner.atom("UTF8_STRING");
        let selection = owner.atom(selection_name);
        let owner_window = owner.window;
        owner
            .stream
            .write_all(&set_selection_owner_request(
                owner.order,
                owner_window,
                selection,
                10,
            ))
            .unwrap();
        // The recipient may ask only once the server has seen the owner.
        sync_x_connection(&mut owner.stream, owner.order, owner_window);
        let recipient = Client::connect(&target_path, order);
        let other = Client::connect(&target_path, XByteOrder::LittleEndian);
        Self {
            _serial: serial_guard,
            fence,
            stop,
            server: Some(server),
            sink: Some(sink),
            paths: vec![path, target_path],
            owner,
            selection_owner: (owner_window, 10),
            recipient,
            other,
            selection,
            utf8,
            time: 11,
            incr_limit: None,
        }
    }

    /// Converts `target` into `property` and serves `payload` from the
    /// source as one property. Returns the recipient's notified property.
    pub(super) fn convert(&mut self, target: &str, property: u32, payload: &[u8]) -> u32 {
        let window = self.recipient.window;
        self.convert_into(window, target, property, payload)
    }

    /// As `convert`, with the recipient naming `requestor`, which belongs to
    /// either the recipient or the other client.
    pub(super) fn convert_into(
        &mut self,
        requestor: u32,
        target: &str,
        property: u32,
        payload: &[u8],
    ) -> u32 {
        self.serve(requestor, target, property, payload, None)
    }

    pub(super) fn serve(
        &mut self,
        requestor: u32,
        target: &str,
        property: u32,
        payload: &[u8],
        source_chunk: Option<usize>,
    ) -> u32 {
        let targets = target == "TARGETS";
        let target = self.recipient.atom(target);
        self.time += 1;
        let request = convert_selection_request(
            self.recipient.order,
            requestor,
            self.selection,
            target,
            property,
            self.time,
        );
        self.recipient.stream.write_all(&request).unwrap();
        {
            let event = self.owner.event(30);
            let order = self.owner.order;
            let field = |at: usize| read_u32(order, &event[at..at + 4]);
            let (proxy, proxy_property) = (field(12), field(24));
            assert_eq!(field(20), target);
            let change = |owner: &mut Client, kind, format, bytes: &[u8]| {
                owner
                    .stream
                    .write_all(&change_property_request(
                        order,
                        XPropertyMode::Replace,
                        proxy,
                        proxy_property,
                        kind,
                        format,
                        bytes,
                    ))
                    .unwrap();
            };
            if source_chunk.is_some() {
                let incr = self.owner.atom("INCR");
                self.owner
                    .stream
                    .write_all(&change_window_event_mask_request(order, proxy, 1 << 22))
                    .unwrap();
                // INCR declares a lower bound. Reversing 65,535 exceeds the cap.
                let lower_bound = (payload.len() as u32).saturating_sub(1);
                let header = match order {
                    XByteOrder::LittleEndian => lower_bound.to_le_bytes(),
                    XByteOrder::BigEndian => lower_bound.to_be_bytes(),
                };
                change(&mut self.owner, incr, 32, &header);
            } else if targets {
                change(&mut self.owner, X_ATOM_ATOM, 32, payload);
            } else {
                // Setup and BIG-REQUESTS both advertise 65,535 units, so a larger
                // whole reply is appended, up to the one-property bound.
                let mut pieces = payload.chunks(X_CLIPBOARD_INCR_THRESHOLD_BYTES);
                change(
                    &mut self.owner,
                    target,
                    8,
                    pieces.next().unwrap_or_default(),
                );
                for piece in pieces {
                    self.owner
                        .stream
                        .write_all(&change_property_request(
                            order,
                            XPropertyMode::Append,
                            proxy,
                            proxy_property,
                            target,
                            8,
                            piece,
                        ))
                        .unwrap();
                }
            }
            self.owner
                .stream
                .write_all(&send_selection_notify_request(
                    order,
                    proxy,
                    field(4),
                    field(16),
                    target,
                    proxy_property,
                ))
                .unwrap();
            if let Some(size) = source_chunk {
                let mut sent = 0;
                for chunk in payload.chunks(size).chain([&[][..]]) {
                    self.owner.event_where(|record| {
                        record[0] == 28
                            && record[16] == 1
                            && read_u32(order, &record[4..8]) == proxy
                            && read_u32(order, &record[8..12]) == proxy_property
                    });
                    change(&mut self.owner, target, 8, chunk);
                    sent += chunk.len();
                    // The authority ends a conversion at the chunk that crosses its limit.
                    if self.incr_limit.is_some_and(|limit| sent > limit) {
                        break;
                    }
                }
            }
        }
        let notified = if requestor == self.recipient.window {
            &mut self.recipient
        } else {
            &mut self.other
        };
        let notify = notified.event(31);
        read_u32(notified.order, &notify[20..24])
    }

    /// Runs `f` with the other client in the recipient's place.
    pub(super) fn as_other<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        std::mem::swap(&mut self.recipient, &mut self.other);
        let result = f(self);
        std::mem::swap(&mut self.recipient, &mut self.other);
        result
    }

    /// Reads and deletes the INCR header; returns its declared size.
    pub(super) fn header(&mut self, property: u32) -> u32 {
        let incr = self.recipient.atom("INCR");
        let (kind, format, bytes) = self.recipient.get(property, true);
        assert_eq!((kind, format), (incr, 32), "an INCR header is format 32");
        read_u32(self.recipient.order, &bytes)
    }

    /// Waits for the next chunk to appear, by event when subscribed or by
    /// polling otherwise, then reads and deletes it.
    pub(super) fn chunk(&mut self, property: u32, subscribed: bool) -> Vec<u8> {
        self.typed_chunk(property, subscribed, self.utf8)
    }

    pub(super) fn typed_chunk(&mut self, property: u32, subscribed: bool, target: u32) -> Vec<u8> {
        if subscribed {
            self.recipient.new_value(property);
        }
        let start = Instant::now();
        loop {
            let (kind, format, bytes) = self.recipient.get(property, true);
            if kind != 0 {
                assert_eq!(
                    (kind, format),
                    (target, 8),
                    "chunks carry the requested type"
                );
                return bytes;
            }
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "the next chunk never came"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// No chunk is written after a wait longer than the sweep's retry.
    pub(super) fn no_chunk(&mut self, property: u32) {
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(
            self.recipient.get(property, false).0,
            0,
            "the delivery must not resume"
        );
    }
}

impl Drop for Delivery {
    fn drop(&mut self) {
        let _ = self
            .stop
            .try_send(XServerFrontendServiceCommand::StopAndDisconnect);
        if let Some(server) = self.server.take() {
            let result = server.join();
            if !std::thread::panicking() {
                result.unwrap().unwrap();
            }
        }
        if let Some(sink) = self.sink.take() {
            let _ = sink.join();
        }
        for path in &self.paths {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(super) fn text(len: usize) -> Vec<u8> {
    (0..len).map(|at| b'a' + (at % 26) as u8).collect()
}

pub(super) const BINARY: &str = "application/octet-stream";

impl Delivery {
    pub(super) fn offer(&mut self) -> u32 {
        let property = self.recipient.atom("OFFER");
        let names = ["TARGETS", "text/plain", BINARY, "image/png", "UTF8_STRING"];
        let ids = names.map(|name| self.owner.atom(name));
        let encode = |id: u32| match self.owner.order {
            XByteOrder::LittleEndian => id.to_le_bytes(),
            XByteOrder::BigEndian => id.to_be_bytes(),
        };
        let bytes: Vec<_> = ids.into_iter().flat_map(encode).collect();
        assert_eq!(self.convert("TARGETS", property, &bytes), property);
        let (kind, format, bytes) = self.recipient.get(property, true);
        assert_eq!((kind, format), (X_ATOM_ATOM, 32));
        let got: Vec<_> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| read_u32(self.recipient.order, word))
            .collect();
        assert_eq!(got, ids);
        ids[2]
    }

    pub(super) fn refused(&mut self, target: u32, property: u32) {
        self.time += 1;
        self.recipient
            .stream
            .write_all(&convert_selection_request(
                self.recipient.order,
                self.recipient.window,
                self.selection,
                target,
                property,
                self.time,
            ))
            .unwrap();
        let event = self.recipient.event(31);
        assert_eq!(read_u32(self.recipient.order, &event[20..24]), 0);
        // A round trip exposes any unauthorized SelectionRequest ahead of its reply.
        self.owner.atom("TARGETS");
        assert!(!self.owner.events.iter().any(|e| e[0] == 30));
    }
}

pub(super) fn binary_round_trip(mut d: Delivery, length: usize) {
    let payload: Vec<_> = (0..=255_u8).cycle().take(length).collect();
    let binary = d.offer();
    let property = d.recipient.atom("BINARY");
    d.recipient.select_property_changes();
    assert_eq!(
        d.serve(d.recipient.window, BINARY, property, &payload, Some(10001)),
        property
    );
    assert_eq!(d.header(property) as usize, length);
    for expected in payload.chunks(16384) {
        assert!(d.typed_chunk(property, true, binary) == expected);
    }
    assert!(d.typed_chunk(property, true, binary).is_empty());
    d.refused(binary, property);
}
