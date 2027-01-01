// Run by tools/probes/t461/linux/pull/applications.sh. All three programs are
// unmodified --native clients. Only the policy, layout and display are supplied.
#[test]
fn native_colour_clients() {
    let parent = super::image_budget::ImageBudget::new(super::image_budget::ALL_APPLICATIONS_BYTES);
    for (client, group) in [
        ("colour-c", "/cg/lab/p1"),
        ("colour-rs", "/cg/lab/p2"),
        ("focus", "/cg/lab/p3"),
    ] {
        let prior = parent.used();
        exercise_colour(client, group, &parent);
        assert_eq!(parent.used(), prior + 765_952);
        println!("native-colour client={client} frames=2 retired=1 source=765952");
    }
}

fn exercise_colour(client: &str, group: &str, parent: &super::image_budget::ImageBudget) {
    use super::native_windows::NativeWindows;
    use sha2::{Digest, Sha256};
    use sophia_protocol::{
        AuthorityClientControlCommand, AuthorityControlCommand, AuthorityControlOutcome, Rect,
        Size, TransactionId, pixel_ring::PresentedResult,
    };
    use std::sync::atomic::Ordering;

    let old_epoch = super::images::DRAINED.load(Ordering::Acquire);
    let Launched {
        mut f,
        mut running,
        linked,
        engine,
        account,
        deadline,
        ..
    } = launch_colour(client, group, parent);
    let mut queue = sophia_engine::WindowImageQueue::new(engine);
    let mut native = NativeWindows::default();
    let initial = Rect {
        x: 10,
        y: 20,
        width: 540,
        height: 352,
    };
    let resized = Rect {
        width: 480,
        height: 300,
        ..initial
    };
    let mut owner = None;
    let (mut count, mut closed, mut asked) = (0, 0, false);
    let mut held = None;
    let mut exited = false;
    let control = |native: &mut NativeWindows, client, command| {
        let ack = native.control(AuthorityClientControlCommand { client, command });
        assert_eq!(
            ack.acknowledgement.outcome,
            AuthorityControlOutcome::Delivered
        );
    };
    while !exited || closed == 0 {
        assert!(
            Instant::now() < deadline,
            "{client} frames={count} close={asked} retired={closed} exit={exited}"
        );
        f.auth.tick();
        while let Ok(link) = linked.try_recv() {
            native.connect(link);
        }
        let turn = native.turn(initial);
        for batch in turn.batches {
            let id = batch.client.unwrap();
            assert!(batch.admission.is_some());
            for intent in batch.presentation_intents {
                let surface = intent.surface;
                assert!(owner.replace((id, surface)).is_none());
                queue.open(surface);
                control(
                    &mut native,
                    id,
                    AuthorityControlCommand::AdmitSurface {
                        transaction: batch.transaction,
                        surface,
                        geometry: initial,
                    },
                );
            }
            for surface in batch.removed_surfaces {
                assert!(asked, "window disconnected before CloseRequested");
                assert_eq!(owner, Some((id, surface)));
                queue.close(surface);
                closed += 1;
            }
        }
        for (surface, image) in turn.accepted {
            let (id, expected) = owner.unwrap();
            assert_eq!(surface, expected);
            count += 1;
            let place = [initial, resized][count - 1];
            assert_eq!(image.layout().frame, count as u64);
            assert_eq!(
                image.layout().size,
                Size {
                    width: place.width,
                    height: place.height
                }
            );
            assert_eq!(
                image.bytes().len(),
                (place.width * place.height * 4) as usize
            );
            if client == "focus" {
                // The same two default-model draws rendered independently
                // into ordinary byte arrays, before launching Session.
                let digest = [
                    "8876aa03f592702f152f362222ad32903c00c8ca07384c3ced13261b1c67f976",
                    "96037bf67eb803817067982e0b13d8129a57bd9582aa7ac72e4bcbc74751dae4",
                ];
                assert_eq!(
                    format!("{:x}", Sha256::digest(image.bytes())),
                    digest[count - 1]
                );
            } else {
                assert!(
                    image
                        .bytes()
                        .chunks_exact(4)
                        .all(|p| p == [0x21, 0x48, 0xa5, 255])
                );
            }
            queue.accept(image).unwrap();
            let used = queue.use_next(surface, true).unwrap();
            queue.shown(used.image.id()).unwrap();
            native.presented(
                surface,
                count as u64,
                PresentedResult::Shown {
                    time_usec: 1,
                    refresh_count: 1,
                },
                true,
            );
            if count == 1 {
                held = Some((Sha256::digest(used.image.bytes()), used.image));
                control(
                    &mut native,
                    id,
                    AuthorityControlCommand::ConfigureSurface {
                        transaction: TransactionId::from_raw(2),
                        surface,
                        geometry: resized,
                    },
                );
            }
        }
        if !asked && count == 2 && super::images::DRAINED.load(Ordering::Acquire) != old_epoch {
            let (id, surface) = owner.unwrap();
            control(
                &mut native,
                id,
                AuthorityControlCommand::CloseSurface {
                    transaction: TransactionId::from_raw(3),
                    surface,
                },
            );
            asked = true;
        }
        if !exited {
            let supervisor = running.supervisor.as_mut().unwrap();
            supervisor.poll().unwrap();
            if let Some(status) = supervisor.take_exit_status() {
                assert!(status.success(), "{client} exit {status:?}, frames={count}");
                exited = true;
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!((count, closed), (2, 1));
    drop(running);
    f.reclaimed();
    let drain = |expected| {
        while account.used() != expected {
            assert!(
                Instant::now() < deadline,
                "debit {} expected {expected}",
                account.used()
            );
            account.check_disposals();
            assert_eq!(account.take_disposal_fault(), None);
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    drain(2 * 765_952);
    let (before, held) = held.unwrap();
    assert_eq!(held.bytes().len(), 540 * 352 * 4);
    assert_eq!(Sha256::digest(held.bytes()), before);
    drop(held);
    drain(765_952);
}

struct Launched {
    f: Fixture,
    running: RunningNamespaceClient,
    linked: std::sync::mpsc::Receiver<ApplicationLink>,
    engine: sophia_runtime::EngineInstance,
    account: super::image_budget::ImageBudget,
    max_slot_bytes: u64,
    deadline: Instant,
}

/// Starts an unmodified client with the grant of a real launch, in `group`.
fn launch_colour(client: &str, group: &str, parent: &super::image_budget::ImageBudget) -> Launched {
    use super::image_service::ImageHost;
    use super::reviewed_programs::ReviewedPrograms;
    use sha2::{Digest, Sha256};

    let mut f = Fixture::new();
    f.service = NamespaceLaunchService::new(f.service.registry.clone(), f.root.clone())
        .limit_native(NativeLimits::open("/cg/lab".into()));
    let deadline = Instant::now() + LIMIT;
    let exe = PathBuf::from("/usr/bin").join(client);
    let digest = Sha256::digest(std::fs::read(&exe).unwrap()).into();
    let engine = sophia_runtime::EngineInstance::next().unwrap();
    let mut host = ImageHost::for_session(engine, ReviewedPrograms::new(&[digest])).unwrap();
    host.account = parent.clone();
    let host = host.for_entry().for_launch(&exe).unwrap();
    assert_eq!(host.grant.version(), 19);
    let account = host.account.clone();
    let max_slot_bytes = host.grant.channel().max_slot_bytes;
    let launch = ProcessLaunchSpec::new(&exe)
        .arg("--native")
        .protection_domain(
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient]).unwrap(),
        );
    let (mut running, reference) = start(&mut f, launch, deadline);
    let pid = running.peer_id().unwrap();
    let limit = running.slot.as_ref().unwrap().limit.as_ref().unwrap();
    limit.check(pid).unwrap();
    t461_slot::groups::member(group, pid);
    assert!(limit.check(running.process_id().unwrap()).is_err());
    assert!(limit.check(std::process::id()).is_err());
    let (links, linked) = std::sync::mpsc::channel();
    let windows = ApplicationWindows {
        recipe: client.into(),
        images: ImagePath::Unproved,
        links,
        keymap: Arc::from(&b"map"[..]),
        host: Some(host),
    };
    running
        .serve_application(&reference, windows, f.wake.notifier())
        .unwrap();
    Launched {
        f,
        running,
        linked,
        engine,
        account,
        max_slot_bytes,
        deadline,
    }
}

// Run by applications.sh --agent-windows. What the clients were told is in
// their own COLOUR lines, which applications_check.py reads.
include!("native_size_clients.rs");
