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
