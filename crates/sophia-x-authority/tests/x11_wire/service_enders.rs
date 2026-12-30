// What one client does must not end the service for the others
// (t425, t428, t434, t436), nor keep them waiting (t437).

#[cfg(unix)]
mod service_enders {
    use super::client_ends_service::served;
    use super::client_lifetime::{connected, get_input_focus};
    use super::*;
    use rustix::fs::MemfdFlags;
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
    /// queue a session uses. Answers what the service counted, and how the
    /// bystander and service ended.
    pub(super) fn beside_a_bystander<T>(
        name: &str,
        act: impl FnOnce(&Path) -> T,
    ) -> (T, XPresentTimingStatistics, Result<(), String>) {
        let path = std::env::temp_dir().join(format!("sophia-x-enders-{name}-{}.sock", std::process::id()));
        let config = XServerFrontendConfig::new(&path, NamespaceId::from_raw(428)).unwrap();
        let (transactions, observed) = sync_channel(X_AUTHORITY_OBSERVED_TRANSACTION_CHANNEL_CAPACITY);
        let (stop, commands) = sync_channel(1);
        let owner = sophia_wake::Wake::new().unwrap();
        let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(512).unwrap()).with_present_clock_admission(owner.notifier());
        let clock = broker.present_clock_router();
        let feedback = broker.protocol_router();
        let server = std::thread::spawn(move || run_x_server_frontend_routed_until_stopped(config, transactions, broker, commands));
        // The renderer's part: it ends the session on a buffer it already has,
        // and shows a frame in no time.
        let drain = std::thread::spawn(move || {
            let mut buffers = std::collections::BTreeSet::new();
            observed.iter().all(|batch| {
                for shown in &batch.software_present_submissions {
                    let shown = shown.transaction;
                    let _ = feedback.route_present_idle(shown);
                    // No tick of the window's own clock: its last one counts.
                    let now = AuthorityPresentClockSample::background(u64::MAX / 2);
                    let _ = feedback.route_clocked_present_complete(shown, now, AuthorityPresentCompletionMode::Copy, None);
                }
                batch.dma_buf_registrations.iter().all(|buffer| buffers.insert(buffer.descriptor.handle))
            })
        });
        // The session's part: a running clock, given to each timed Present.
        let done = Arc::new(AtomicBool::new(false));
        let ended = done.clone();
        let clocks = std::thread::spawn(move || {
            let mut counted = XPresentTimingStatistics::default();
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
                // All zero again once the service is gone.
                if let Ok(statistics) = clock.wire_timing_statistics()
                    && statistics.service_runtime_locks >= counted.service_runtime_locks
                {
                    counted = statistics;
                }
                if ended.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            counted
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
        let counted = clocks.join().unwrap();
        let distinct = drain.join().unwrap();
        let _ = std::fs::remove_file(&path);
        let outcome = if !distinct {
            Err("the renderer was given one buffer twice".into())
        } else if bystander_served && service.is_ok() {
            Ok(())
        } else {
            Err(format!("bystander served: {bystander_served}, service: {service:?}"))
        };
        (acted, counted, outcome)
    }

    pub(super) fn send_with(client: &UnixStream, bytes: &[u8], descriptor: &OwnedFd) {
        let borrowed = [descriptor.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
        assert!(ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&borrowed)));
        let sent = rustix::net::sendmsg(client, &[IoSlice::new(bytes)], &mut ancillary, rustix::net::SendFlags::empty());
        assert_eq!(sent.unwrap(), bytes.len());
    }

    /// Presents a pixmap that waits on `fence`, as a client using DRI3 does.
    /// Answers the first refusal, as (error code, major, minor).
    fn present_waiting_on(path: &Path, fence: &OwnedFd) -> Option<(u8, u8, u8)> {
        let (mut client, base) = connected(path, ORDER);
        let [window, pixmap, wait] = [1, 2, 3].map(|n| base + n);
        client.write_all(&create_window_request(ORDER, window, 0, 0, 32, 32)).unwrap();
        client.write_all(&map_window_request(ORDER, window)).unwrap();
        client.write_all(&create_pixmap_request(ORDER, 24, pixmap, window, 32, 32)).unwrap();
        let bytes = dri3_fence_from_fd_request(ORDER, window, wait, false);
        send_with(&client, &bytes, fence);
        let mut present = present_pixmap_request(ORDER, XResourceId::new(window.into(), 1), XResourceId::new(pixmap.into(), 1), 1);
        present[32..36].copy_from_slice(&wait.to_le_bytes());
        client.write_all(&present).unwrap();
        client.write_all(&get_input_focus(ORDER)).unwrap();
        let mut record = [0u8; 32];
        let mut refusal = None;
        while client.read_exact(&mut record).is_ok() && record[0] != 1 {
            if record[0] == 0 {
                refusal.get_or_insert((record[1], record[10], record[8]));
            }
        }
        assert_eq!(record[0], 1, "the client was cut off");
        std::thread::sleep(Duration::from_millis(500));
        refusal
    }

    /// The control: a real fence nobody triggers holds up its own client only.
    #[test]
    fn a_present_waiting_on_a_real_fence() {
        let fence = sophia_xshmfence::allocate().unwrap();
        let (refusal, asked, outcome) = beside_a_bystander("real-fence", |path| present_waiting_on(path, &fence));
        assert_eq!(refusal, None);
        assert!(rustix::fs::ftruncate(&fence, 0).is_err(), "its sender can still shrink it");
        assert!(asked.fence_queries > 0, "the Present never reached its fence");
        assert_eq!(outcome, Ok(()));
    }

    fn assert_refused(name: &str, descriptor: &OwnedFd) {
        let (refusal, _, outcome) = beside_a_bystander(name, |path| present_waiting_on(path, descriptor));
        assert_eq!(refusal, Some((2, X_DRI3_MAJOR_OPCODE, X_DRI3_FENCE_FROM_FD_MINOR_OPCODE)), "BadValue");
        assert_eq!(outcome, Ok(()));
    }

    pub(super) fn memory_file(flags: MemfdFlags, size: u64) -> OwnedFd {
        let file = rustix::fs::memfd_create("fence", flags).unwrap();
        rustix::fs::ftruncate(&file, size).unwrap();
        file
    }

    #[test]
    fn a_descriptor_that_is_no_fence_is_refused() {
        assert_refused("no-fence", &OwnedFd::from(std::fs::File::open("/dev/null").unwrap()));
    }

    /// It maps, and reading it would then be a SIGBUS.
    #[test]
    fn an_empty_file_as_a_fence_is_refused() {
        assert_refused("empty-fence", &memory_file(MemfdFlags::ALLOW_SEALING, 0));
    }

    /// Its sender could shrink it later, so it is refused although it would
    /// work now.
    #[test]
    fn a_fence_that_cannot_be_sealed_is_refused() {
        assert_refused("unsealable-fence", &memory_file(MemfdFlags::empty(), 4096));
    }

    /// The next answer: the refusal as (error code, major, minor), or `None`
    /// for a reply that comes before any error.
    pub(super) fn refusal(client: &mut UnixStream) -> Option<(u8, u8, u8)> {
        client.write_all(&get_input_focus(ORDER)).unwrap();
        let mut refusal = None;
        let mut record = [0u8; 32];
        loop {
            client.read_exact(&mut record).expect("the client was cut off");
            match record[0] {
                0 => refusal = refusal.or(Some((record[1], record[10], record[8]))),
                // Only the shared-memory image reply carries a size here.
                1 if record[1] != 0 && record[12..16] != [0; 4] => {}
                1 => return refusal,
                _ => {}
            }
        }
    }

    const IMAGE: u64 = 64 * 48 * 4;
    const BAD_ACCESS: u8 = 10;

    /// Does `request` on a whole shared memory file, cuts the file to `then`
    /// bytes and does it again. Answers both refusals.
    fn twice(path: &Path, then: u64, request: impl Fn(u32, u32, u32, u32) -> Vec<u8>) -> [Option<(u8, u8, u8)>; 2] {
        let file = memory_file(MemfdFlags::ALLOW_SEALING, IMAGE);
        let (mut client, base) = connected(path, ORDER);
        let [window, gc, segment, pixmap] = [1, 2, 3, 4].map(|n| base + n);
        client.write_all(&create_window_request(ORDER, window, 0, 0, 64, 48)).unwrap();
        client.write_all(&map_window_request(ORDER, window)).unwrap();
        client.write_all(&create_gc_request(ORDER, gc, window)).unwrap();
        send_with(&client, &mit_shm_attach_fd_request(ORDER, segment, false), &file);
        client.write_all(&mit_shm_create_pixmap_request(ORDER, pixmap, window, segment, 0)).unwrap();
        client.write_all(&request(window, gc, segment, pixmap)).unwrap();
        let whole = refusal(&mut client);
        std::thread::sleep(Duration::from_millis(50));
        rustix::fs::ftruncate(&file, then).unwrap();
        client.write_all(&request(window, gc, segment, pixmap)).unwrap();
        let cut = refusal(&mut client);
        std::thread::sleep(Duration::from_millis(50));
        assert!(served(ORDER, &mut client));
        assert_eq!(rustix::fs::fstat(&file).unwrap().st_size as u64, then, "nobody grew it back");
        [whole, cut]
    }

    fn put_image(window: u32, gc: u32, segment: u32, _: u32) -> Vec<u8> {
        mit_shm_put_image_request(ORDER, window, gc, segment, 0)
    }

    #[test]
    fn drawing_from_a_shared_memory_file_the_client_cut_short() {
        for (name, then, expected) in [
            ("shm-whole", IMAGE, None),
            ("shm-inside", IMAGE / 2, Some((BAD_ACCESS, X_MIT_SHM_MAJOR_OPCODE, X_MIT_SHM_PUT_IMAGE_MINOR_OPCODE))),
            ("shm-empty", 0, Some((BAD_ACCESS, X_MIT_SHM_MAJOR_OPCODE, X_MIT_SHM_PUT_IMAGE_MINOR_OPCODE))),
        ] {
            let (refusals, _, outcome) = beside_a_bystander(name, |path| twice(path, then, put_image));
            assert_eq!(refusals, [None, expected], "{name}");
            assert_eq!(outcome, Ok(()), "{name}");
        }
    }

    #[test]
    fn reading_back_into_a_shared_memory_file_the_client_cut_short() {
        for (name, then, expected) in [
            ("shm-get-whole", IMAGE, None),
            ("shm-get-inside", 1000, Some((BAD_ACCESS, X_MIT_SHM_MAJOR_OPCODE, X_MIT_SHM_GET_IMAGE_MINOR_OPCODE))),
            ("shm-get-empty", 0, Some((BAD_ACCESS, X_MIT_SHM_MAJOR_OPCODE, X_MIT_SHM_GET_IMAGE_MINOR_OPCODE))),
        ] {
            let get = |_, _, segment, pixmap| mit_shm_get_image_request(ORDER, pixmap, segment, 0);
            let (refusals, _, outcome) = beside_a_bystander(name, |path| twice(path, then, get));
            assert_eq!(refusals, [None, expected], "{name}");
            assert_eq!(outcome, Ok(()), "{name}");
        }
    }

    /// The pixels are copied after the request, so no error can name it.
    #[test]
    fn presenting_a_pixmap_in_a_shared_memory_file_the_client_cut_short() {
        for (name, then) in [("shm-present-whole", IMAGE), ("shm-present-cut", 1000)] {
            let present = |window: u32, _, _, pixmap: u32| {
                present_pixmap_request(ORDER, XResourceId::new(window.into(), 1), XResourceId::new(pixmap.into(), 1), 1)
            };
            let (refusals, _, outcome) = beside_a_bystander(name, |path| twice(path, then, present));
            assert_eq!(refusals, [None, None], "{name}");
            assert_eq!(outcome, Ok(()), "{name}");
        }
    }

    const BAD_ALLOC: u8 = 11;

    fn pixmap_from(pixmap: u32, window: u32) -> Vec<u8> {
        dri3_pixmap_from_buffer_request(ORDER, pixmap, window, 32 * 32 * 4, 32, 32, 32 * 4, 24, 32)
    }

    /// Runs `body` in a process of its own that may have few files open.
    fn with_few_descriptors(name: &str, body: impl FnOnce()) {
        const CHILD: &str = "SOPHIA_FEW_DESCRIPTORS";
        if std::env::var_os(CHILD).is_some() {
            // Spent here, so that no connection undoes the lower limit.
            raise_descriptor_limit();
            let maximum = rustix::process::getrlimit(rustix::process::Resource::Nofile).maximum;
            let limit = rustix::process::Rlimit { current: Some(256), maximum };
            rustix::process::setrlimit(rustix::process::Resource::Nofile, limit).unwrap();
            return body();
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("service_enders::{name}"), "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&child.stderr));
    }

    /// Sends `request` with a new name each time until one is refused, then
    /// checks that its client and a newcomer are still served.
    fn until_refused(path: &Path, descriptor: &OwnedFd, request: impl Fn(u32, u32) -> Vec<u8>) -> (u32, Option<(u8, u8, u8)>) {
        let (mut client, base) = connected(path, ORDER);
        let window = base + 1;
        client.write_all(&create_window_request(ORDER, window, 0, 0, 32, 32)).unwrap();
        let refused = (0..400).find_map(|kept| {
            send_with(&client, &request(base + 2 + kept, window), descriptor);
            refusal(&mut client).map(|refusal| (kept, refusal))
        });
        assert!(served(ORDER, &mut client));
        assert!(served(ORDER, &mut connected(path, ORDER).0));
        refused.map_or((400, None), |(kept, refusal)| (kept, Some(refusal)))
    }

    /// Every descriptor a client has the service keep counts, whatever for.
    #[test]
    fn a_client_cannot_use_up_the_descriptors() {
        with_few_descriptors("a_client_cannot_use_up_the_descriptors", || {
            let fence = sophia_xshmfence::allocate().unwrap();
            let buffer = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
            let file = memory_file(MemfdFlags::ALLOW_SEALING, IMAGE);
            let outcomes = [
                ("fences", X_DRI3_MAJOR_OPCODE, X_DRI3_FENCE_FROM_FD_MINOR_OPCODE, beside_a_bystander("many-fences", |path| {
                    until_refused(path, &fence, |name, window| dri3_fence_from_fd_request(ORDER, window, name, false))
                })),
                ("pixmaps", X_DRI3_MAJOR_OPCODE, X_DRI3_PIXMAP_FROM_BUFFER_MINOR_OPCODE, beside_a_bystander("many-pixmaps", |path| {
                    until_refused(path, &buffer, pixmap_from)
                })),
                ("segments", X_MIT_SHM_MAJOR_OPCODE, X_MIT_SHM_ATTACH_FD_MINOR_OPCODE, beside_a_bystander("many-segments", |path| {
                    until_refused(path, &file, |name, _| mit_shm_attach_fd_request(ORDER, name, false))
                })),
            ];
            for (what, major, minor, ((kept, refusal), _, outcome)) in outcomes {
                assert!(kept > 100, "{what}: only {kept} kept");
                assert_eq!(refusal, Some((BAD_ALLOC, major, minor)), "{what}");
                assert_eq!(outcome, Ok(()), "{what}");
            }
        });
    }

    #[test]
    fn a_pixmap_name_already_in_use_is_refused_and_registers_nothing() {
        let buffer = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
        let (refusals, _, outcome) = beside_a_bystander("pixmap-twice", |path| {
            let (mut client, base) = connected(path, ORDER);
            client.write_all(&create_window_request(ORDER, base + 1, 0, 0, 32, 32)).unwrap();
            [(); 2].map(|()| {
                send_with(&client, &pixmap_from(base + 2, base + 1), &buffer);
                refusal(&mut client)
            })
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(refusals.map(|refusal| refusal.is_some()), [false, true]);
    }

    /// Another client's longest wait while one Present of a 1080p image from
    /// the client's own file runs, its update area `areas` full images.
    fn longest_wait(path: &Path, areas: usize) -> Duration {
        let (mut client, base) = connected(path, ORDER);
        let (mut other, _) = connected(path, ORDER);
        let [window, segment, pixmap, region] = [1, 2, 3, 4].map(|n| base + n);
        client.write_all(&create_window_request(ORDER, window, 0, 0, 1920, 1080)).unwrap();
        send_with(&client, &mit_shm_attach_fd_request(ORDER, segment, false), &memory_file(MemfdFlags::empty(), 1920 * 1080 * 4));
        let mut create = mit_shm_create_pixmap_request(ORDER, pixmap, window, segment, 0);
        create[12..14].copy_from_slice(&1920u16.to_le_bytes());
        create[14..16].copy_from_slice(&1080u16.to_le_bytes());
        client.write_all(&create).unwrap();
        let whole = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        client.write_all(&xfixes_create_region_request(ORDER, region, &vec![whole; areas])).unwrap();
        let mut present = present_pixmap_request(ORDER, XResourceId::new(window.into(), 1), XResourceId::new(pixmap.into(), 1), 1);
        present[20..24].copy_from_slice(&region.to_le_bytes());
        assert_eq!(refusal(&mut client), None);
        client.write_all(&present).unwrap();
        let began = std::time::Instant::now();
        let mut longest = Duration::ZERO;
        while began.elapsed() < Duration::from_millis(500) {
            let asked = std::time::Instant::now();
            assert!(served(ORDER, &mut other));
            longest = longest.max(asked.elapsed());
        }
        assert_eq!(refusal(&mut client), None, "the Present itself is legal");
        longest
    }

    /// It used to wait for 2,048 copies of the image (t437).
    #[test]
    fn a_present_that_names_the_same_area_again_and_again_keeps_nobody_waiting() {
        let ((once, often), _, outcome) =
            beside_a_bystander("areas", |path| (longest_wait(path, 1), longest_wait(path, 2048)));
        assert_eq!(outcome, Ok(()));
        assert!(often < once * 4 + Duration::from_millis(150), "one area {once:?}, 2,048 areas {often:?}");
    }
}
