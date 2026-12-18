//! ICCCM INCR toward an X recipient through the real files coordinator. The
//! threshold is lowered through test plumbing so the 64 KiB payload reaches
//! it; production keeps one property for every payload under the cap.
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

const THRESHOLD: usize = 1024;

/// These tests run one at a time so they can count sweep threads, which
/// live in this process with the frontend.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Waits until exactly `count` INCR sweep threads run in this process.
fn sweepers(count: usize) {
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
const TEXT_LEN: usize = 40_000;

struct Allow(NamespaceContext, NamespaceContext);
impl XClipboardPortalPolicy for Allow {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        [self.0, self.1].into_iter().find(|n| n.id == id)
    }
    fn allow(&self, _: &PortalRequest) -> bool {
        true
    }
}

struct Client {
    stream: UnixStream,
    order: XByteOrder,
    window: u32,
    events: Vec<[u8; 32]>,
}

impl Client {
    fn connect(path: &std::path::Path, order: XByteOrder) -> Self {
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
        Self {
            stream,
            order,
            window,
            events: Vec::new(),
        }
    }

    /// The next reply; events and errors on the way are kept.
    fn reply(&mut self) -> Vec<u8> {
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

    fn event(&mut self, kind: u8) -> [u8; 32] {
        self.event_where(|record| record[0] == kind)
    }

    fn event_where(&mut self, wanted: impl Fn(&[u8; 32]) -> bool) -> [u8; 32] {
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
    fn new_value(&mut self, property: u32) {
        let order = self.order;
        self.event_where(|record| {
            record[0] == 28 && read_u32(order, &record[8..12]) == property && record[16] == 0
        });
    }

    fn atom(&mut self, name: &str) -> u32 {
        self.stream
            .write_all(&intern_atom_request(self.order, false, name))
            .unwrap();
        read_u32(self.order, &self.reply()[8..12])
    }

    /// (type, format, bytes) of a property on this client's window.
    fn get(&mut self, property: u32, delete: bool) -> (u32, u8, Vec<u8>) {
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

    fn select_property_changes(&mut self) {
        self.stream
            .write_all(&change_window_event_mask_request(
                self.order,
                self.window,
                1 << 22,
            ))
            .unwrap();
    }

    fn new_values(&self, property: u32) -> usize {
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

struct Delivery {
    _serial: std::sync::MutexGuard<'static, ()>,
    fence: PortalExecutionFence,
    stop: mpsc::SyncSender<XServerFrontendServiceCommand>,
    server: Option<std::thread::JoinHandle<Result<(), X11SetupSocketError>>>,
    sink: Option<std::thread::JoinHandle<()>>,
    paths: Vec<std::path::PathBuf>,
    owner: Client,
    selection_owner: (u32, u32),
    recipient: Client,
    /// Another client in the recipient's namespace.
    other: Client,
    selection: u32,
    utf8: u32,
    time: u32,
}

impl Delivery {
    fn new(selection_name: &str, threshold: Option<usize>, order: XByteOrder) -> Self {
        Self::with_orders(selection_name, threshold, XByteOrder::LittleEndian, order)
    }

    fn with_orders(
        selection_name: &str,
        threshold: Option<usize>,
        source_order: XByteOrder,
        order: XByteOrder,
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
        let mut config = XServerFrontendConfig::new_with_namespace_context(&path, source)
            .unwrap()
            .with_listener(AuthorityListenerId(7), &target_path, target)
            .unwrap()
            .with_admission_policy(Arc::new(ListenerXAdmissionPolicy::new(source, target)))
            .with_clipboard_portal(XClipboardPortal {
                broker_generation: 1,
                policy: Arc::new(Allow(source, target)),
                fence: fence.clone(),
            });
        if let Some(threshold) = threshold {
            config = config.with_clipboard_incr_threshold_for_tests(threshold);
        }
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
        }
    }

    /// Converts `target` into `property` and serves `payload` from the
    /// source as one property. Returns the recipient's notified property.
    fn convert(&mut self, target: &str, property: u32, payload: &[u8]) -> u32 {
        let window = self.recipient.window;
        self.convert_into(window, target, property, payload)
    }

    /// As `convert`, with the recipient naming `requestor`, which belongs to
    /// either the recipient or the other client.
    fn convert_into(&mut self, requestor: u32, target: &str, property: u32, payload: &[u8]) -> u32 {
        self.serve(requestor, target, property, payload, None)
    }

    fn serve(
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
                change(&mut self.owner, target, 8, payload);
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
                for chunk in payload.chunks(size).chain([&[][..]]) {
                    self.owner.event_where(|record| {
                        record[0] == 28
                            && record[16] == 1
                            && read_u32(order, &record[4..8]) == proxy
                            && read_u32(order, &record[8..12]) == proxy_property
                    });
                    change(&mut self.owner, target, 8, chunk);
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
    fn as_other<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        std::mem::swap(&mut self.recipient, &mut self.other);
        let result = f(self);
        std::mem::swap(&mut self.recipient, &mut self.other);
        result
    }

    /// Sixteen unread headers on the recipient's window fill the table.
    fn fill(&mut self, prefix: &str) {
        for slot in 0..16 {
            let property = self.recipient.atom(&format!("{prefix}_{slot}"));
            assert_eq!(
                self.convert("UTF8_STRING", property, &text(TEXT_LEN)),
                property
            );
        }
        let full = self.recipient.atom(&format!("{prefix}_FULL"));
        assert_eq!(
            self.convert("UTF8_STRING", full, &text(TEXT_LEN)),
            0,
            "a seventeenth is refused"
        );
    }

    /// Reads and deletes the INCR header; returns its declared size.
    fn header(&mut self, property: u32) -> u32 {
        let incr = self.recipient.atom("INCR");
        let (kind, format, bytes) = self.recipient.get(property, true);
        assert_eq!((kind, format), (incr, 32), "an INCR header is format 32");
        read_u32(self.recipient.order, &bytes)
    }

    /// Waits for the next chunk to appear, by event when subscribed or by
    /// polling otherwise, then reads and deletes it.
    fn chunk(&mut self, property: u32, subscribed: bool) -> Vec<u8> {
        self.typed_chunk(property, subscribed, self.utf8)
    }

    fn typed_chunk(&mut self, property: u32, subscribed: bool, target: u32) -> Vec<u8> {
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
    fn no_chunk(&mut self, property: u32) {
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

fn text(len: usize) -> Vec<u8> {
    (0..len).map(|at| b'a' + (at % 26) as u8).collect()
}

#[test]
fn recipient_incr_assembles_text_for_both_selections_and_byte_orders() {
    for (selection, order) in [
        ("CLIPBOARD", XByteOrder::LittleEndian),
        ("PRIMARY", XByteOrder::BigEndian),
    ] {
        let mut delivery = Delivery::new(selection, Some(THRESHOLD), order);
        delivery.recipient.select_property_changes();
        let property = delivery.recipient.atom("RECIPIENT_INCR");
        let payload = text(TEXT_LEN);
        assert_eq!(
            delivery.convert("UTF8_STRING", property, &payload),
            property
        );
        assert_eq!(
            delivery.header(property),
            TEXT_LEN as u32,
            "the size is in the recipient's order"
        );
        let mut received = Vec::new();
        let mut sizes = Vec::new();
        loop {
            let chunk = delivery.chunk(property, true);
            sizes.push(chunk.len());
            if chunk.is_empty() {
                break;
            }
            received.extend_from_slice(&chunk);
        }
        assert_eq!(sizes, [16_384, 16_384, 7_232, 0]);
        assert_eq!(received, payload);
        delivery.no_chunk(property);
        assert_eq!(
            delivery.recipient.new_values(property),
            0,
            "nothing follows the end"
        );
    }
}

#[test]
fn both_incr_ends_preserve_the_full_text_at_the_v1_limit() {
    use XByteOrder::{BigEndian, LittleEndian};
    let mut payload = text(65_536);
    // Different boundaries split UTF-8 on each leg. Embedded zeros are data.
    for boundary in [10_001, 16_384] {
        payload[boundary - 1..boundary + 2].copy_from_slice("é\0".as_bytes());
    }
    for selection in ["CLIPBOARD", "PRIMARY"] {
        for (source, target) in [(LittleEndian, BigEndian), (BigEndian, LittleEndian)] {
            let mut d = Delivery::with_orders(selection, Some(THRESHOLD), source, target);
            d.recipient.select_property_changes();
            let property = d.recipient.atom("BOTH_INCR");
            assert_eq!(
                d.serve(
                    d.recipient.window,
                    "UTF8_STRING",
                    property,
                    &payload,
                    Some(10_001)
                ),
                property
            );
            assert_eq!(d.header(property), payload.len() as u32);
            for expected in payload.chunks(16_384) {
                let received = d.chunk(property, true);
                assert_eq!(received.len(), expected.len());
                assert!(received == expected, "chunk content changed");
            }
            assert!(d.chunk(property, true).is_empty());
        }
    }
}

#[test]
fn malformed_final_source_chunk_leaves_the_previous_property_intact() {
    for selection in ["CLIPBOARD", "PRIMARY"] {
        let mut d = Delivery::new(selection, Some(THRESHOLD), XByteOrder::BigEndian);
        let property = d.recipient.atom("RETAINED");
        assert_eq!(d.convert("UTF8_STRING", property, b"keep"), property);
        let mut invalid = text(THRESHOLD + 1);
        invalid[THRESHOLD] = 0xff;
        assert_eq!(
            d.serve(
                d.recipient.window,
                "UTF8_STRING",
                property,
                &invalid,
                Some(THRESHOLD)
            ),
            0
        );
        assert_eq!(
            d.recipient.get(property, false),
            (d.utf8, 8, b"keep".to_vec())
        );
    }
}

const BINARY: &str = "application/octet-stream";

impl Delivery {
    fn offer(&mut self) -> u32 {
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
            .chunks_exact(4)
            .map(|word| read_u32(self.recipient.order, word))
            .collect();
        assert_eq!(got, ids);
        ids[2]
    }

    fn refused(&mut self, target: u32, property: u32) {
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

#[test]
fn mime_second_choice_survives_both_incr_ends_and_mixed_orders() {
    use XByteOrder::{BigEndian, LittleEndian};
    let payload: Vec<_> = (0..=255_u8).cycle().take(65536).collect();
    for selection in ["CLIPBOARD", "PRIMARY"] {
        for (source, target) in [(LittleEndian, BigEndian), (BigEndian, LittleEndian)] {
            let mut d = Delivery::with_orders(selection, Some(THRESHOLD), source, target);
            let binary = d.offer();
            let property = d.recipient.atom("BINARY");
            d.recipient.select_property_changes();
            assert_eq!(
                d.serve(d.recipient.window, BINARY, property, &payload, Some(10001)),
                property
            );
            assert_eq!(d.header(property), 65536);
            for expected in payload.chunks(16384) {
                assert!(d.typed_chunk(property, true, binary) == expected);
            }
            assert!(d.typed_chunk(property, true, binary).is_empty());
            d.refused(binary, property);
        }
    }
}

#[test]
fn mime_choice_requires_the_current_offer_and_recipient() {
    let mut d = Delivery::new("CLIPBOARD", None, XByteOrder::BigEndian);
    let binary = d.owner.atom(BINARY);
    let property = d.recipient.atom("BINARY");
    d.refused(binary, property);
    d.offer();
    let missing = d.owner.atom("image/jpeg");
    d.refused(missing, property);
    d.as_other(|d| d.refused(binary, property));
    // Even naming the right window cannot spend a different client's offer.
    d.time += 1;
    d.other
        .stream
        .write_all(&convert_selection_request(
            d.other.order,
            d.recipient.window,
            d.selection,
            binary,
            property,
            d.time,
        ))
        .unwrap();
    let refused = d.recipient.event(31);
    assert_eq!(read_u32(d.recipient.order, &refused[20..24]), 0);
    assert_eq!(d.convert(BINARY, property, &[0, 255, 0]), property);
    d.refused(binary, property);
    assert_eq!(
        d.recipient.get(property, false),
        (binary, 8, vec![0, 255, 0])
    );
    d.offer();
    d.fence.block();
    d.fence.unblock();
    d.refused(binary, property);
    d.offer();
    d.time += 1;
    d.owner
        .stream
        .write_all(&set_selection_owner_request(
            d.owner.order,
            d.owner.window,
            d.selection,
            d.time,
        ))
        .unwrap();
    d.owner.atom("TARGETS");
    d.refused(binary, property);
    assert_eq!(
        d.recipient.get(property, false),
        (binary, 8, vec![0, 255, 0])
    );
}

#[test]
fn mime_offer_is_bounded_and_a_bad_refresh_cannot_leave_an_old_choice() {
    let mut d = Delivery::new("PRIMARY", None, XByteOrder::LittleEndian);
    let property = d.recipient.atom("OFFER");
    let binary = d.offer();
    let mut types = vec![binary];
    types.extend((0..15).map(|i| d.owner.atom(&format!("application/type{i}"))));
    let mut bytes: Vec<_> = types.into_iter().flat_map(u32::to_le_bytes).collect();
    assert_eq!(d.convert("TARGETS", property, &bytes), property);
    let previous = d.recipient.get(property, false);
    assert_eq!(previous.2.len(), 17 * 4);
    bytes.extend_from_slice(&d.owner.atom("image/png").to_le_bytes());
    assert_eq!(d.convert("TARGETS", property, &bytes), 0);
    d.refused(binary, property);
    assert_eq!(d.recipient.get(property, false), previous);
    assert_eq!(d.convert("TARGETS", property, &u32::MAX.to_le_bytes()), 0);
    assert_eq!(d.recipient.get(property, false), previous);
}

#[test]
fn full_offer_table_releases_stale_entries_after_a_lock_cycle() {
    let mut d = Delivery::new("PRIMARY", None, XByteOrder::LittleEndian);
    let property = d.recipient.atom("OFFER");
    let bytes = d.owner.atom(BINARY).to_le_bytes();
    let main = d.recipient.window;
    for i in 1..=64 {
        d.recipient.window = main + i;
        d.recipient
            .stream
            .write_all(&create_window_request(
                d.recipient.order,
                d.recipient.window,
                0,
                0,
                10,
                10,
            ))
            .unwrap();
        assert_eq!(d.convert("TARGETS", property, &bytes), property);
    }
    d.recipient.window = main;
    assert_eq!(d.convert("TARGETS", property, &bytes), 0);
    d.fence.block();
    d.fence.unblock();
    assert_eq!(d.convert("TARGETS", property, &bytes), property);
    assert_eq!(d.convert(BINARY, property, &[0xff]), property);
}

#[test]
fn ordinary_replies_stay_one_property() {
    // Under the lowered threshold, a small reply and TARGETS stay whole.
    let mut delivery = Delivery::new("CLIPBOARD", Some(THRESHOLD), XByteOrder::LittleEndian);
    let property = delivery.recipient.atom("SMALL_REPLY");
    delivery.convert("UTF8_STRING", property, &text(THRESHOLD));
    let utf8 = delivery.utf8;
    assert_eq!(
        delivery.recipient.get(property, true),
        (utf8, 8, text(THRESHOLD))
    );
    delivery.convert("TARGETS", property, b"");
    let (kind, format, _) = delivery.recipient.get(property, true);
    assert_eq!((kind, format), (4, 32), "TARGETS is one ATOM list");
    drop(delivery);

    // Production keeps v1: the largest payload under the cap is one property.
    let mut delivery = Delivery::new("CLIPBOARD", None, XByteOrder::LittleEndian);
    let property = delivery.recipient.atom("PRODUCTION_REPLY");
    let payload = text(65_536);
    delivery.convert("UTF8_STRING", property, &payload);
    let utf8 = delivery.utf8;
    assert_eq!(delivery.recipient.get(property, true), (utf8, 8, payload));
    delivery.no_chunk(property);
}

#[test]
fn recipient_incr_advances_without_a_property_change_selection() {
    let mut delivery = Delivery::new("CLIPBOARD", Some(THRESHOLD), XByteOrder::LittleEndian);
    let property = delivery.recipient.atom("UNSUBSCRIBED");
    let payload = text(TEXT_LEN);
    delivery.convert("UTF8_STRING", property, &payload);
    delivery.header(property);
    let mut received = Vec::new();
    loop {
        let chunk = delivery.chunk(property, false);
        if chunk.is_empty() {
            break;
        }
        received.extend_from_slice(&chunk);
    }
    assert_eq!(received, payload);
    assert_eq!(
        delivery.recipient.new_values(property),
        0,
        "no notice reaches an unsubscribed client"
    );
}

#[test]
fn a_replaced_or_foreign_deleted_property_never_resumes() {
    let mut delivery = Delivery::new("CLIPBOARD", Some(THRESHOLD), XByteOrder::LittleEndian);
    delivery.recipient.select_property_changes();
    let property = delivery.recipient.atom("REPLACED");
    let order = delivery.recipient.order;
    let window = delivery.recipient.window;

    // The recipient rewrites the property, then deletes its own value.
    delivery.convert("UTF8_STRING", property, &text(TEXT_LEN));
    let utf8 = delivery.utf8;
    delivery
        .recipient
        .stream
        .write_all(&change_property_request(
            order,
            XPropertyMode::Replace,
            window,
            property,
            utf8,
            8,
            b"mine",
        ))
        .unwrap();
    delivery.recipient.get(property, true);
    delivery.no_chunk(property);

    // A new conversion to the same property replaces the delivery.
    delivery.convert("UTF8_STRING", property, &text(TEXT_LEN));
    delivery.convert("UTF8_STRING", property, b"small");
    assert_eq!(
        delivery.recipient.get(property, true),
        (utf8, 8, b"small".to_vec())
    );
    delivery.no_chunk(property);

    // Another client in the namespace deletes the header.
    delivery.convert("UTF8_STRING", property, &text(TEXT_LEN));
    let request = delete_property_request(XByteOrder::LittleEndian, window, property);
    delivery.other.stream.write_all(&request).unwrap();
    delivery.other.atom("SYNC");
    delivery.no_chunk(property);

    // Each control above still leaves a fresh delivery working.
    let payload = text(TEXT_LEN);
    delivery.convert("UTF8_STRING", property, &payload);
    delivery.header(property);
    assert_eq!(delivery.chunk(property, true), payload[..16_384]);
}

#[test]
fn lock_deadline_and_owner_change_stop_a_delivery_between_chunks() {
    for stop in ["lock", "deadline", "owner"] {
        let mut delivery = Delivery::new("CLIPBOARD", Some(THRESHOLD), XByteOrder::LittleEndian);
        delivery.recipient.select_property_changes();
        let property = delivery.recipient.atom("STOPPED");
        delivery.convert("UTF8_STRING", property, &text(TEXT_LEN));
        delivery.header(property);
        // Read the first chunk but keep it, so its delete comes after the stop.
        delivery.recipient.new_value(property);
        assert_eq!(
            delivery.recipient.get(property, false).2.len(),
            16_384,
            "{stop}: first chunk"
        );
        match stop {
            "lock" => {
                delivery.fence.block();
                delivery.fence.unblock();
            }
            "deadline" => std::thread::sleep(Duration::from_millis(2_100)),
            _ => {
                let (window, time) = delivery.selection_owner;
                let selection = delivery.selection;
                delivery
                    .owner
                    .stream
                    .write_all(&set_selection_owner_request(
                        XByteOrder::LittleEndian,
                        window,
                        selection,
                        time + 40,
                    ))
                    .unwrap();
                delivery.owner.atom("SYNC");
            }
        }
        delivery.recipient.get(property, true);
        delivery.no_chunk(property);
        assert_eq!(
            delivery.recipient.new_values(property),
            0,
            "{stop}: no further chunk"
        );
    }
}

#[test]
fn abandoned_deliveries_are_swept_without_client_activity() {
    let mut delivery = Delivery::new("CLIPBOARD", Some(THRESHOLD), XByteOrder::LittleEndian);
    delivery.fill("ABANDONED");
    sweepers(1);
    // No client acts while every lease lapses.
    std::thread::sleep(Duration::from_millis(2_400));
    sweepers(0);
    let freed = delivery.recipient.atom("FREED");
    assert_eq!(
        delivery.convert("UTF8_STRING", freed, &text(TEXT_LEN)),
        freed
    );
    assert_eq!(delivery.header(freed), TEXT_LEN as u32);
    sweepers(1);
}

#[test]
fn incr_into_a_window_the_requester_does_not_own_is_refused() {
    // The recipient names the other client's window: INCR would be needed,
    // and no single oversized property is written there instead.
    let mut delivery = Delivery::new("CLIPBOARD", Some(THRESHOLD), XByteOrder::LittleEndian);
    let property = delivery.recipient.atom("BORROWED_WINDOW");
    let window = delivery.other.window;
    assert_eq!(
        delivery.convert_into(window, "UTF8_STRING", property, &text(TEXT_LEN)),
        0
    );
    assert_eq!(
        delivery.other.get(property, false).0,
        0,
        "nothing is written there"
    );
    // Control: a payload one property can carry still goes there.
    let utf8 = delivery.utf8;
    assert_eq!(
        delivery.convert_into(window, "UTF8_STRING", property, &text(THRESHOLD)),
        property
    );
    assert_eq!(
        delivery.other.get(property, true),
        (utf8, 8, text(THRESHOLD))
    );
    // Control: the same payload to the requester's own window uses INCR.
    assert_eq!(
        delivery.convert("UTF8_STRING", property, &text(TEXT_LEN)),
        property
    );
    assert_eq!(delivery.header(property), TEXT_LEN as u32);
}

#[test]
fn deliveries_retire_with_their_window_or_client() {
    // A destroyed window frees its deliveries at once.
    let mut delivery = Delivery::new("CLIPBOARD", Some(THRESHOLD), XByteOrder::LittleEndian);
    let (main, spare) = (delivery.recipient.window, delivery.recipient.window + 1);
    delivery
        .recipient
        .stream
        .write_all(&create_window_request(
            XByteOrder::LittleEndian,
            spare,
            0,
            0,
            10,
            10,
        ))
        .unwrap();
    delivery.recipient.window = spare;
    delivery.fill("DESTROYED");
    let mut destroy = vec![4, 0, 2, 0];
    destroy.extend_from_slice(&spare.to_le_bytes());
    delivery.recipient.stream.write_all(&destroy).unwrap();
    delivery.recipient.window = main;
    let property = delivery.recipient.atom("AFTER_DESTROY");
    assert_eq!(
        delivery.convert("UTF8_STRING", property, &text(TEXT_LEN)),
        property
    );
    assert_eq!(delivery.header(property), TEXT_LEN as u32);
    drop(delivery);

    // A departed client frees its deliveries well before their deadline.
    let mut delivery = Delivery::new("CLIPBOARD", Some(THRESHOLD), XByteOrder::LittleEndian);
    delivery.as_other(|delivery| delivery.fill("DEPARTED"));
    delivery
        .other
        .stream
        .shutdown(std::net::Shutdown::Both)
        .unwrap();
    let start = Instant::now();
    let property = delivery.recipient.atom("AFTER_DEPARTURE");
    while delivery.convert("UTF8_STRING", property, &text(TEXT_LEN)) != property {
        assert!(
            start.elapsed() < Duration::from_millis(1_000),
            "the departed client's deliveries stayed"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(delivery.header(property), TEXT_LEN as u32);
}
