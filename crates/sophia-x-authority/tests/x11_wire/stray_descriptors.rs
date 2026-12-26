// Descriptors attached to requests that take none must not outlive the client.

#[cfg(unix)]
mod stray_descriptors {
    use super::client_ends_service::served;
    use super::client_lifetime::{connected, get_input_focus, request};
    use super::*;
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use std::io::{IoSlice, PipeReader, Write};
    use std::mem::MaybeUninit;
    use std::num::NonZeroUsize;
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::sync_channel;
    use std::time::{Duration, Instant};

    /// Send `bytes` with the write ends of `count` new pipes. A pipe hangs up
    /// once every copy of its write end is closed, so the read ends count what
    /// the server still holds on any host, including copies it lost track of.
    fn send(stream: &UnixStream, bytes: &[u8], count: usize) -> Vec<PipeReader> {
        let (readers, writers): (Vec<_>, Vec<_>) =
            (0..count).map(|_| std::io::pipe().unwrap()).unzip();
        assert_eq!(held(&readers), count, "the counter sees open copies");
        let borrowed = writers.iter().map(AsFd::as_fd).collect::<Vec<_>>();
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(64))];
        let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
        assert!(ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&borrowed)));
        let sent = rustix::net::sendmsg(
            stream,
            &[IoSlice::new(bytes)],
            &mut ancillary,
            rustix::net::SendFlags::empty(),
        );
        assert_eq!(sent.unwrap(), bytes.len());
        readers
    }

    fn held(readers: &[PipeReader]) -> usize {
        let now = Timespec { tv_sec: 0, tv_nsec: 0 };
        readers
            .iter()
            .filter(|reader| {
                let mut state = [PollFd::new(*reader, PollFlags::IN)];
                poll(&mut state, Some(&now)).unwrap();
                !state[0].revents().contains(PollFlags::HUP)
            })
            .count()
    }

    /// `attach` sends on the client's stream. Answers whether the client was
    /// still served; every descriptor must be gone once it has left, while the
    /// server goes on serving another client.
    fn nothing_left(name: &str, attach: impl Fn(&mut UnixStream) -> Vec<PipeReader>) -> bool {
        let order = XByteOrder::LittleEndian;
        let path = std::env::temp_dir().join(format!("sophia-x-stray-{name}-{}.sock", std::process::id()));
        let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(460)).unwrap();
        let (transactions, observed) = sync_channel(X_AUTHORITY_OBSERVED_TRANSACTION_CHANNEL_CAPACITY);
        let (stop, commands) = sync_channel(1);
        let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
        let server = std::thread::spawn(move || run_x_server_frontend_routed_until_stopped(config, transactions, broker, commands));
        let drain = std::thread::spawn(move || observed.iter().for_each(drop));
        wait_for_socket(&path);
        let (mut bystander, _) = connected(&path, order);
        let (mut client, _) = connected(&path, order);

        let readers = attach(&mut client);
        let client_served = served(order, &mut client);
        eprintln!("{name}: served {client_served}, held while connected {} of {}", held(&readers), readers.len());
        drop(client);
        let deadline = Instant::now() + Duration::from_secs(5);
        while held(&readers) != 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let left = held(&readers);
        let bystander_served = served(order, &mut bystander);
        let _ = stop.send(XServerFrontendServiceCommand::StopAndDisconnect);
        let service = server.join().unwrap();
        drain.join().unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(left, 0, "{name}: descriptors kept after the client left");
        assert!(bystander_served && service.is_ok(), "{name}: {service:?}");
        client_served
    }

    #[test]
    fn attached_to_the_start_of_a_request() {
        assert!(nothing_left("start", |client| send(client, &get_input_focus(XByteOrder::LittleEndian), 3)));
    }

    #[test]
    fn attached_to_the_rest_of_a_request() {
        assert!(nothing_left("rest", |client| {
            let no_operation = request(XByteOrder::LittleEndian, 127, 0, &[0, 0]);
            client.write_all(&no_operation[..4]).unwrap();
            send(client, &no_operation[4..], 3)
        }));
    }

    /// More than one message may carry. The client may be ended for it.
    #[test]
    fn more_than_the_server_has_room_for() {
        let _ = nothing_left("excess", |client| send(client, &get_input_focus(XByteOrder::LittleEndian), 64));
    }
}
