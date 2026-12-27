// A client counts itself connected from its setup reply on. What a peer does
// after that reaches it, so the reply waits for the registration.

#[test]
fn a_client_that_read_its_setup_reply_is_told_what_happens_next() {
    let namespace = NamespaceId::from_raw(1467);
    let path = std::env::temp_dir().join(format!("sophia-x-setup-reply-{}.sock", std::process::id()));
    let mut frontend = XServerFrontend::bind(XServerFrontendConfig::new(&path, namespace).unwrap()).unwrap();
    let broker = XServerFrontendRouteBroker::new(std::num::NonZeroUsize::new(4).unwrap());
    let state = frontend.state.clone();
    // Setup needs the atoms after it has accepted the client and before it
    // registers it, so it stands still between the two.
    let atoms = state.atoms.lock().unwrap();
    let mut client = UnixStream::connect(&path).unwrap();
    client.write_all(&[b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    frontend.serve_next_concurrently_routed(&broker).unwrap();
    client.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    let mut head = [0; 8];
    let early = client.read(&mut head);
    assert!(
        early.as_ref().is_err_and(|error| matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)),
        "a reply before the client is registered: {early:?}"
    );

    drop(atoms);
    client.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    client.read_exact(&mut head).unwrap();
    assert_eq!(head[0], 1, "admitted");
    broker
        .registry
        .broadcast_protocol_event(
            namespace,
            AuthorityClientId::from_raw(u64::MAX),
            XClientEvent::MappingNotify { sequence: 0, request: 2, first_keycode: 0, count: 0 },
        )
        .unwrap();
    let mut rest = vec![0; usize::from(u16::from_le_bytes([head[6], head[7]])) * 4];
    client.read_exact(&mut rest).unwrap();
    let mut event = [0; 32];
    client.read_exact(&mut event).unwrap();
    assert_eq!((event[0], event[4]), (34, 2), "MappingNotify behind the reply");
    drop(client);
    frontend.wait_for_clients().unwrap();
    let _ = std::fs::remove_file(&path);
}
