// The broker refuses a candidate numbered below the last one it accepted, and
// Session treats that refusal as fatal. Two threads number candidates for one
// window: the control writer when a rule arrives, and the client's request
// thread when a property changes. They must publish in the order they number.

fn metadata_order_class(
    properties: &mut XPropertyTable,
    namespace: NamespaceId,
    window: XResourceId,
    class: &str,
) {
    properties
        .apply_change(
            namespace,
            crate::XPropertyChange {
                mode: crate::XPropertyMode::Replace,
                window,
                property: crate::X_ATOM_WM_CLASS,
                property_type: crate::X_ATOM_STRING,
                format: 8,
                bytes: format!("instance\0{class}\0").into_bytes(),
            },
        )
        .unwrap();
}

/// The writer publishes through the route registry, so holding that table
/// stops it between numbering its candidate and sending it. The request
/// thread's half is played here with the production numbering and reduction.
/// Its send goes straight to the channel, as if it had won the route lock.
#[test]
fn a_metadata_candidate_is_not_published_after_a_newer_one() {
    let client = AuthorityClientId::from_raw(291);
    let namespace = NamespaceId::from_raw(252);
    let window = XResourceId::new(0x200252, 1);
    let surface = SurfaceId::new(291, 1);
    let rule = MetadataDisclosureRule {
        surface,
        disclosure: sophia_protocol::MetadataDisclosure::ClassOnly,
        trust_level: sophia_protocol::TrustLevel::Unknown,
        icon: None,
        generation: 1,
    };

    let mut broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(4).unwrap());
    let published = broker.take_metadata_candidate_receiver().unwrap();
    let (_registration, _channels) = broker.registry.register_client(client).unwrap();
    broker
        .registry
        .register_surface(client, namespace, surface, window)
        .unwrap();
    let state = writer_runtime(surface);
    metadata_order_class(
        &mut state.properties.lock().unwrap(),
        namespace,
        window,
        "Older",
    );

    let generations = Arc::new(Mutex::new(BTreeMap::new()));
    let (control, receiver) = sync_channel(1);
    let (acknowledgements, _acks) = sync_channel(1);
    let (stream, _peer) = UnixStream::pair().unwrap();
    let writer = spawn_x11_control_writer(
        X11ClientOutput::shared(stream, 0),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(X11WirePermission::open()),
        XByteOrder::LittleEndian,
        Arc::new(AtomicU16::new(1)),
        Arc::new(AtomicU64::new(0)),
        writer_windows(surface),
        Arc::new(Mutex::new(BTreeMap::new())),
        generations.clone(),
        Arc::new(Mutex::new(XCoreEventSelectionState::default())),
        Arc::new(AtomicU16::new(0)),
        state.atoms.clone(),
        state.properties.clone(),
        state.runtime.clone(),
        state.control_runtime_pending.clone(),
        crate::XWireClientResourceRange {
            base: 0x200000,
            mask: 0x1fffff,
        },
        namespace,
        client,
        Some(broker.registry.clone()),
        X11ControlChannels::ClientBound {
            receiver: receiver.into(),
            acknowledgements: acknowledgements.into(),
            completion: None,
        },
    )
    .unwrap();

    let numbered = || generations.lock().unwrap().get(&surface) == Some(&1);
    let routes = broker.registry.surfaces.lock().unwrap();
    control
        .send(X11RoutedControl::Authority {
            command: AuthorityControlCommand::PublishMetadataRule {
                transaction: TransactionId::from_raw(1),
                surface,
                rule,
            },
            focus: None,
            claim: None,
            completion: None,
        })
        .unwrap();

    // Numbered with the property table free means a newer number can be taken
    // while the older candidate is unsent. A writer that keeps the two steps
    // together never shows that, and is released to finish instead.
    let limit = std::time::Instant::now() + Duration::from_secs(2);
    let mut overtaking = None;
    while overtaking.is_none() && std::time::Instant::now() < limit {
        if numbered() {
            overtaking = state.properties.try_lock().ok();
        }
        std::thread::yield_now();
    }
    let (mut properties, routes) = match overtaking {
        Some(properties) => (properties, Some(routes)),
        None => {
            drop(routes);
            let limit = std::time::Instant::now() + Duration::from_secs(5);
            while !numbered() {
                assert!(
                    std::time::Instant::now() < limit,
                    "the writer never numbered its candidate"
                );
                std::thread::yield_now();
            }
            (state.properties.lock().unwrap(), None)
        }
    };

    metadata_order_class(&mut properties, namespace, window, "Newer");
    let generation = next_x11_metadata_generation(&generations, surface).unwrap();
    let mut candidate = crate::reduce_window_metadata(
        &properties,
        // The writer has released this too, or has finished with it.
        &state.atoms.lock().unwrap(),
        namespace,
        window,
        surface,
        Some(rule),
    )
    .unwrap();
    candidate.generation = generation;
    broker
        .registry
        .metadata_candidate_sender
        .try_send(AuthorityClientMetadataCandidate { client, candidate })
        .unwrap();
    drop(properties);
    drop(routes);

    let order: Vec<_> = (0..2)
        .map(|_| {
            let candidate = published
                .recv_timeout(Duration::from_secs(5))
                .expect("both candidates are published")
                .candidate;
            (candidate.generation, candidate.label.unwrap().text)
        })
        .collect();
    assert!(writer_join(writer));
    assert_eq!(order, [(1, "Older".to_owned()), (2, "Newer".to_owned())]);
}

/// A property change whose candidate finds the shared queue full ends the
/// client that sent it. The service and the other client go on, and the other
/// client's next candidate is published once there is room.
#[test]
fn a_full_metadata_queue_ends_only_the_client_whose_property_changed() {
    use std::io::{Read, Write};
    let path = private_service_socket("metadata-queue-full");
    let slot = sophia_wake::WakeSlot::default();
    let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(152))
        .unwrap()
        .with_service_wake(slot.clone());
    let mut broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
    let registry = broker.registry.clone();
    let published = broker.take_metadata_candidate_receiver().unwrap();
    let (transactions, _batches) = sync_channel(64);
    let (commands, inbox) = sync_channel(8);
    let commands = sophia_wake::SignalSender::new(commands, slot.clone());
    let worker = std::thread::spawn(move || {
        run_x_server_frontend_routed_until_stopped(config, transactions, broker, inbox)
    });
    assert!(waited_for(|| slot.attached()));

    let request = |opcode: u8, detail: u8, words: &[u32]| {
        let mut out = vec![opcode, detail];
        out.extend_from_slice(&(1 + words.len() as u16).to_le_bytes());
        for word in words {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out
    };
    let class = |window: u32, name: &[u8; 4]| {
        let words = [
            window,
            crate::X_ATOM_WM_CLASS,
            crate::X_ATOM_STRING,
            8,
            8,
            u32::from_le_bytes(*b"app\0"),
            u32::from_le_bytes(*name),
        ];
        request(18, 0, &words)
    };
    let answers = |client: &mut UnixStream| {
        client.write_all(&request(43, 0, &[])).unwrap();
        let mut reply = [0u8; 32];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(reply[0], 1, "GetInputFocus is answered: {reply:?}");
    };
    // A client with one window, whose rule its own control writer has applied.
    let ruled = || {
        let mut client = connect_private_client(&path);
        client
            .write_all(&[b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .unwrap();
        let mut prefix = [0u8; 8];
        client.read_exact(&mut prefix).unwrap();
        assert_eq!(prefix[0], 1, "setup accepted");
        let mut rest = vec![0u8; usize::from(u16::from_le_bytes([prefix[6], prefix[7]])) * 4];
        client.read_exact(&mut rest).unwrap();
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
        client.write_all(&request(1, 24, &words)).unwrap();
        answers(&mut client);
        let (surface, owner) = registry
            .surfaces
            .lock()
            .unwrap()
            .iter()
            .find(|(_, route)| route.window.local.raw() == u64::from(window))
            .map(|(surface, route)| (*surface, route.client))
            .expect("the window has a route");
        registry
            .route_control(AuthorityClientControlCommand {
                client: owner,
                command: AuthorityControlCommand::PublishMetadataRule {
                    transaction: TransactionId::from_raw(1),
                    surface,
                    rule: MetadataDisclosureRule {
                        surface,
                        disclosure: sophia_protocol::MetadataDisclosure::ClassOnly,
                        trust_level: sophia_protocol::TrustLevel::Unknown,
                        icon: None,
                        generation: 1,
                    },
                },
            })
            .unwrap();
        let first = published.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((first.client, first.candidate.generation), (owner, 1));
        (client, window, owner, first)
    };
    let (mut refused, refused_window, refused_owner, filler) = ruled();
    let (mut healthy, healthy_window, healthy_owner, _) = ruled();
    assert_ne!(refused_owner, healthy_owner);

    // With room, the same request is published and the client goes on.
    refused.write_all(&class(refused_window, b"One\0")).unwrap();
    let sent = published.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(sent.client, refused_owner);
    assert_eq!(sent.candidate.label.unwrap().text, "One");

    let full = (0..64).any(|_| {
        matches!(
            registry.metadata_candidate_sender.try_send(filler.clone()),
            Err(TrySendError::Full(_))
        )
    });
    assert!(full, "the queue is bounded");
    refused.write_all(&class(refused_window, b"Two\0")).unwrap();
    let mut rest = Vec::new();
    refused
        .read_to_end(&mut rest)
        .expect("the refused client's connection is closed");
    assert!(rest.is_empty(), "nothing was answered first: {rest:?}");
    assert!(waited_for(|| registry.clients.lock().unwrap().len() == 1));

    answers(&mut healthy);
    assert!(!worker.is_finished(), "the service goes on");
    while let Ok(queued) = published.try_recv() {
        assert_eq!(queued, filler, "the refused candidate was not queued");
    }
    healthy.write_all(&class(healthy_window, b"New\0")).unwrap();
    let next = published.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(next.client, healthy_owner);
    assert_eq!(next.candidate.label.unwrap().text, "New");
    let mut newcomer = connect_private_client(&path);
    handshake(&mut newcomer);

    commands
        .send(XServerFrontendServiceCommand::StopAndDisconnect)
        .unwrap();
    worker.join().unwrap().unwrap();
    let _ = std::fs::remove_file(path);
}
