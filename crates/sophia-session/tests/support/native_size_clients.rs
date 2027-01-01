/// Half of a 2560x1440 output. Its 7,069,344 bytes are above the 4 MiB grant.
const OVERSIZED: (i32, i32) = (1266, 1396);
const FIRST: (i32, i32) = (540, 352);
const SMALLER: (i32, i32) = (480, 300);
/// What the one source of a window that drew keeps after its client has exited.
const SOURCE: u64 = 765_952;

#[test]
fn native_size_clients() {
    let parent = super::image_budget::ImageBudget::new(super::image_budget::ALL_APPLICATIONS_BYTES);
    let clients = ["colour-c", "colour-rs"];
    // The resizes first, so that a silent first refusal does not hide them.
    for (client, group) in clients.into_iter().zip(["/cg/lab/p1", "/cg/lab/p2"]) {
        let frames = exercise_size(client, group, &parent, FIRST, SOURCE);
        assert_eq!(frames, [FIRST, FIRST, SMALLER], "{client}");
    }
    for (client, group) in clients.into_iter().zip(["/cg/lab/p3", "/cg/lab/p4"]) {
        let frames = exercise_size(client, group, &parent, OVERSIZED, 0);
        assert!(frames.is_empty(), "{client} drew {frames:?}");
    }
    assert_eq!(parent.used(), 2 * SOURCE);
}

/// Gives the first size. A window that draws is then given the oversized one
/// and a key press, then the smaller one, and is asked to close. Returns the
/// size of each accepted frame.
fn exercise_size(
    client: &str,
    group: &str,
    parent: &super::image_budget::ImageBudget,
    first: (i32, i32),
    retained: u64,
) -> Vec<(i32, i32)> {
    use super::native_windows::NativeWindows;
    use sophia_protocol::{
        AuthorityClientControlCommand, AuthorityControlCommand, AuthorityRoutedInputMode, DeviceId,
        InputEventKind, Point, Rect, RoutedInputRequest, SeatId, TransactionId,
        pixel_ring::PresentedResult,
    };

    let rect = |(width, height)| Rect {
        x: 10,
        y: 20,
        width,
        height,
    };
    let (width, height) = first;
    // Before the launch, because the client reports as soon as it runs.
    println!("native-size start client={client} first={width}x{height}");
    let Launched {
        mut f,
        mut running,
        linked,
        engine,
        account,
        max_slot_bytes,
        deadline,
    } = launch_colour(client, group, parent);
    let mut queue = sophia_engine::WindowImageQueue::new(engine);
    let mut native = NativeWindows::default();
    let (mut owner, mut frames, mut ended, mut exited) = (None, Vec::new(), false, false);
    while !exited || !ended {
        assert!(
            Instant::now() < deadline,
            "nobody told {client}: first {first:?}, frames {frames:?}, ended {ended}, exited {exited}"
        );
        f.auth.tick();
        while let Ok(link) = linked.try_recv() {
            native.connect(link);
        }
        let turn = native.turn(rect(FIRST));
        for batch in turn.batches {
            for intent in batch.presentation_intents {
                let (id, surface) = (batch.client.unwrap(), intent.surface);
                assert!(owner.replace(id).is_none(), "one window");
                queue.open(surface);
                // How Session answers an oversized size is not settled here.
                native.control(AuthorityClientControlCommand {
                    client: id,
                    command: AuthorityControlCommand::AdmitSurface {
                        transaction: batch.transaction,
                        surface,
                        geometry: rect(first),
                    },
                });
            }
            for surface in batch.removed_surfaces {
                queue.close(surface);
                assert!(!std::mem::replace(&mut ended, true), "it ends once");
                assert!(
                    matches!(frames.len(), 0 | 3),
                    "{client} lost a window that drew {frames:?}"
                );
            }
        }
        for (surface, image) in turn.accepted {
            let (frame, size) = (image.layout().frame, image.layout().size);
            frames.push((size.width, size.height));
            // The key press changes the colour, so the second frame is a new one.
            let colour = if frames.len() == 1 {
                [0x21, 0x48, 0xa5, 255]
            } else {
                [0xce, 0x85, 0x17, 255]
            };
            assert_eq!(image.bytes().len(), (size.width * size.height * 4) as usize);
            assert!(image.bytes().chunks_exact(4).all(|pixel| pixel == colour));
            queue.accept(image).unwrap();
            let used = queue.use_next(surface, true).unwrap();
            queue.shown(used.image.id()).unwrap();
            let result = PresentedResult::Shown {
                time_usec: 1,
                refresh_count: 1,
            };
            native.presented(surface, frame, result, true);
            let transaction = TransactionId::from_raw(1 + frames.len() as u64);
            let resize = |size| AuthorityControlCommand::ConfigureSurface {
                transaction,
                surface,
                geometry: rect(size),
            };
            let commands = match frames.len() {
                1 => vec![
                    resize(OVERSIZED),
                    AuthorityControlCommand::FocusSurface {
                        transaction,
                        surface,
                    },
                ],
                2 => vec![resize(SMALLER)],
                _ => vec![AuthorityControlCommand::CloseSurface {
                    transaction,
                    surface,
                }],
            };
            for command in commands {
                let client = owner.unwrap();
                native.control(AuthorityClientControlCommand { client, command });
            }
            if frames.len() == 1 {
                for pressed in [true, false] {
                    let key = RoutedInputRequest {
                        serial: 1,
                        seat: SeatId::from_raw(1),
                        device: DeviceId::from_raw(1),
                        time_msec: 0,
                        target_surface: surface,
                        global_position: Point::default(),
                        local_position: Point::default(),
                        // Space changes the colour.
                        kind: InputEventKind::Key {
                            keycode: 57,
                            pressed,
                        },
                    };
                    let mut inputs = native.inputs.borrow_mut();
                    assert!(inputs.route(&key, AuthorityRoutedInputMode::Deliver));
                }
            }
        }
        if !exited {
            let supervisor = running.supervisor.as_mut().unwrap();
            supervisor.poll().unwrap();
            if let Some(status) = supervisor.take_exit_status() {
                assert!(
                    status.success(),
                    "{client} exit {status:?}, frames {frames:?}"
                );
                exited = true;
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    drop((running, queue, native));
    f.reclaimed();
    while account.used() != retained {
        assert!(
            Instant::now() < deadline,
            "{client} is charged {}, expected {retained}",
            account.used()
        );
        account.check_disposals();
        assert_eq!(account.take_disposal_fault(), None);
        std::thread::sleep(Duration::from_millis(1));
    }
    println!(
        "native-size end client={client} slot={max_slot_bytes} frames={} charged={}",
        frames.len(),
        account.used()
    );
    frames
}
