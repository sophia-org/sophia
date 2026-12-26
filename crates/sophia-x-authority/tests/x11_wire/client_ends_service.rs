// What one client sends must not end the service for the others.

#[cfg(unix)]
mod client_ends_service {
    use super::client_lifetime::{connected, get_input_focus, request};
    use super::*;
    use std::io::{IoSlice, Read, Write};
    use std::mem::MaybeUninit;
    use std::num::NonZeroUsize;
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::sync_channel;
    use std::time::Duration;

    /// A round trip that reports a lost connection instead of panicking.
    pub(super) fn served(byte_order: XByteOrder, client: &mut UnixStream) -> bool {
        let mut record = [0u8; 32];
        client.write_all(&get_input_focus(byte_order)).is_ok()
            && loop {
                match client.read_exact(&mut record) {
                    Ok(()) if record[0] == 1 => break true,
                    Ok(()) => continue,
                    Err(_) => break false,
                }
            }
    }

    fn send(stream: &UnixStream, bytes: &[u8], descriptors: usize) {
        let null = std::fs::File::open("/dev/null").unwrap();
        let borrowed = vec![null.as_fd(); descriptors];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(5))];
        let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
        assert!(descriptors == 0 || ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&borrowed)));
        let sent = rustix::net::sendmsg(stream, &[IoSlice::new(bytes)], &mut ancillary, rustix::net::SendFlags::empty());
        assert_eq!(sent.unwrap(), bytes.len());
    }

    /// `offend` gives the messages, each with its number of descriptors, for
    /// the second connection, over the loop a
    /// session runs. The third must still be served, and a fourth let in.
    /// Answers whether the second was served too.
    fn others_survive(name: &str, offend: impl Fn(XByteOrder, u32, u32) -> Vec<(Vec<u8>, usize)>) -> bool {
        let mut always_served = true;
        for byte_order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
            let path = std::env::temp_dir().join(format!("sophia-x-ends-{name}-{byte_order:?}-{}.sock", std::process::id()));
            let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(425)).unwrap();
            let (transactions, observed) = sync_channel(X_AUTHORITY_OBSERVED_TRANSACTION_CHANNEL_CAPACITY);
            let (stop, commands) = sync_channel(1);
            let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
            let server = std::thread::spawn(move || run_x_server_frontend_routed_until_stopped(config, transactions, broker, commands));
            let drain = std::thread::spawn(move || observed.iter().for_each(drop));
            wait_for_socket(&path);

            let (mut owner, owner_base) = connected(&path, byte_order);
            let (mut offender, offender_base) = connected(&path, byte_order);
            let (mut bystander, _) = connected(&path, byte_order);
            // RetainPermanent: the window outlives its owner.
            owner.write_all(&request(byte_order, 112, 1, &[])).unwrap();
            owner.write_all(&create_window_request(byte_order, owner_base + 1, 0, 0, 32, 32)).unwrap();
            assert!(served(byte_order, &mut owner));
            drop(owner);
            std::thread::sleep(Duration::from_millis(200));
            assert!(served(byte_order, &mut offender) && served(byte_order, &mut bystander));

            for (bytes, descriptors) in offend(byte_order, owner_base + 1, offender_base + 1) {
                send(&offender, &bytes, descriptors);
            }
            let offender_served = served(byte_order, &mut offender);
            always_served &= offender_served;
            std::thread::sleep(Duration::from_millis(200));
            let bystander_served = served(byte_order, &mut bystander);
            let newcomer_admitted = UnixStream::connect(&path).is_ok();
            let _ = stop.send(XServerFrontendServiceCommand::StopAndDisconnect);
            let service = server.join().unwrap();
            drain.join().unwrap();
            let _ = std::fs::remove_file(&path);
            assert!(
                bystander_served && newcomer_admitted && service.is_ok(),
                "{byte_order:?}: offender served: {offender_served}, bystander served: {bystander_served}, newcomer admitted: {newcomer_admitted}, service: {service:?}"
            );
        }
        always_served
    }

    /// The control: an ordinary mistake costs its sender an error and no one else anything.
    #[test]
    fn a_request_naming_no_window() {
        assert!(others_survive("bad-window", |byte_order, _, _| vec![(resource_request(byte_order, 3, 0x7ff0_0001), 0)]));
    }

    #[test]
    fn drawing_on_a_window_kept_after_its_owner_left() {
        assert!(others_survive("retained-draw", |byte_order, kept, gc| {
            let mut bytes = create_gc_request(byte_order, gc, kept);
            bytes.extend(poly_point_request(byte_order, kept, gc, 0, &[(0, 0)]));
            vec![(bytes, 0)]
        }));
    }

    #[test]
    fn an_attach_request_without_its_descriptor() {
        let _ = others_survive("missing-descriptor", |byte_order, _, segment| {
            vec![(mit_shm_attach_fd_request(byte_order, segment, true), 0)]
        });
    }

    #[test]
    fn one_message_with_too_many_descriptors() {
        let _ = others_survive("message-descriptors", |byte_order, _, _| vec![(get_input_focus(byte_order), 5)]);
    }

    #[test]
    fn too_many_descriptors_no_request_took() {
        let _ = others_survive("pending-descriptors", |byte_order, _, _| vec![(get_input_focus(byte_order), 4); 17]);
    }
}
