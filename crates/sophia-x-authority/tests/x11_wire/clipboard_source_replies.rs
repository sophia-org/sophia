//! A cross-namespace source's replies to the authority's proxy requestor,
//! read straight from the source payload channel. Each case asserts what the
//! collector receives, not how long the requestor waited.
use super::*;
use sophia_protocol::PortalTransferId;
use std::{
    io::Write,
    num::NonZeroUsize,
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) struct Harness {
    pub executor: XServerFrontendClipboardExecutor,
    payloads: mpsc::Receiver<ClipboardSourcePayload>,
    transfers: mpsc::Receiver<PortalTransferId>,
    pub owner: UnixStream,
    pub order: XByteOrder,
    pub owner_window: u32,
    pub selection: u32,
    pub utf8: u32,
    requestor: UnixStream,
    /// Another client in the source's namespace.
    pub intruder: UnixStream,
    requestor_window: u32,
    property: u32,
    source: NamespaceId,
    target: NamespaceId,
    next_time: u32,
    stop: Arc<AtomicBool>,
    server: Option<std::thread::JoinHandle<()>>,
    path: std::path::PathBuf,
}

/// One SelectionRequest the source received for a granted transfer.
#[derive(Clone, Copy)]
pub(super) struct Conversion {
    pub transfer: PortalTransferId,
    pub proxy: u32,
    pub property: u32,
    pub time: u32,
    pub selection: u32,
    pub target: u32,
}

impl Harness {
    /// The source client speaks `order`; the requestor is little-endian.
    pub fn new(order: XByteOrder) -> Self {
        let serial = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("xsrc-{}-{serial}", std::process::id()));
        let namespace = |raw| {
            NamespaceContext::new(
                NamespaceId::from_raw(raw),
                NamespaceProfile::Confined,
                NamespaceCapabilities::NONE,
            )
            .unwrap()
        };
        let (source, target) = (namespace(870), namespace(871));
        let config = XServerFrontendConfig::new_with_namespace_context(&path, source)
            .unwrap()
            .with_admission_policy(Arc::new(SequencedXAdmissionPolicy {
                namespaces: vec![source, target, source],
                next_client: std::sync::atomic::AtomicU64::new(0),
                revoked: std::sync::Mutex::new(Vec::new()),
            }))
            .with_max_concurrent_clients(NonZeroUsize::new(3).unwrap());
        let (executor_sender, executor_receiver) = mpsc::sync_channel(1);
        let (transfer_sender, transfers) = mpsc::channel();
        let (payload_sender, payloads) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let server = std::thread::spawn(move || {
            let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(4).unwrap());
            let mut frontend = XServerFrontend::bind(config).unwrap();
            executor_sender
                .send(frontend.clipboard_executor(&broker))
                .unwrap();
            let observer: Arc<X11CoreTraceObserver> = Arc::new(move |trace| {
                if let Some(response) = trace.result.response.as_ref() {
                    for command in &response.portal_commands {
                        if let XAuthorityPortalCommand::PromptClipboardTransfer(transfer) = command
                        {
                            let _ = transfer_sender.send(transfer.transfer);
                        }
                    }
                }
                Ok(None)
            });
            for _ in 0..3 {
                frontend
                    .serve_next_concurrently_routed_traced(&broker, observer.clone())
                    .unwrap();
            }
            while !stopping.load(Ordering::Acquire) {
                if let Ok(payload) =
                    broker.recv_clipboard_source_payload_timeout(Duration::from_millis(20))
                {
                    let _ = payload_sender.send(payload);
                }
            }
            frontend.wait_for_clients().unwrap();
        });
        wait_for_socket(&path);
        let executor = executor_receiver.recv().unwrap();
        let connect = |order| {
            let mut stream = connect_x_socket(&path);
            stream
                .set_read_timeout(Some(X_RECORD_READ_TIMEOUT))
                .unwrap();
            stream
                .write_all(&setup_request(order, 11, 0, b"", b""))
                .unwrap();
            let window = read_setup_resource_id_base(&mut stream, order) + 1;
            stream
                .write_all(&create_window_request(order, window, 0, 0, 100, 60))
                .unwrap();
            (stream, window)
        };
        let (mut owner, owner_window) = connect(order);
        let atom = |stream: &mut UnixStream, order, name| {
            stream
                .write_all(&intern_atom_request(order, false, name))
                .unwrap();
            read_u32(order, &read_x_record(stream)[8..12])
        };
        let utf8 = atom(&mut owner, order, "UTF8_STRING");
        let selection = atom(&mut owner, order, "CLIPBOARD");
        owner
            .write_all(&set_selection_owner_request(
                order,
                owner_window,
                selection,
                10,
            ))
            .unwrap();
        // The requestor may ask only once the server has seen the owner.
        sync_x_connection(&mut owner, order, owner_window);
        let (mut requestor, requestor_window) = connect(XByteOrder::LittleEndian);
        let property = atom(
            &mut requestor,
            XByteOrder::LittleEndian,
            "SOURCE_REPLY_TEST",
        );
        let (intruder, _) = connect(XByteOrder::LittleEndian);
        Self {
            executor,
            payloads,
            transfers,
            owner,
            order,
            owner_window,
            selection,
            utf8,
            requestor,
            intruder,
            requestor_window,
            property,
            source: source.id,
            target: target.id,
            next_time: 11,
            stop,
            server: Some(server),
            path,
        }
    }

    pub fn grant(&self, transfer: PortalTransferId) -> PortalGrant {
        PortalGrant {
            transfer,
            source_namespace: self.source,
            target_namespace: self.target,
            kind: PortalTransferKind::Clipboard,
            source_generation: 1,
            broker_generation: 1,
            deadline_msec: 2_000,
            state: PortalGrantState::Active,
        }
    }

    pub fn convert(&mut self) -> Conversion {
        self.convert_to("UTF8_STRING")
    }

    /// Ask for `target` across namespaces and grant it; the source then
    /// holds a SelectionRequest naming the proxy.
    pub fn convert_to(&mut self, target: &str) -> Conversion {
        self.next_time += 1;
        self.requestor
            .write_all(&intern_atom_request(
                XByteOrder::LittleEndian,
                false,
                target,
            ))
            .unwrap();
        // Earlier transfers may have left SelectionNotify events queued.
        let reply = std::iter::repeat_with(|| read_x_record(&mut self.requestor))
            .find(|record| record[0] == 1)
            .unwrap();
        let target = read_u32(XByteOrder::LittleEndian, &reply[8..12]);
        self.requestor
            .write_all(&convert_selection_request(
                XByteOrder::LittleEndian,
                self.requestor_window,
                self.selection,
                target,
                self.property,
                self.next_time,
            ))
            .unwrap();
        let transfer = self.transfers.recv_timeout(Duration::from_secs(5)).unwrap();
        self.executor.request_source(&self.grant(transfer)).unwrap();
        let event = read_x_record(&mut self.owner);
        assert_eq!(event[0], 30, "the source must receive a SelectionRequest");
        let field = |at: usize| read_u32(self.order, &event[at..at + 4]);
        Conversion {
            transfer,
            time: field(4),
            proxy: field(12),
            selection: field(16),
            target: field(20),
            property: field(24),
        }
    }

    pub fn change(&mut self, at: Conversion, property_type: u32, format: u8, bytes: &[u8]) {
        self.owner
            .write_all(&change_property_request(
                self.order,
                XPropertyMode::Replace,
                at.proxy,
                at.property,
                property_type,
                format,
                bytes,
            ))
            .unwrap();
    }

    pub fn notify(&mut self, at: Conversion, property: u32) {
        self.owner
            .write_all(&send_selection_notify_request(
                self.order,
                at.proxy,
                at.time,
                at.selection,
                at.target,
                property,
            ))
            .unwrap();
    }

    /// Select PropertyNotify on the proxy, as an INCR source must.
    pub fn subscribe(&mut self, at: Conversion) {
        self.owner
            .write_all(&change_window_event_mask_request(
                self.order,
                at.proxy,
                1 << 22,
            ))
            .unwrap();
    }

    pub fn incr_header(&mut self, at: Conversion, lower_bound: u32) {
        let incr = self.intern("INCR");
        let bound = match self.order {
            XByteOrder::LittleEndian => lower_bound.to_le_bytes(),
            XByteOrder::BigEndian => lower_bound.to_be_bytes(),
        };
        self.change(at, incr, 32, &bound);
        self.notify(at, at.property);
    }

    pub fn intern(&mut self, name: &str) -> u32 {
        self.owner
            .write_all(&intern_atom_request(self.order, false, name))
            .unwrap();
        read_u32(self.order, &read_x_record(&mut self.owner)[8..12])
    }

    /// Round-trip the source and return the events and errors it received
    /// before the reply.
    pub fn sync(&mut self) -> Vec<[u8; 32]> {
        self.owner
            .write_all(&resource_request(self.order, 23, self.selection))
            .unwrap();
        let mut seen = Vec::new();
        loop {
            let record = read_x_record(&mut self.owner);
            if record[0] == 1 {
                return seen;
            }
            seen.push(record);
        }
    }

    /// How many deletes of the proxy property the source has been told of.
    pub fn deletes(&self, seen: &[[u8; 32]], at: Conversion) -> usize {
        seen.iter()
            .filter(|record| {
                record[0] == 28
                    && read_u32(self.order, &record[4..8]) == at.proxy
                    && read_u32(self.order, &record[8..12]) == at.property
                    && record[16] == 1
            })
            .count()
    }

    pub fn payload(&self) -> ClipboardSourcePayload {
        self.payloads
            .recv_timeout(Duration::from_secs(5))
            .expect("the source reply must reach the collector")
    }

    pub fn no_payload(&self) {
        assert!(
            self.payloads
                .recv_timeout(Duration::from_millis(200))
                .is_err(),
            "nothing may reach the collector yet"
        );
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.owner.shutdown(std::net::Shutdown::Both);
        let _ = self.requestor.shutdown(std::net::Shutdown::Both);
        let _ = self.intruder.shutdown(std::net::Shutdown::Both);
        if let Some(server) = self.server.take() {
            let result = server.join();
            if !std::thread::panicking() {
                result.unwrap();
            }
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

#[test]
fn refused_source_replies_reach_the_collector_with_their_error() {
    let mut harness = Harness::new(XByteOrder::LittleEndian);
    type Reply = fn(&mut Harness, Conversion);
    let cases: [(Reply, ClipboardSelectionExecutionError); 4] = [
        (
            |h, at| {
                h.change(at, X_ATOM_ATOM, 8, b"wrong");
                h.notify(at, at.property);
            },
            ClipboardSelectionExecutionError::UnsupportedTarget,
        ),
        (
            |h, at| {
                h.change(at, h.utf8, 16, b"wr");
                h.notify(at, at.property);
            },
            ClipboardSelectionExecutionError::UnsupportedTarget,
        ),
        (
            |h, at| h.notify(at, at.property),
            ClipboardSelectionExecutionError::MissingProperty,
        ),
        (
            |h, at| h.notify(at, X_ATOM_NONE),
            ClipboardSelectionExecutionError::ExecutorFailure,
        ),
    ];
    for (reply, error) in cases {
        let at = harness.convert();
        reply(&mut harness, at);
        let payload = harness.payload();
        assert_eq!(payload.transfer, at.transfer);
        assert_eq!(payload.bytes, Err(error));
        harness.executor.fail(at.transfer, error).unwrap();
    }
    let at = harness.convert();
    harness.change(at, harness.utf8, 8, b"accepted");
    harness.notify(at, at.property);
    assert_eq!(harness.payload().bytes.as_deref(), Ok(&b"accepted"[..]));
}
