// The broker refuses a candidate numbered below the last one it accepted, and
// Session treats that refusal as fatal. Two threads number candidates for one
// window: the control writer when a rule arrives, and the client's request
// thread when a property changes. They must publish in the order they number.

/// The routed service on its own thread, with its candidates read here.
struct MetadataService {
    path: std::path::PathBuf,
    registry: XServerFrontendRouteRegistry,
    properties: Arc<Mutex<XPropertyTable>>,
    published: Receiver<AuthorityClientMetadataCandidate>,
    commands: sophia_wake::SignalSender<XServerFrontendServiceCommand>,
    worker: std::thread::JoinHandle<Result<(), X11SetupSocketError>>,
    _batches: Receiver<AuthorityObservedTransactionBatch>,
}

/// A connected client and its one window.
struct MetadataWindow {
    stream: UnixStream,
    window: u32,
    surface: SurfaceId,
    owner: AuthorityClientId,
}

impl MetadataService {
    fn start(tag: &str, namespace: u64) -> Self {
        let path = private_service_socket(tag);
        let slot = sophia_wake::WakeSlot::default();
        let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(namespace))
            .unwrap()
            .with_service_wake(slot.clone());
        // Bound before the thread starts, so a client can connect at once.
        let frontend = XServerFrontend::bind(config).unwrap();
        let properties = frontend.state.properties.clone();
        let mut broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
        let registry = broker.registry.clone();
        let published = broker.take_metadata_candidate_receiver().unwrap();
        let (transactions, batches) = sync_channel(64);
        let (commands, inbox) = sync_channel(8);
        let worker = std::thread::spawn(move || {
            run_bound_x_server_frontend_routed_until_stopped(frontend, transactions, broker, inbox)
        });
        Self {
            path,
            registry,
            properties,
            published,
            commands: sophia_wake::SignalSender::new(commands, slot),
            worker,
            _batches: batches,
        }
    }

    fn connect(&self) -> UnixStream {
        let stream = UnixStream::connect(&self.path).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream
    }

    fn window(&self) -> MetadataWindow {
        use std::io::{Read, Write};
        let mut stream = self.connect();
        stream
            .write_all(&[b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .unwrap();
        let mut prefix = [0u8; 8];
        stream.read_exact(&mut prefix).unwrap();
        assert_eq!(prefix[0], 1, "setup accepted");
        let mut rest = vec![0u8; usize::from(u16::from_le_bytes([prefix[6], prefix[7]])) * 4];
        stream.read_exact(&mut rest).unwrap();
        let window = u32::from_le_bytes(rest[4..8].try_into().unwrap()) + 1;
        // parent, x|y, width|height, border|class, visual, value mask
        let words = [
            window,
            crate::X_SETUP_DEFAULT_ROOT,
            0,
            0x0010_0010,
            0x0001_0000,
            0,
            0,
        ];
        metadata_request(&stream, 1, 24, &words);
        metadata_answers(&stream);
        let (surface, owner) = self
            .registry
            .surfaces
            .lock()
            .unwrap()
            .iter()
            .find(|(_, route)| route.window.local.raw() == u64::from(window))
            .map(|(surface, route)| (*surface, route.client))
            .expect("the window has a route");
        MetadataWindow {
            stream,
            window,
            surface,
            owner,
        }
    }

    fn publish_rule(&self, window: &MetadataWindow) {
        self.registry
            .route_control(AuthorityClientControlCommand {
                client: window.owner,
                command: AuthorityControlCommand::PublishMetadataRule {
                    transaction: TransactionId::from_raw(1),
                    surface: window.surface,
                    rule: MetadataDisclosureRule {
                        surface: window.surface,
                        disclosure: sophia_protocol::MetadataDisclosure::ClassOnly,
                        trust_level: sophia_protocol::TrustLevel::Unknown,
                        icon: None,
                        generation: 1,
                    },
                },
            })
            .unwrap();
    }

    fn next(&self) -> AuthorityClientMetadataCandidate {
        self.published
            .recv_timeout(Duration::from_secs(5))
            .expect("a candidate is published")
    }

    /// The order two real senders publish in when the first is stopped between
    /// numbering its candidate and sending it, and the second may overtake.
    ///
    /// The property table decides that: free, the second runs to its send
    /// before the first goes on; held, it can only follow. Looked at once,
    /// while the first is stopped, so nothing here waits for time to pass.
    fn order(&self, first: impl FnOnce(), second: impl FnOnce()) -> Vec<(u64, String)> {
        let (arrived, arrival) = sync_channel(1);
        let (resume, resumed) = sync_channel(1);
        *self.registry.before_metadata_send.lock().unwrap() = Some((arrived, resumed));
        first();
        arrival
            .recv_timeout(Duration::from_secs(5))
            .expect("the first candidate is numbered");
        let overtakes = self.properties.try_lock().is_ok();
        second();
        let early = overtakes.then(|| self.next());
        resume.send(()).unwrap();
        let mut order: Vec<_> = early.into_iter().collect();
        while order.len() < 2 {
            order.push(self.next());
        }
        order
            .into_iter()
            .map(|sent| {
                (
                    sent.candidate.generation,
                    sent.candidate.label.unwrap().text,
                )
            })
            .collect()
    }

    fn stop(self) {
        self.commands
            .send(XServerFrontendServiceCommand::StopAndDisconnect)
            .unwrap();
        self.worker.join().unwrap().unwrap();
        let _ = std::fs::remove_file(self.path);
    }
}

impl MetadataWindow {
    /// Set WM_CLASS; `name` is the class with its terminator.
    fn set_class(&self, name: &[u8; 4]) {
        let words = [
            self.window,
            crate::X_ATOM_WM_CLASS,
            crate::X_ATOM_STRING,
            8,
            8,
            u32::from_le_bytes(*b"app\0"),
            u32::from_le_bytes(*name),
        ];
        metadata_request(&self.stream, 18, 0, &words);
    }
}

fn metadata_request(mut stream: &UnixStream, opcode: u8, detail: u8, words: &[u32]) {
    use std::io::Write;
    let mut out = vec![opcode, detail];
    out.extend_from_slice(&(1 + words.len() as u16).to_le_bytes());
    for word in words {
        out.extend_from_slice(&word.to_le_bytes());
    }
    stream.write_all(&out).unwrap();
}

/// GetInputFocus is answered, so everything sent before it was dispatched.
fn metadata_answers(mut stream: &UnixStream) {
    use std::io::Read;
    metadata_request(stream, 43, 0, &[]);
    let mut reply = [0u8; 32];
    stream.read_exact(&mut reply).unwrap();
    assert_eq!(reply[0], 1, "GetInputFocus is answered: {reply:?}");
}

#[test]
fn metadata_candidates_are_published_in_the_order_they_are_numbered() {
    let service = MetadataService::start("metadata-order", 153);
    let window = service.window();
    // No rule yet, so this publishes nothing.
    window.set_class(b"Old\0");
    metadata_answers(&window.stream);

    let writer_first = service.order(
        || service.publish_rule(&window),
        || window.set_class(b"New\0"),
    );
    let request_first = service.order(
        || window.set_class(b"Red\0"),
        || service.publish_rule(&window),
    );

    let sent = |generation: u64, class: &str| (generation, class.to_owned());
    assert_eq!(
        (writer_first, request_first),
        (
            vec![sent(1, "Old"), sent(2, "New")],
            vec![sent(3, "Red"), sent(4, "Red")],
        ),
        "(control writer stopped first, request thread stopped first)"
    );
    service.stop();
}

/// A property change whose candidate finds the shared queue full ends the
/// client that sent it. The service and the other client go on, and the other
/// client's next candidate is published once there is room.
#[test]
fn a_full_metadata_queue_ends_only_the_client_whose_property_changed() {
    use std::io::Read;
    let service = MetadataService::start("metadata-queue-full", 152);
    let ruled = || {
        let window = service.window();
        service.publish_rule(&window);
        let first = service.next();
        assert_eq!(
            (first.client, first.candidate.generation),
            (window.owner, 1)
        );
        (window, first)
    };
    let (mut refused, filler) = ruled();
    let (healthy, _) = ruled();
    assert_ne!(refused.owner, healthy.owner);

    // With room, the same request is published and the client goes on.
    refused.set_class(b"One\0");
    let sent = service.next();
    assert_eq!(sent.client, refused.owner);
    assert_eq!(sent.candidate.label.unwrap().text, "One");

    let sender = &service.registry.metadata_candidate_sender;
    let full =
        (0..64).any(|_| matches!(sender.try_send(filler.clone()), Err(TrySendError::Full(_))));
    assert!(full, "the queue is bounded");
    refused.set_class(b"Two\0");
    let mut rest = Vec::new();
    refused
        .stream
        .read_to_end(&mut rest)
        .expect("the refused client's connection is closed");
    assert!(rest.is_empty(), "nothing was answered first: {rest:?}");

    metadata_answers(&healthy.stream);
    while let Ok(queued) = service.published.try_recv() {
        assert_eq!(queued, filler, "the refused candidate was not queued");
    }
    healthy.set_class(b"New\0");
    let next = service.next();
    assert_eq!(next.client, healthy.owner);
    assert_eq!(next.candidate.label.unwrap().text, "New");
    handshake(&mut service.connect());
    service.stop();
}
