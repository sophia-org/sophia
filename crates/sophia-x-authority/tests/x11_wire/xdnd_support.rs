// Harness for xdnd_copy.rs: real X clients in separate namespaces, a
// Session-style exact-point hit test and physical-origin routed input.
const LE: XByteOrder = XByteOrder::LittleEndian;
const ROOT: u32 = X_SETUP_DEFAULT_ROOT;
const S: u64 = 880;
const R: u64 = 881;
const R2: u64 = 882;
const F: u64 = 883;
const S2: u64 = 884;
const BAD_WINDOW: u8 = 3;

fn context(id: u64) -> NamespaceContext {
    let none = NamespaceCapabilities::NONE;
    let dnd = NamespacePortalCapability::DragAndDrop;
    let capabilities = match id {
        S | S2 => none.with_publish(dnd),
        R | R2 => none.with_request(dnd),
        _ => none,
    };
    NamespaceContext::new(
        NamespaceId::from_raw(id),
        NamespaceProfile::Confined,
        capabilities,
    )
    .unwrap()
}

struct Policy {
    allow: AtomicBool,
}
impl XClipboardPortalPolicy for Policy {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        [S, R, R2, F, S2].contains(&id.raw()).then(|| context(id.raw()))
    }
    fn allow(&self, request: &PortalRequest) -> bool {
        let t = &request.transfer;
        self.allow.load(Ordering::SeqCst)
            && t.kind == PortalTransferKind::DragAndDrop
            && [S, S2].contains(&t.source_namespace.raw())
            && [R, R2].contains(&t.target_namespace.raw())
    }
}

/// Session publishes a hit only for the exact last pointer point.
#[derive(Default)]
struct Hits(Mutex<BTreeMap<(i16, i16), SurfaceId>>);
impl XServerFrontendDragTargets for Hits {
    fn presented_surface_at(&self, x: i16, y: i16) -> Option<SurfaceId> {
        self.0.lock().unwrap().get(&(x, y)).copied()
    }
}

struct Fixture {
    path: std::path::PathBuf,
    input: XAuthorityRoutedInputSender,
    deliveries: mpsc::Receiver<AuthorityClientInputDelivery>,
    transactions: mpsc::Receiver<AuthorityObservedTransactionBatch>,
    stop: mpsc::SyncSender<XServerFrontendServiceCommand>,
    server: Option<std::thread::JoinHandle<()>>,
    hits: Arc<Hits>,
    policy: Arc<Policy>,
    fence: PortalExecutionFence,
    serial: u64,
    lease_release: mpsc::SyncSender<AuthorityRouteLeaseRelease>,
    leases: mpsc::Receiver<AuthorityRouteLeaseUpdate>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self
            .stop
            .try_send(XServerFrontendServiceCommand::StopAndDisconnect);
        if let Some(server) = self.server.take() {
            let joined = server.join();
            if !std::thread::panicking() {
                joined.unwrap();
            }
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

struct Client {
    order: XByteOrder,
    stream: UnixStream,
    next: u32,
    events: Vec<Vec<u8>>,
}

#[derive(Debug, PartialEq)]
struct Message {
    window: u32,
    message_type: u32,
    data: [u32; 5],
}

fn pack(x: i16, y: i16) -> u32 {
    (u32::from(x as u16) << 16) | u32::from(y as u16)
}

impl Fixture {
    fn new(idle: Duration, admitted: &[u64], clipboard_v2: bool) -> Self {
        let path = std::env::temp_dir().join(format!(
            "xdnd-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (tx, transactions) = mpsc::sync_channel(256);
        let (ack, _acks) = mpsc::sync_channel(8);
        let (delivery, deliveries) = mpsc::channel();
        let (lease_tx, leases) = mpsc::sync_channel(128);
        let broker = XServerFrontendRouteBroker::with_route_capacities_xkb_and_lease_updates(
            XServerFrontendRouteCapacities::uniform(NonZeroUsize::new(16).unwrap()),
            ack,
            delivery,
            lease_tx,
            XkbRmlvoConfig::default(),
        )
        .unwrap();
        let input = broker.routed_input_sender();
        let lease_release = broker.route_lease_release_sender();
        let hits = Arc::new(Hits::default());
        let policy = Arc::new(Policy {
            allow: AtomicBool::new(true),
        });
        let fence = PortalExecutionFence::default();
        let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(S))
            .unwrap()
            .with_private_present_request()
            .with_max_concurrent_clients(NonZeroUsize::new(10).unwrap())
            .with_admission_policy(Arc::new(SequencedXAdmissionPolicy {
                namespaces: admitted.iter().map(|id| context(*id)).collect(),
                next_client: AtomicU64::new(0),
                revoked: Mutex::new(Vec::new()),
            }))
            .with_clipboard_portal(XClipboardPortal {
                policy: policy.clone(),
                fence: fence.clone(),
                broker_generation: 1,
            })
            .with_clipboard_streaming_trial(clipboard_v2)
            .with_drag_targets(hits.clone())
            .with_drag_idle_for_tests(idle);
        let (stop, stopped) = mpsc::sync_channel(1);
        let server = std::thread::spawn(move || {
            run_x_server_frontend_routed_until_stopped(config, tx, broker, stopped).unwrap()
        });
        wait_for_socket(&path);
        Self {
            path,
            input,
            deliveries,
            transactions,
            stop,
            server: Some(server),
            hits,
            policy,
            fence,
            serial: 0,
            lease_release,
            leases,
        }
    }

    fn connect(&self) -> Client {
        self.connect_in(LE)
    }

    /// A client of the next admitted namespace, speaking `order`.
    fn connect_in(&self, order: XByteOrder) -> Client {
        let mut stream = connect_x_socket(&self.path);
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        stream
            .write_all(&setup_request(order, 11, 0, b"", b""))
            .unwrap();
        let next = read_setup_resource_id_base(&mut stream, order) + 1;
        Client {
            order,
            stream,
            next,
            events: Vec::new(),
        }
    }

    /// A mapped top-level and the surface Session would present it as.
    fn window(&mut self, client: &mut Client, x: i16) -> (u32, SurfaceId) {
        let window = client.window(x);
        while self.transactions.try_recv().is_ok() {}
        client.send(&sophia_present_pixmap_request(
            client.order,
            window,
            window + 0x1000,
            (0, 0, 16, 16),
            1,
            1,
        ));
        client.barrier();
        loop {
            let batch = self
                .transactions
                .recv_timeout(Duration::from_secs(2))
                .unwrap();
            if let Some(transaction) = batch.transactions.first() {
                return (window, transaction.surface);
            }
        }
    }

    fn button(&mut self, surface: SurfaceId, pressed: bool, origin: AuthorityRoutedInputOrigin) {
        self.serial += 1;
        let id = AuthorityInputDeliveryId::from_raw(self.serial);
        let at = Point { x: 10.0, y: 10.0 };
        self.input
            .send(AuthorityRoutedInput {
                request: RoutedInputRequest {
                    serial: self.serial,
                    seat: SeatId::from_raw(1),
                    device: DeviceId::from_raw(1),
                    time_msec: self.serial,
                    target_surface: surface,
                    global_position: at,
                    local_position: at,
                    kind: InputEventKind::PointerButton {
                        button: 0x110,
                        pressed,
                    },
                },
                route_lease: None,
                delivery: Some(id),
                mode: AuthorityRoutedInputMode::Deliver,
                origin,
                seat_layout: None,
            })
            .unwrap();
        while self
            .deliveries
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .delivery
            != id
        {}
    }

    fn hit(&self, point: (i16, i16), surface: Option<SurfaceId>) {
        let mut hits = self.hits.0.lock().unwrap();
        match surface {
            Some(surface) => hits.insert(point, surface),
            None => hits.remove(&point),
        };
    }
}

impl Client {
    fn send(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).unwrap();
    }

    fn record(&mut self) -> Vec<u8> {
        let mut record = read_x_record(&mut self.stream).to_vec();
        if record[0] == 1 || record[0] == 35 {
            let len = read_u32(self.order, &record[4..8]) as usize * 4;
            record.resize(32 + len, 0);
            self.stream.read_exact(&mut record[32..]).unwrap();
        }
        record
    }

    /// The next reply or error; events met on the way are kept.
    fn reply(&mut self) -> Vec<u8> {
        loop {
            let record = self.record();
            if record[0] <= 1 {
                return record;
            }
            self.events.push(record);
        }
    }

    fn barrier(&mut self) {
        let mut request = vec![43, 0];
        push_u16(&mut request, self.order, 1);
        self.send(&request);
        assert_eq!(self.reply()[0], 1);
    }

    fn atom(&mut self, name: &str) -> u32 {
        self.send(&intern_atom_request(self.order, false, name));
        read_u32(self.order, &self.reply()[8..12])
    }

    fn window(&mut self, x: i16) -> u32 {
        let window = self.next;
        self.next += 1;
        self.send(&create_window_request_with_parent(
            self.order, window, ROOT, x, 0, 100, 100,
        ));
        self.send(&map_window_request(self.order, window));
        self.barrier();
        window
    }

    fn set_words(&mut self, window: u32, property: u32, kind: u32, words: &[u32]) {
        let order = self.order;
        let bytes: Vec<u8> = words
            .iter()
            .flat_map(|w| match order {
                XByteOrder::LittleEndian => w.to_le_bytes(),
                XByteOrder::BigEndian => w.to_be_bytes(),
            })
            .collect();
        self.send(&change_property_request(
            self.order,
            XPropertyMode::Replace,
            window,
            property,
            kind,
            32,
            &bytes,
        ));
    }

    /// The property's 32-bit words, or the X error code.
    fn words(&mut self, window: u32, property: u32) -> Result<Vec<u32>, u8> {
        self.send(&get_property_request(
            self.order, false, window, property, 0, 0, 1024,
        ));
        let reply = self.reply();
        if reply[0] == 0 {
            return Err(reply[1]);
        }
        Ok(reply[32..]
            .as_chunks::<4>().0.iter()
            .map(|w| read_u32(self.order, w))
            .collect())
    }

    fn bytes(&mut self, window: u32, property: u32) -> Vec<u8> {
        self.send(&get_property_request(
            self.order, false, window, property, 0, 0, 100_000,
        ));
        let reply = self.reply();
        let len = read_u32(self.order, &reply[16..20]) as usize;
        reply[32..32 + len].to_vec()
    }

    /// SendEvent of a format-32 ClientMessage, as Xdnd sends every message.
    fn message(&mut self, destination: u32, window: u32, message_type: u32, data: [u32; 5]) {
        let mut out = vec![25, 0];
        push_u16(&mut out, self.order, 11);
        push_u32(&mut out, self.order, destination);
        push_u32(&mut out, self.order, 0);
        out.extend_from_slice(&[33, 32]);
        push_u16(&mut out, self.order, 0);
        push_u32(&mut out, self.order, window);
        push_u32(&mut out, self.order, message_type);
        for word in data {
            push_u32(&mut out, self.order, word);
        }
        self.send(&out);
    }

    /// A message the client may not send: its X error code.
    fn refused(&mut self, destination: u32, message_type: u32, data: [u32; 5]) -> u8 {
        self.message(destination, destination, message_type, data);
        let reply = self.reply();
        assert_eq!(reply[0], 0, "a forged Xdnd message must be refused");
        reply[1]
    }

    fn take_event(&mut self, kind: u8) -> Option<Vec<u8>> {
        let index = self
            .events
            .iter()
            .position(|event| event[0] & 0x7f == kind)?;
        Some(self.events.remove(index))
    }

    fn event(&mut self, kind: u8) -> Vec<u8> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(event) = self.take_event(kind) {
                return event;
            }
            assert!(Instant::now() < deadline, "no event {kind}");
            let record = self.record();
            self.events.push(record);
        }
    }

    fn xdnd(&mut self) -> Message {
        let event = self.event(33);
        assert_ne!(event[0] & 0x80, 0, "Xdnd messages arrive marked sent");
        let word = |at: usize| read_u32(self.order, &event[at..at + 4]);
        Message {
            window: word(4),
            message_type: word(8),
            data: [word(12), word(16), word(20), word(24), word(28)],
        }
    }

    /// Nothing from Xdnd reaches this client.
    fn quiet(&mut self) {
        std::thread::sleep(Duration::from_millis(150));
        self.barrier();
        assert_eq!(self.take_event(33), None, "an Xdnd message leaked");
    }

    fn convert(&mut self, requestor: u32, selection: u32, target: u32, property: u32) -> u32 {
        self.send(&convert_selection_request(
            self.order, requestor, selection, target, property, 0,
        ));
        let notify = self.event(31);
        read_u32(self.order, &notify[20..24])
    }
}

#[derive(Clone, Copy)]
struct Atoms {
    selection: u32,
    aware: u32,
    proxy: u32,
    type_list: u32,
    enter: u32,
    position: u32,
    status: u32,
    leave: u32,
    drop: u32,
    finished: u32,
    copy: u32,
    move_: u32,
    uri: u32,
    plain: u32,
    png: u32,
    html: u32,
    json: u32,
    prop: u32,
}

impl Atoms {
    fn intern(client: &mut Client) -> Self {
        let mut a = |name| client.atom(name);
        Self {
            selection: a("XdndSelection"),
            aware: a("XdndAware"),
            proxy: a("XdndProxy"),
            type_list: a("XdndTypeList"),
            enter: a("XdndEnter"),
            position: a("XdndPosition"),
            status: a("XdndStatus"),
            leave: a("XdndLeave"),
            drop: a("XdndDrop"),
            finished: a("XdndFinished"),
            copy: a("XdndActionCopy"),
            move_: a("XdndActionMove"),
            uri: a("text/uri-list"),
            plain: a("text/plain;charset=utf-8"),
            png: a("image/png"),
            html: a("text/html"),
            json: a("application/json"),
            prop: a("T361_DROP"),
        }
    }
}

/// A source with a five-type offer and a target per namespace.
struct Scene {
    f: Fixture,
    a: Atoms,
    src: Client,
    w: u32,
    sw: SurfaceId,
    pt: u32,
    dst: Client,
    t1: u32,
    s1: SurfaceId,
    dst2: Client,
    t2: u32,
    s2: SurfaceId,
    foreign: Client,
    tf: u32,
    sf: SurfaceId,
    src2: Client,
}

impl Scene {
    fn new(idle: Duration) -> Self {
        Self::with_clipboard(idle, false)
    }

    fn with_clipboard(idle: Duration, clipboard_v2: bool) -> Self {
        // Clients a test connects itself are admitted, in order, to R, S2, R.
        let mut f = Fixture::new(idle, &[S, R, R2, F, S, R, S2, R], clipboard_v2);
        let mut src = f.connect();
        let mut dst = f.connect();
        let mut dst2 = f.connect();
        let mut foreign = f.connect();
        let src2 = f.connect();
        let a = Atoms::intern(&mut src);
        let (w, sw) = f.window(&mut src, 0);
        let (t1, s1) = f.window(&mut dst, 300);
        let (t2, s2) = f.window(&mut dst2, 500);
        let (tf, sf) = f.window(&mut foreign, 700);
        for (client, window) in [(&mut dst, t1), (&mut dst2, t2), (&mut foreign, tf)] {
            client.set_words(window, a.aware, X_ATOM_ATOM, &[5]);
            client.barrier();
        }
        src.set_words(
            w,
            a.type_list,
            X_ATOM_ATOM,
            &[a.uri, a.plain, a.png, a.html, a.json],
        );
        src.send(&set_selection_owner_request(LE, w, a.selection, 1));
        let pt = src.words(ROOT, a.proxy).unwrap()[0];
        f.hit((310, 10), Some(s1));
        f.hit((510, 10), Some(s2));
        f.hit((710, 10), Some(sf));
        Self {
            f,
            a,
            src,
            w,
            sw,
            pt,
            dst,
            t1,
            s1,
            dst2,
            t2,
            s2,
            foreign,
            tf,
            sf,
            src2,
        }
    }

    fn enter(&mut self) {
        let (a, w, pt) = (self.a, self.w, self.pt);
        self.src
            .message(pt, ROOT, a.enter, [w, (5 << 24) | 1, a.uri, a.plain, a.png]);
        self.src.barrier();
    }

    fn position(&mut self, x: i16, time: u32, action: u32) {
        let (a, w, pt) = (self.a, self.w, self.pt);
        self.src
            .message(pt, ROOT, a.position, [w, 0, pack(x, 10), time, action]);
        self.src.barrier();
    }

    fn drop_at(&mut self, time: u32) {
        let (a, w, pt) = (self.a, self.w, self.pt);
        self.src.message(pt, ROOT, a.drop, [w, 0, time, 0, 0]);
        self.src.barrier();
    }

    /// The target's Enter and Position for the exact point; its Ps.
    fn entered(client: &mut Client, a: Atoms, window: u32, x: i16, time: u32) -> u32 {
        let enter = client.xdnd();
        assert_eq!((enter.window, enter.message_type), (window, a.enter));
        assert_eq!(
            enter.data[1],
            (5 << 24) | 1,
            "more than three types go by XdndTypeList"
        );
        assert_eq!(
            &enter.data[2..],
            &[a.plain, a.png, a.html],
            "file lists never cross"
        );
        let ps = enter.data[0];
        assert_eq!(
            client.xdnd(),
            Message {
                window,
                message_type: a.position,
                data: [ps, 0, pack(x, 10), time, a.copy]
            },
            "the target sees the exact point the source sent"
        );
        ps
    }

    fn status_to_source(&mut self, accepted: bool) {
        let a = self.a;
        assert_eq!(
            self.src.xdnd(),
            Message {
                window: self.w,
                message_type: a.status,
                data: [
                    ROOT,
                    u32::from(accepted) | 2,
                    0,
                    0,
                    if accepted { a.copy } else { 0 }
                ],
            },
            "the source learns accept/copy only, never a target or rectangle"
        );
    }

    fn finished_to_source(&mut self, success: bool) {
        let a = self.a;
        assert_eq!(
            self.src.xdnd(),
            Message {
                window: self.w,
                message_type: a.finished,
                data: [
                    ROOT,
                    u32::from(success),
                    if success { a.copy } else { 0 },
                    0,
                    0
                ],
            }
        );
    }

    fn press(&mut self) {
        let sw = self.sw;
        self.f
            .button(sw, true, AuthorityRoutedInputOrigin::Physical);
    }

    /// Answer the SelectionRequest the coordinator routed to the source.
    fn serve(&mut self, payload: &[u8], expected_target: u32) {
        let request = self.src.event(30);
        self.answer(&request, payload, expected_target);
    }

    fn answer(&mut self, request: &[u8], payload: &[u8], expected_target: u32) {
        answer(&mut self.src, self.a, request, payload, expected_target);
    }
}

/// Answer a SelectionRequest routed to `source` as a real owner does.
fn answer(source: &mut Client, a: Atoms, request: &[u8], payload: &[u8], expected_target: u32) {
    let word = |at: usize| read_u32(LE, &request[at..at + 4]);
    let (time, proxy, selection, target, property) =
        (word(4), word(12), word(16), word(20), word(24));
    assert_eq!((selection, target), (a.selection, expected_target));
    source.send(&change_property_request(
        LE,
        XPropertyMode::Replace,
        proxy,
        property,
        target,
        8,
        payload,
    ));
    source.send(&send_selection_notify_request(
        LE, proxy, time, selection, target, property,
    ));
}
