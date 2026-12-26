// Further ways one client ends the service for every client. These fail until
// they are fixed (t425, t428).

#[cfg(unix)]
mod service_enders {
    use super::client_ends_service::served;
    use super::client_lifetime::{connected, get_input_focus};
    use super::*;
    use std::io::{IoSlice, Read, Write};
    use std::mem::MaybeUninit;
    use std::num::NonZeroUsize;
    use std::os::fd::{AsFd, OwnedFd};
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::sync_channel;
    use std::time::Duration;

    const ORDER: XByteOrder = XByteOrder::LittleEndian;

    /// Runs `act` beside a bystander, over the loop and with the protocol
    /// queue a session uses. Answers
    /// how many fences were asked, and how the bystander and service ended.
    fn beside_a_bystander<T>(name: &str, act: impl FnOnce(&Path) -> T) -> (T, u64, Result<(), String>) {
        let path = std::env::temp_dir().join(format!("sophia-x-enders-{name}-{}.sock", std::process::id()));
        let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(428)).unwrap();
        let (transactions, observed) = sync_channel(X_AUTHORITY_OBSERVED_TRANSACTION_CHANNEL_CAPACITY);
        let (stop, commands) = sync_channel(1);
        let owner = sophia_wake::Wake::new().unwrap();
        let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(512).unwrap()).with_present_clock_admission(owner.notifier());
        let clock = broker.present_clock_router();
        let server = std::thread::spawn(move || run_x_server_frontend_routed_until_stopped(config, transactions, broker, commands));
        let drain = std::thread::spawn(move || observed.iter().for_each(drop));
        // The session's part: a running clock, given to each timed Present.
        let done = Arc::new(AtomicBool::new(false));
        let ended = done.clone();
        let clocks = std::thread::spawn(move || {
            let mut fence_queries = 0;
            for msc in 1.. {
                let sample = AuthorityPresentClockSample {
                    source: AuthorityPresentClockSource::Hardware { domain: 1, incarnation: 1 },
                    ust: msc * 2_000,
                    msc,
                };
                for admission in clock.admissions().unwrap_or_default() {
                    let _ = clock.bind_admission(admission.request, sample, None);
                }
                let _ = clock.observe_source(sample);
                if let Ok(statistics) = clock.wire_timing_statistics() {
                    fence_queries = fence_queries.max(statistics.fence_queries);
                }
                if ended.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            fence_queries
        });
        wait_for_socket(&path);
        let (mut bystander, _) = connected(&path, ORDER);
        assert!(served(ORDER, &mut bystander));
        let acted = act(&path);
        std::thread::sleep(Duration::from_millis(300));
        let bystander_served = served(ORDER, &mut bystander);
        let _ = stop.send(XServerFrontendServiceCommand::StopAndDisconnect);
        let service = server.join().unwrap();
        done.store(true, Ordering::Release);
        let fence_queries = clocks.join().unwrap();
        drain.join().unwrap();
        let _ = std::fs::remove_file(&path);
        let outcome = if bystander_served && service.is_ok() {
            Ok(())
        } else {
            Err(format!("bystander served: {bystander_served}, service: {service:?}"))
        };
        (acted, fence_queries, outcome)
    }

    /// The first connection, counted from one, that was not given a setup.
    fn first_refused(path: &Path, last: usize) -> Option<(usize, String)> {
        // The bystander was the first.
        (2..=last).find_map(|number| {
            let attempt = || {
                let mut client = UnixStream::connect(path)?;
                client.set_read_timeout(Some(Duration::from_secs(5)))?;
                client.write_all(&setup_request(ORDER, 11, 0, b"", b""))?;
                let mut status = [0u8; 8];
                client.read_exact(&mut status)?;
                Ok::<_, std::io::Error>(status[0])
            };
            match attempt() {
                Ok(1) => None,
                other => Some((number, format!("{other:?}"))),
            }
        })
    }

    #[test]
    fn a_long_session_keeps_admitting_clients() {
        let (refused, _, _) = beside_a_bystander("ranges-admit", |path| first_refused(path, 2100));
        assert_eq!(refused, None);
    }

    #[test]
    fn running_out_of_client_ranges_costs_no_connected_client() {
        let (_, _, outcome) = beside_a_bystander("ranges-end", |path| first_refused(path, 2100));
        assert_eq!(outcome, Ok(()));
    }

    /// Presents a pixmap that waits on `fence`, as a client using DRI3 does.
    fn present_waiting_on(path: &Path, fence: &OwnedFd) {
        let (mut client, base) = connected(path, ORDER);
        let [window, pixmap, wait] = [1, 2, 3].map(|n| base + n);
        client.write_all(&create_window_request(ORDER, window, 0, 0, 32, 32)).unwrap();
        client.write_all(&map_window_request(ORDER, window)).unwrap();
        client.write_all(&create_pixmap_request(ORDER, 24, pixmap, window, 32, 32)).unwrap();
        let bytes = dri3_fence_from_fd_request(ORDER, window, wait, false);
        let borrowed = [fence.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
        assert!(ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&borrowed)));
        let sent = rustix::net::sendmsg(&client, &[IoSlice::new(&bytes)], &mut ancillary, rustix::net::SendFlags::empty());
        assert_eq!(sent.unwrap(), bytes.len());
        let mut present = present_pixmap_request(ORDER, XResourceId::new(window.into(), 1), XResourceId::new(pixmap.into(), 1), 1);
        present[32..36].copy_from_slice(&wait.to_le_bytes());
        client.write_all(&present).unwrap();
        client.write_all(&get_input_focus(ORDER)).unwrap();
        let mut record = [0u8; 32];
        while client.read_exact(&mut record).is_ok() && record[0] != 1 {
            assert_ne!(record[0], 0, "a request was refused: {record:?}");
        }
        std::thread::sleep(Duration::from_millis(500));
    }

    /// The control: a real fence nobody triggers holds up its own client only.
    #[test]
    fn a_present_waiting_on_a_real_fence() {
        let fence = sophia_xshmfence::allocate().unwrap();
        let (_, asked, outcome) = beside_a_bystander("real-fence", |path| present_waiting_on(path, &fence));
        assert!(asked > 0, "the Present never reached its fence");
        assert_eq!(outcome, Ok(()));
    }

    /// Ignored because it aborts the whole test process, not only the service:
    /// libxshmfence closes a descriptor it cannot map, and we close it again.
    #[test]
    #[ignore = "aborts the test process until t425 covers fences"]
    fn a_present_waiting_on_a_descriptor_that_is_no_fence() {
        let null = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
        assert_eq!(beside_a_bystander("no-fence", |path| present_waiting_on(path, &null)).2, Ok(()));
    }
}
