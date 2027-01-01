//! A size above the image grant, as the layout gives one on a large output. No
//! Configure may carry it. A window without a first size ends and is told so. One
//! that draws already keeps drawing at the size it has.
use super::super::images::tests::{SIZE, SMALLER, grant, refused_a_size};
use super::super::native_windows::NativeWindows;
use super::*;
use sophia_9p_authority::windows::PixelGrant;
use sophia_protocol::pixel_ring::{Channel, PresentedResult};
use sophia_protocol::{
    AuthorityClientControlCommand, AuthorityControlCommand, Rect, TransactionId,
};

/// The limit of a pull grant.
const SLOT: u64 = 4 << 20;
/// Half of a 2560x1440 output, which takes 7,069,344 bytes.
const OVERSIZED: (u32, u32) = (1266, 1396);

fn rect((width, height): (u32, u32)) -> Rect {
    Rect {
        x: 10,
        y: 20,
        width: width as i32,
        height: height as i32,
    }
}

/// Runs `child` with a window placed at `first`. After each accepted frame the
/// layout gives the next of `resizes`. The application hears of the frame
/// only behind that, so its next frame shows what the resize did. Gives the sizes
/// of the accepted frames, and how many there were when the window ended.
fn run(child: &str, first: (u32, u32), resizes: &[(u32, u32)]) -> (Vec<(i32, i32)>, usize) {
    let mut f = Fixture::new();
    // Each parallel test compiles a different child into its bootstrap.
    let (_bootstrap, launch) = window_child(&format!("recipe-sizes-{child}"), child);
    let deadline = Instant::now() + LIMIT;
    let (mut running, reference) = start(&mut f, launch, deadline);
    let (links, linked) = std::sync::mpsc::channel();
    let engine = sophia_runtime::EngineInstance::next().unwrap();
    let mut host = image_host(engine);
    host.grant = PixelGrant::new(Channel {
        max_slot_bytes: SLOT,
        ..*grant().channel()
    })
    .unwrap();
    let account = host.account.clone();
    let windows = ApplicationWindows {
        recipe: "demo".into(),
        images: ImagePath::Unproved,
        links,
        keymap: Arc::from(&b"map"[..]),
        host: Some(host),
    };
    running
        .serve_application(&reference, windows, f.wake.notifier())
        .unwrap();
    let mut queue = sophia_engine::WindowImageQueue::new(engine);
    let mut native = NativeWindows::default();
    let (mut owner, mut frames, mut ended, mut exited) = (None, Vec::new(), None, false);
    while !exited || ended.is_none() {
        assert!(
            Instant::now() < deadline,
            "nobody was told: frames {frames:?}, ended {ended:?}, exited {exited}"
        );
        f.auth.tick();
        if let Ok(link) = linked.try_recv() {
            native.connect(link);
        }
        let turn = native.turn(rect(SIZE));
        for batch in turn.batches {
            for intent in batch.presentation_intents {
                queue.open(intent.surface);
                owner = batch.client;
                native.control(AuthorityClientControlCommand {
                    client: owner.unwrap(),
                    command: AuthorityControlCommand::AdmitSurface {
                        transaction: batch.transaction,
                        surface: intent.surface,
                        geometry: rect(first),
                    },
                });
            }
            for surface in batch.removed_surfaces {
                queue.close(surface);
                assert!(ended.replace(frames.len()).is_none(), "it ends once");
            }
        }
        for (surface, image) in turn.accepted {
            let (frame, size) = (image.layout().frame, image.layout().size);
            queue.accept(image).unwrap();
            let used = queue.use_next(surface, true).unwrap();
            queue.shown(used.image.id()).unwrap();
            if let Some(&size) = resizes.get(frames.len()) {
                // What the layout is answered is not settled here.
                native.control(AuthorityClientControlCommand {
                    client: owner.unwrap(),
                    command: AuthorityControlCommand::ConfigureSurface {
                        transaction: TransactionId::from_raw(2),
                        surface,
                        geometry: rect(size),
                    },
                });
            }
            frames.push((size.width, size.height));
            let result = PresentedResult::Shown {
                time_usec: 1,
                refresh_count: 1,
            };
            native.presented(surface, frame, result, true);
        }
        if !exited {
            let supervisor = running.supervisor.as_mut().unwrap();
            supervisor.poll().unwrap();
            if let Some(status) = supervisor.take_exit_status() {
                assert!(status.success(), "{status:?}, frames {frames:?}");
                exited = true;
            }
        }
    }
    if frames.is_empty() {
        assert_eq!(account.used(), 0, "refused window kept an image charge");
    }
    drop((running, queue));
    f.reclaimed();
    (frames, ended.unwrap())
}

#[test]
fn a_window_whose_first_size_is_above_the_grant_is_told_that_it_ended() {
    let child = "native_window_sizes::recipe_refused_child";
    assert_eq!(run(child, OVERSIZED, &[]), (Vec::new(), 0));
}

#[test]
#[ignore = "parent launches this application through the recipe scheduler"]
fn recipe_refused_child() {
    let admitted = log_in();
    refused_a_size(admitted.role, admitted.root);
}

/// A neighbour closes, and the layout gives its room to a window that draws.
#[test]
fn a_drawing_window_outlives_a_resize_above_the_grant() {
    let (size, smaller) = (rect(SIZE), rect(SMALLER));
    let drawn = [size, size, smaller].map(|at| (at.width, at.height));
    assert_eq!(
        run("recipe_frame_child", SIZE, &[OVERSIZED, SMALLER]),
        (drawn.to_vec(), 3)
    );
}
