/// A frontend a session starts does not offer the private pixmap request: it is
/// in neither discovery answer, and its opcode is refused like any unassigned
/// one. Only a proof server that asks for it gets it.
#[cfg(unix)]
#[test]
fn only_a_server_that_asks_for_the_private_present_request_offers_or_accepts_it() {
    use std::io::Write;

    for (offered, byte_order) in [false, true].into_iter().flat_map(|offered| {
        [XByteOrder::LittleEndian, XByteOrder::BigEndian].map(|order| (offered, order))
    }) {
        let socket_path = std::env::temp_dir().join(format!(
            "sophia-x-private-present-{}-{offered}-{byte_order:?}.sock",
            std::process::id()
        ));
        let mut config =
            XServerFrontendConfig::new(&socket_path, NamespaceId::from_raw(832)).unwrap();
        if offered {
            config = config.with_private_present_request();
        }
        let server = std::thread::spawn(move || {
            let mut frontend = XServerFrontend::bind(config).unwrap();
            frontend.serve_next().unwrap();
        });
        wait_for_socket(&socket_path);
        let mut client = connect_x_socket(&socket_path);
        client
            .write_all(&setup_request(byte_order, 11, 0, b"", b""))
            .unwrap();
        read_setup_success(&mut client, byte_order);

        client
            .write_all(&list_extensions_request(byte_order))
            .unwrap();
        let mut header = [0; 32];
        fill_from_socket(&mut client, &mut header);
        let mut names = vec![0; read_u32(byte_order, &header[4..8]) as usize * 4];
        fill_from_socket(&mut client, &mut names);
        let name = X_SOPHIA_PRESENT_EXTENSION_NAME;
        assert_eq!(
            names.windows(name.len()).any(|part| part == name.as_bytes()),
            offered,
            "{byte_order:?}: enumeration"
        );

        client
            .write_all(&query_extension_request(byte_order, name))
            .unwrap();
        let mut query = [0; 32];
        fill_from_socket(&mut client, &mut query);
        let answer = if offered {
            [1, X_SOPHIA_PRESENT_MAJOR_OPCODE, 0, 0]
        } else {
            [0; 4]
        };
        assert_eq!(query[8..12], answer, "{byte_order:?}: query");

        // The window does not exist, so an accepted request still ends in an
        // error, but not in the one an unassigned opcode gets.
        client
            .write_all(&sophia_present_pixmap_request(
                byte_order,
                0x22_0501,
                0x990,
                (0, 0, 1, 1),
                1,
                250,
            ))
            .unwrap();
        let mut refusal = [0; 32];
        fill_from_socket(&mut client, &mut refusal);
        assert_eq!(refusal[0], 0, "{byte_order:?}: an error");
        assert_eq!(refusal[10], X_SOPHIA_PRESENT_MAJOR_OPCODE);
        assert_eq!(refusal[1] == 1, !offered, "{byte_order:?}: BadRequest");

        // The connection goes on: the next request is answered.
        client
            .write_all(&query_extension_request(byte_order, "BIG-REQUESTS"))
            .unwrap();
        fill_from_socket(&mut client, &mut query);
        assert_eq!((query[0], query[8]), (1, 1), "{byte_order:?}: still served");

        drop(client);
        server.join().unwrap();
        let _ = std::fs::remove_file(&socket_path);
    }
}
