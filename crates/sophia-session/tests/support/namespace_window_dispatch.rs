//! An application's window files through the real recipe launch and login. No
//! host has a proved pixel path, so the application is refused its window.
#![cfg(test)]
use super::*;
use sophia_9p_authority::windows::{ImagePath, LinkEnded};
use sophia_9p_client::pipeline::{Pipeline, PipelineError, Reply};
use sophia_9p_client::records::{Fid, Tag};
use sophia_protocol::application_files::{AppReply, AppRequest, CreateRefusal};
#[cfg(target_os = "linux")]
use std::os::fd::AsFd;
use std::os::fd::AsRawFd;

const LIMIT: Duration = Duration::from_secs(10);

/// Moves the login channel to standard input, where the test programs want it.
struct Bootstrap(PathBuf);
impl Bootstrap {
    fn build(name: &str, define: &str) -> Self {
        let executable = std::env::current_exe().unwrap();
        let path = executable.with_file_name(format!("{name}-bootstrap-{}", std::process::id()));
        let status = std::process::Command::new("/usr/bin/cc")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-O2", define])
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/support/lock_rust_bootstrap.c"
            ))
            .arg("-o")
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        Self(path)
    }
}
impl Drop for Bootstrap {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Starts `launch` with a native recipe and waits until it runs. The reference
/// names its application endpoint.
fn start(
    f: &mut Fixture,
    launch: ProcessLaunchSpec,
    deadline: Instant,
) -> (RunningNamespaceClient, ServiceReference) {
    start_with(
        f,
        launch,
        deadline,
        #[cfg(t461_slot)]
        None,
    )
}
fn start_with(
    f: &mut Fixture,
    launch: ProcessLaunchSpec,
    deadline: Instant,
    #[cfg(t461_slot)] guest: Option<(&str, std::os::fd::OwnedFd)>,
) -> (RunningNamespaceClient, ServiceReference) {
    std::fs::write(
        f.root.join("recipe"),
        "namespace-recipe 1\nmount application roles/application\n",
    )
    .unwrap();
    let mut request = f.request();
    let mut policy = request.recipe.policy().clone();
    policy.profile = NamespaceRecipeProfile::Native;
    request.recipe = LoadedNamespaceRecipe::load(&policy, &f.root)
        .unwrap()
        .into();
    let mut endpoint = request.approved.remove("inspection").unwrap();
    endpoint.service.interface = "application".into();
    endpoint.audience = 8;
    let reference = endpoint.service.clone();
    request.approved.insert("application".into(), endpoint);
    request.launch = launch;
    let coordinator = &mut f.auth.coordinator;
    let wake = f.wake.notifier();
    let now = Instant::now();
    #[cfg(not(t461_slot))]
    let pending = f.service.start(request, coordinator, wake, now);
    #[cfg(t461_slot)]
    let pending = if let Some((group, pipe)) = guest {
        use sophia_linux_peer::launch_limit::{LaunchLimit, Limits};
        request.pipes = Some([std::fs::File::open("/dev/null").unwrap().into(), pipe]);
        let limit = LaunchLimit::reserve(
            "/cg/lab".as_ref(),
            group.strip_prefix("/cg/lab/").unwrap(),
            Limits {
                memory: 512 << 20,
                tasks: 64,
            },
            Limits {
                memory: 32 << 20,
                tasks: 6,
            },
        )
        .unwrap();
        f.service
            .start_limited(request, coordinator, wake, now, limit)
    } else {
        f.service.start(request, coordinator, wake, now)
    };
    let mut pending = pending.unwrap();
    loop {
        assert!(Instant::now() < deadline, "application startup deadline");
        f.auth.tick();
        if let Some(running) = pending
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            return (running, reference);
        }
    }
}

/// A client library's own program, built elsewhere: it logs in, asks for a
/// window twice, is refused each time, and ends well. The SDK's peers want their
/// login channel on standard input. A program that finds it by itself is started
/// as it is, with the argument in SOPHIA_APPLICATION_PEER_ARGUMENT.
#[test]
#[ignore = "requires SOPHIA_APPLICATION_PEER, a separately built SDK client"]
fn a_separate_client_library_logs_in_and_is_refused_a_window() {
    let peer = PathBuf::from(std::env::var_os("SOPHIA_APPLICATION_PEER").unwrap());
    let mut f = Fixture::new();
    let deadline = Instant::now() + LIMIT;
    let bootstrap = Bootstrap::build("client-library", "-DSOPHIA_TEST_EXTERNAL_PEER");
    let launch = match std::env::var_os("SOPHIA_APPLICATION_PEER_ARGUMENT") {
        Some(argument) => ProcessLaunchSpec::new(&peer).arg(argument),
        None => ProcessLaunchSpec::new(&bootstrap.0)
            .arg(&peer)
            .arg("unused")
            .arg("unused"),
    }
    .protection_domain(
        ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
            .unwrap()
            .path(ProtectionPath::read_only(&peer))
            .unwrap(),
    );
    let (mut running, reference) = start(&mut f, launch, deadline);
    let (links, linked) = std::sync::mpsc::channel();
    let windows = ApplicationWindows {
        recipe: "demo".into(),
        images: ImagePath::Unproved,
        links,
        keymap: Arc::from(&b"map"[..]),
        #[cfg(target_os = "linux")]
        host: None,
    };
    running
        .serve_application(&reference, windows, f.wake.notifier())
        .unwrap();
    loop {
        assert!(Instant::now() < deadline, "the client ends");
        f.auth.tick();
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(status.success(), "{status:?}");
            break;
        }
    }
    let mut link = linked.try_recv().expect("the client logged in");
    drop(running);
    assert_eq!(link.input.notice(), Err(LinkEnded));
    f.reclaimed();
}

#[test]
fn a_launched_application_logs_in_is_refused_a_window_and_loses_access_on_revocation() {
    let mut f = Fixture::new();
    let executable = std::env::current_exe().unwrap();
    let bootstrap = Bootstrap::build(
        "recipe-window",
        "-DSOPHIA_TEST_CHILD=\"namespace_launch::tests::window_dispatch::recipe_window_child\"",
    );
    let reports = f.root.join("reports");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&reports)
        .unwrap();
    let report = reports.join("progress");
    let launch = ProcessLaunchSpec::new(&bootstrap.0)
        .arg(&executable)
        .arg("unused")
        .arg(&report)
        .protection_domain(
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
                .unwrap()
                .path(ProtectionPath::read_only(&executable))
                .unwrap()
                .path(ProtectionPath::read_write(&reports))
                .unwrap(),
        );
    let deadline = Instant::now() + LIMIT;
    let (mut running, reference) = start(&mut f, launch, deadline);
    let (links, linked) = std::sync::mpsc::channel();
    let windows = ApplicationWindows {
        recipe: "demo".into(),
        images: ImagePath::Unproved,
        links,
        keymap: Arc::from(&b"map"[..]),
        #[cfg(target_os = "linux")]
        host: None,
    };
    let mut other = reference.clone();
    other.interface = "portal-client".into();
    assert!(
        running
            .serve_application(&other, windows.clone(), f.wake.notifier())
            .is_err()
    );
    running
        .serve_application(&reference, windows, f.wake.notifier())
        .unwrap();
    while std::fs::read_to_string(&report).ok().as_deref() != Some("waiting\n") {
        assert!(
            Instant::now() < deadline,
            "the application waits for a reply"
        );
        f.auth.tick();
        assert!(
            running
                .poll(&f.auth.coordinator, Instant::now())
                .unwrap()
                .is_none()
        );
    }
    let mut link = linked.try_recv().expect("one link for the connection");
    assert_eq!(link.input.notice(), Ok(None));
    running.names.as_mut().unwrap().revoke_grants();
    loop {
        assert!(Instant::now() < deadline, "the application ends");
        f.auth.tick();
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(status.success());
            break;
        }
    }
    assert_eq!(std::fs::read_to_string(&report).unwrap(), "revoked\n");
    drop(running);
    assert_eq!(link.input.notice(), Err(LinkEnded));
    assert!(linked.try_recv().is_err(), "and no other");
    f.reclaimed();
}

/// A native application drops its connection, and is still busy.
#[test]
fn a_disconnected_application_has_no_access_and_a_bounded_time_to_exit() {
    const PROGRAM: &str = r#"
        while [ ! -e "$0/disconnect" ]; do sleep 0.01; done
        fd=$SOPHIA_LAUNCH_AUTH_FD; eval "exec $fd>&-"
        while [ ! -e "$0/exit" ]; do sleep 0.01; done
        echo saved > "$0/report"; exit 7"#;
    for exits in [true, false] {
        let mut f = Fixture::new();
        let shared = f.root.join("shared");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&shared)
            .unwrap();
        let launch = ProcessLaunchSpec::new("/usr/bin/bash")
            .arg("--noprofile")
            .arg("--norc")
            .arg("-c")
            .arg(PROGRAM)
            .arg(&shared)
            .protection_domain(
                ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
                    .unwrap()
                    .path(ProtectionPath::read_write(&shared))
                    .unwrap(),
            );
        let deadline = Instant::now() + LIMIT;
        let (mut running, reference) = start(&mut f, launch, deadline);
        let grant = running.endpoints[0].grant.clone();
        let view = running.names.as_ref().unwrap().current().unwrap();
        let roles = std::fs::File::open(view.directory().join("roles")).unwrap();
        let socket = format!("/proc/self/fd/{}/application", roles.as_raw_fd());
        let (links, _linked) = std::sync::mpsc::channel();
        let windows = ApplicationWindows {
            recipe: "demo".into(),
            images: ImagePath::Unproved,
            links,
            keymap: Arc::from(&b"map"[..]),
            #[cfg(target_os = "linux")]
            host: None,
        };
        running
            .serve_application(&reference, windows, f.wake.notifier())
            .unwrap();
        assert!(grant.is_live());
        std::os::unix::net::UnixStream::connect(&socket).unwrap();
        let pid = running.process_id().unwrap();

        std::fs::write(shared.join("disconnect"), "").unwrap();
        let mut now = Instant::now();
        while running.protocol_available() {
            assert!(Instant::now() < deadline, "the disconnect is seen");
            f.auth.tick();
            now = Instant::now();
            assert!(running.poll(&f.auth.coordinator, now).unwrap().is_none());
        }
        assert!(!grant.is_live());
        while std::os::unix::net::UnixStream::connect(&socket).is_ok() {
            assert!(Instant::now() < deadline, "nobody listens any more");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(crate::launch_origin::read_process(pid).is_some());

        let last = now + EXIT_AFTER_DISCONNECT;
        let before = last - Duration::from_millis(1);
        if exits {
            std::fs::write(shared.join("exit"), "").unwrap();
            let status = loop {
                assert!(Instant::now() < deadline, "the application exits");
                f.auth.tick();
                if let Some(status) = running.poll(&f.auth.coordinator, before).unwrap() {
                    break status;
                }
            };
            assert_eq!(status.code(), Some(7));
            let report = std::fs::read_to_string(shared.join("report")).unwrap();
            assert_eq!(report, "saved\n");
        } else {
            assert!(running.poll(&f.auth.coordinator, before).unwrap().is_none());
            let ended = running.poll(&f.auth.coordinator, last).unwrap_err();
            assert_eq!(ended, "application still running after its disconnect");
        }
        drop(running);
        f.reclaimed();
        assert!(crate::launch_origin::read_process(pid).is_none());
    }
}

fn reply(pipe: &mut Pipeline, tag: Tag) -> Reply {
    pipe.wait(tag, Instant::now() + LIMIT).unwrap()
}

fn walk(pipe: &mut Pipeline, root: Fid, name: &[u8]) -> (Reply, Fid) {
    let (tag, fid) = pipe.walk(root, &[name]).unwrap();
    (reply(pipe, tag), fid)
}

fn log_in() -> sophia_launch_client::Authenticated {
    let directory = std::env::var_os(NAMESPACE_DIRECTORY_ENV).unwrap();
    let stdin = std::io::stdin();
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC).unwrap();
    let relay =
        std::os::unix::net::UnixStream::from(rustix::io::fcntl_dupfd_cloexec(&stdin, 3).unwrap());
    let names = sophia_namespace_client::Namespace::open(std::path::Path::new(&directory)).unwrap();
    let mut client = sophia_launch_client::Client::over(
        names.connect("roles/application").unwrap(),
        relay,
        NAMESPACE_CLIENT_UNAME,
        b"application",
    )
    .unwrap();
    let deadline = Instant::now() + LIMIT;
    while !client.ready() {
        assert!(Instant::now() < deadline);
        client.poll().unwrap();
        client.wait_for_io(Duration::from_millis(20)).unwrap();
    }
    client.into_authenticated().unwrap()
}

#[test]
#[ignore = "parent launches this application through the recipe scheduler"]
fn recipe_window_child() {
    let report = std::env::var_os("SOPHIA_TEST_LOCK_REPORT").unwrap();
    let mut admitted = log_in();
    let pipe = &mut admitted.role;

    let absent = walk(pipe, admitted.root, b"pixel-channel-v1").0;
    assert!(matches!(absent, Reply::Error(errno) if errno.0 == 2));
    let (walked, app) = walk(pipe, admitted.root, b"app-v1");
    assert!(matches!(walked, Reply::Walk(qids) if qids.len() == 1));
    let tag = pipe.lopen(app, 2).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Lopen { .. }));

    let create = AppRequest::Create {
        request: 1,
        width: 640,
        height: 480,
    };
    let tag = pipe.write(app, 0, &create.encode().unwrap()).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Write(48)));
    let tag = pipe.read(app, 0, 48).unwrap();
    let Reply::Read(bytes) = reply(pipe, tag) else {
        panic!("an answer to Create");
    };
    assert!(matches!(
        AppReply::decode(&bytes).unwrap(),
        AppReply::Refused {
            request: 1,
            cause: CreateRefusal::NoPixelPath,
            ..
        }
    ));

    let pending = pipe.read(app, 0, 48).unwrap();
    pipe.poll().unwrap();
    std::fs::write(&report, "waiting\n").unwrap();
    match pipe.wait(pending, Instant::now() + LIMIT) {
        Ok(Reply::Error(errno)) => assert_eq!(errno.0, 116),
        Err(PipelineError::Io(
            std::io::ErrorKind::UnexpectedEof
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::BrokenPipe,
        )) => {}
        other => panic!("a revoked read returned {other:?}"),
    }
    std::fs::write(report, "revoked\n").unwrap();
}

#[cfg(target_os = "linux")]
fn window_child(name: &str, test: &str) -> (Bootstrap, ProcessLaunchSpec) {
    let executable = std::env::current_exe().unwrap();
    let define =
        format!("-DSOPHIA_TEST_CHILD=\"namespace_launch::tests::window_dispatch::{test}\"");
    let bootstrap = Bootstrap::build(name, &define);
    let launch = ProcessLaunchSpec::new(&bootstrap.0)
        .arg(&executable)
        .arg("unused")
        .arg("unused")
        .protection_domain(
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
                .unwrap()
                .path(ProtectionPath::read_only(&executable))
                .unwrap(),
        );
    (bootstrap, launch)
}

#[cfg(target_os = "linux")]
fn image_host(engine: sophia_runtime::EngineInstance) -> super::image_service::ImageHost {
    use super::image_budget::{ImageBudget, LAUNCH_ACCOUNT_BYTES};
    super::image_service::ImageHost {
        #[cfg(t461_slot)]
        trial: None,
        grant: super::images::tests::grant(),
        programs: super::reviewed_programs::ReviewedPrograms::new(&[]),
        account: ImageBudget::new(LAUNCH_ACCOUNT_BYTES),
        engine,
        surface: Arc::new(|| sophia_protocol::SurfaceId::new(1, 1)),
    }
}

/// Session's one way out for routed input, to a window of a launched
/// application. The application checks what it heard.
#[cfg(target_os = "linux")]
#[test]
fn a_launched_application_hears_the_keys_and_the_pointer_of_its_window() {
    use super::native_windows::NativeWindows;
    use crate::input_delivery::FrontendInput;
    use sophia_engine::SeatKeySnapshot;
    use sophia_protocol::{
        AuthorityClientControlCommand, AuthorityControlCommand, AuthorityInputDeliveryId,
        AuthorityInputDeliveryOutcome, AuthorityRoutedInput, AuthorityRoutedInputMode,
        AuthorityRoutedInputOrigin, DeviceId, InputEventKind, Point, Rect, RoutedInputRequest,
        SeatId, SurfaceId, TransactionId,
    };

    let mut f = Fixture::new();
    let (_bootstrap, launch) = window_child("recipe-input", "recipe_input_child");
    let deadline = Instant::now() + LIMIT;
    let (mut running, reference) = start(&mut f, launch, deadline);
    let (links, linked) = std::sync::mpsc::channel();
    let windows = ApplicationWindows {
        recipe: "demo".into(),
        images: ImagePath::Unproved,
        links,
        keymap: Arc::from(&b"map"[..]),
        host: Some(image_host(sophia_runtime::EngineInstance::next().unwrap())),
    };
    running
        .serve_application(&reference, windows, f.wake.notifier())
        .unwrap();
    let mut native = NativeWindows::default();
    let (acks, _acks) = std::sync::mpsc::sync_channel(4);
    let (deliveries, settled) = std::sync::mpsc::channel();
    let mut broker =
        sophia_x_authority::XServerFrontendRouteBroker::with_control_and_input_delivery_senders(
            std::num::NonZeroUsize::new(4).unwrap(),
            acks,
            deliveries.clone(),
        );
    let mut input = FrontendInput::new(broker.routed_input_sender());
    let wake = sophia_wake::Wake::new().unwrap();
    input.serve_native_windows(native.inputs.clone(), deliveries, wake.notifier());
    let place = Rect {
        x: 10,
        y: 20,
        width: 64,
        height: 48,
    };
    let window = SurfaceId::new(1, 1);
    let send = |serial, surface, kind| {
        let id = AuthorityInputDeliveryId::from_raw(serial);
        input
            .try_send(AuthorityRoutedInput {
                request: RoutedInputRequest {
                    serial,
                    seat: SeatId::from_raw(1),
                    device: DeviceId::from_raw(1),
                    time_msec: serial,
                    target_surface: surface,
                    global_position: Point { x: 13.0, y: 24.0 },
                    local_position: Point { x: 3.0, y: 4.0 },
                    kind,
                },
                route_lease: None,
                delivery: Some(id),
                mode: AuthorityRoutedInputMode::Deliver,
                origin: AuthorityRoutedInputOrigin::Physical,
                seat_layout: None,
            })
            .unwrap();
        id
    };
    let key = |pressed| InputEventKind::Key {
        keycode: 30,
        pressed,
    };
    let ended = loop {
        assert!(Instant::now() < deadline);
        f.auth.tick();
        if let Ok(link) = linked.try_recv() {
            native.connect(link);
        }
        for batch in native.turn(place).batches {
            let [intent] = batch.presentation_intents[..] else {
                continue;
            };
            assert_eq!(intent.surface, window);
            let transaction = TransactionId::from_raw(1);
            // Shift is up again before the layout has moved the focus.
            let shift = SeatKeySnapshot {
                modifiers: 1,
                group: 0,
            };
            input.keyboard(5, shift);
            input.keyboard(6, SeatKeySnapshot::default());
            for command in [
                AuthorityControlCommand::AdmitSurface {
                    transaction,
                    surface: window,
                    geometry: place,
                },
                AuthorityControlCommand::FocusSurface {
                    transaction,
                    surface: window,
                },
            ] {
                let client = batch.client.unwrap();
                native.control(AuthorityClientControlCommand { client, command });
            }
            let button = |pressed| InputEventKind::PointerButton {
                button: 272,
                pressed,
            };
            let sent = [
                send(5, window, key(true)),
                send(6, window, key(false)),
                send(7, window, InputEventKind::PointerMotion),
                send(8, window, button(true)),
                send(9, window, button(false)),
            ];
            for id in sent {
                assert_eq!(input.delivery_ticket(id).unwrap().surface, window);
                let receipt = settled.try_recv().unwrap();
                assert_eq!(receipt.delivery, id);
                assert_eq!(receipt.outcome, AuthorityInputDeliveryOutcome::Flushed);
                assert!(input.observe_delivery(receipt));
                assert!(input.delivery_ticket(id).is_none(), "settled once");
            }
            // Not before the motion that is held until the next frame.
            input.settle_seat(SeatKeySnapshot::default(), Some(true), true);
            input.settle_seat(SeatKeySnapshot::default(), None, false);
            // Another surface's event goes to X, which has it still to deliver.
            let other = send(10, SurfaceId::new(9, 9), InputEventKind::PointerMotion);
            assert!(input.delivery_ticket(other).is_some() && settled.try_recv().is_err());
            assert_eq!(broker.route_pending().unwrap(), 1);
            // X is told once that the pointer left it, after the motion that is
            // held: to where no surface is, and into a native window (t487).
            for (held, told) in [(true, 0), (false, 1), (false, 0)] {
                input.settle_seat(SeatKeySnapshot::default(), Some(true), held);
                assert_eq!(broker.route_pending().unwrap(), told);
            }
            send(11, SurfaceId::new(9, 9), InputEventKind::PointerMotion);
            assert_eq!(broker.route_pending().unwrap(), 1);
            send(12, window, InputEventKind::PointerMotion);
            assert_eq!(broker.route_pending().unwrap(), 1);
            assert!(input.advance_control_epoch(input.applied_control_epoch() + 1));
        }
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            break status;
        }
    };
    assert!(ended.success(), "{ended:?}");
    drop(running);
    f.reclaimed();
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "parent launches this application through the recipe scheduler"]
fn recipe_input_child() {
    use sophia_protocol::application_files::{WindowEvent, WindowInput, WindowModifiers};
    let admitted = log_in();
    let (keymap, heard) = super::images::tests::listen(admitted.role, admitted.root);
    assert_eq!(keymap, b"map");
    let [focus, inputs @ ..] = &heard[..] else {
        panic!("nothing heard");
    };
    assert!(matches!(
        focus,
        WindowEvent::Focus {
            keymap: 1,
            modifiers: WindowModifiers::NONE,
            group: 0,
            ..
        }
    ));
    let inputs: Vec<_> = inputs
        .iter()
        .map(|event| match event {
            WindowEvent::Input { input, .. } => *input,
            other => panic!("{other:?}"),
        })
        .collect();
    let key = |pressed, modifiers| WindowInput::Key {
        code: 30,
        pressed,
        repeat: false,
        modifiers: WindowModifiers::new(modifiers),
    };
    let (x, y) = (3, 4);
    let button = |pressed| WindowInput::Button {
        code: 272,
        pressed,
        modifiers: WindowModifiers::NONE,
        x,
        y,
    };
    let expected = [
        key(true, 1),
        key(false, 0),
        WindowInput::Enter { x, y },
        button(true),
        button(false),
        WindowInput::Leave,
        WindowInput::Enter { x, y },
        WindowInput::Leave,
    ];
    assert_eq!(inputs, expected);
}

/// The whole chain but a screen: the recipe launch, the real login, the image
/// socket joined to it, and the frames through Engine's queue to the groups
/// that the renderer takes: one image, a change within it, and one for the
/// size that the layout decided since.
#[cfg(target_os = "linux")]
#[test]
fn a_launched_application_draws_again_and_follows_a_new_size() {
    use super::images::tests::{SIZE, SMALLER, drawings};
    use super::native_windows::{NativeControls, NativeWindows};
    use sophia_backend_live::{WindowImageGroups, WindowImagePlacement};
    use sophia_protocol::pixel_ring::PresentedResult;
    use sophia_protocol::{
        AuthorityClientControlCommand, AuthorityControlCommand, AuthorityControlOutcome, Rect,
        Region, Size, SurfaceId,
    };

    let mut f = Fixture::new();
    let (_bootstrap, launch) = window_child("recipe-frame", "recipe_frame_child");
    let deadline = Instant::now() + LIMIT;
    let (mut running, reference) = start(&mut f, launch, deadline);
    let (links, linked) = std::sync::mpsc::channel();
    let engine = sophia_runtime::EngineInstance::next().unwrap();
    let windows = ApplicationWindows {
        recipe: "demo".into(),
        images: ImagePath::Unproved,
        links,
        keymap: Arc::from(&b"map"[..]),
        host: Some(image_host(engine)),
    };
    running
        .serve_application(&reference, windows, f.wake.notifier())
        .unwrap();
    let mut queue = sophia_engine::WindowImageQueue::new(engine);
    let mut native = NativeWindows::default();
    let wake = sophia_wake::Wake::new().unwrap();
    let (commands, waiting) = std::sync::mpsc::channel();
    let (acknowledgements, acknowledged) = std::sync::mpsc::sync_channel(1);
    let mut controls = NativeControls {
        commands: waiting,
        acknowledgements,
        wake: wake.notifier(),
        held: None,
    };
    let preferred = Rect {
        x: 10,
        y: 20,
        width: SIZE.0 as i32,
        height: SIZE.1 as i32,
    };
    let smaller = Rect {
        x: 30,
        y: 40,
        width: SMALLER.0 as i32,
        height: SMALLER.1 as i32,
    };
    let (mut groups, drawings, mut place) = (WindowImageGroups::default(), drawings(), preferred);
    let mut handle = None;
    let (mut owner, mut shown, mut closed) = (None, 0, 0);
    let mut stranger = None;
    loop {
        assert!(Instant::now() < deadline, "shown {shown}, closed {closed}");
        f.auth.tick();
        if let Ok(link) = linked.try_recv() {
            native.connect(link);
            // Before the application has a size, and so before it connects.
            let view = running.names.as_ref().unwrap().current().unwrap();
            let roles = std::fs::File::open(view.directory().join("roles")).unwrap();
            let path = format!("/proc/self/fd/{}/image.sock", roles.as_raw_fd());
            let socket = rustix::net::socket(
                rustix::net::AddressFamily::UNIX,
                rustix::net::SocketType::SEQPACKET,
                None,
            )
            .unwrap();
            let address = rustix::net::SocketAddrUnix::new(path).unwrap();
            rustix::net::connect(&socket, &address).unwrap();
            stranger = Some(socket);
        }
        let turn = native.turn(preferred);
        for batch in turn.batches {
            let client = batch.client.unwrap();
            assert!(NativeWindows::is_native(client));
            assert!(batch.admission.is_some());
            if let [intent] = batch.presentation_intents[..] {
                assert_eq!(
                    (intent.geometry, batch.surface_routes.len()),
                    (preferred, 1)
                );
                queue.open(intent.surface);
                owner = Some(client);
                // As the layout does after the policy has placed the window.
                let admit = |surface, geometry| AuthorityClientControlCommand {
                    client,
                    command: AuthorityControlCommand::AdmitSurface {
                        transaction: batch.transaction,
                        surface,
                        geometry,
                    },
                };
                let empty = Rect {
                    width: 0,
                    ..preferred
                };
                for command in [
                    admit(SurfaceId::new(9, 9), preferred),
                    admit(intent.surface, empty),
                    admit(intent.surface, preferred),
                ] {
                    commands.send(command).unwrap();
                }
                // There is room for one answer at a time. None may be lost.
                let outcomes = [(); 3].map(|()| {
                    native.service(&mut controls);
                    let ack = acknowledged.try_recv().unwrap();
                    assert_eq!(ack.client, client);
                    ack.acknowledgement.outcome
                });
                use AuthorityControlOutcome::*;
                assert_eq!(outcomes, [UnknownSurface, InvalidSize, Delivered]);
                native.service(&mut controls);
                assert!(controls.held.is_none() && acknowledged.try_recv().is_err());
            }
            for surface in batch.removed_surfaces {
                queue.close(surface);
                closed += 1;
            }
        }
        for (surface, image) in turn.accepted {
            let frame = image.layout().frame;
            queue.accept(image).unwrap();
            let used = queue.use_next(surface, true).unwrap();
            let (id, drawing) = (used.image.id(), &drawings[shown]);
            assert!(used.image.bytes() == drawing.pixels, "every pixel");
            let at = WindowImagePlacement {
                place,
                density_millis: 1_000,
                namespace: NamespaceId::from_raw(3),
            };
            let group = groups.image(used, at).unwrap();
            let [transaction] = &group.transactions[..] else {
                panic!("one transaction");
            };
            // The window's own buffer, whole or as far as the application said.
            let window = transaction.target_buffer();
            assert_eq!(*handle.get_or_insert(window), window);
            assert_eq!(transaction.target_geometry, place);
            let size = Size {
                width: drawing.size.0 as i32,
                height: drawing.size.1 as i32,
            };
            assert_eq!(group.software_present_submissions[0].source_size, size);
            let damage = Rect {
                x: drawing.damage.x as i32,
                y: drawing.damage.y as i32,
                width: drawing.damage.width as i32,
                height: drawing.damage.height as i32,
            };
            let [variant] = transaction.content.variants() else {
                panic!("one variant");
            };
            assert_eq!(variant.damage, Region::single(damage));
            let ended = queue.shown(id).unwrap();
            assert_eq!(ended.full_damage, shown != 1, "only the second follows");
            shown += 1;
            if shown == 2 {
                // The layout makes the window smaller and moves it.
                place = smaller;
                let resize = AuthorityClientControlCommand {
                    client: owner.unwrap(),
                    command: AuthorityControlCommand::ConfigureSurface {
                        transaction: transaction.transaction,
                        surface,
                        geometry: place,
                    },
                };
                let ack = native.control(resize).acknowledgement;
                assert_eq!(ack.outcome, AuthorityControlOutcome::Delivered);
            }
            let result = PresentedResult::Shown {
                time_usec: 1,
                refresh_count: 1,
            };
            native.presented(surface, frame, result, true);
        }
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(status.success(), "{status:?}");
            break;
        }
    }
    assert_eq!((shown, closed), (3, 1));
    let late = native.control(AuthorityClientControlCommand {
        client: owner.unwrap(),
        command: AuthorityControlCommand::CloseSurface {
            transaction: sophia_protocol::TransactionId::from_raw(1),
            surface: SurfaceId::new(1, 1),
        },
    });
    let gone = [
        AuthorityControlOutcome::ClientGone,
        AuthorityControlOutcome::UnknownSurface,
    ];
    assert!(gone.contains(&late.acknowledgement.outcome));
    let hung_up = sophia_runtime::image_channel::receive_image_datagram(stranger.unwrap().as_fd());
    assert!(hung_up.is_err(), "another process gets no channel");
    drop((running, queue));
    f.reclaimed();
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "parent launches this application through the recipe scheduler"]
fn recipe_frame_child() {
    use super::images::tests::{draw, drawings};
    use sophia_protocol::pixel_ring::{OutcomeResult, Record};
    // Its path may be too long for a socket address.
    let view = PathBuf::from(std::env::var_os(NAMESPACE_DIRECTORY_ENV).unwrap());
    let admitted = log_in();
    std::env::set_current_dir(view.join("roles")).unwrap();
    let here = std::path::Path::new(".");
    let outcome = draw(admitted.role, admitted.root, here, &drawings(), 2);
    assert!(matches!(outcome, Record::Outcome(o) if o.result == OutcomeResult::Accepted));
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "parent launches this application through the recipe scheduler"]
fn recipe_transfer_child() {
    let view = PathBuf::from(std::env::var_os(NAMESPACE_DIRECTORY_ENV).unwrap());
    let admitted = log_in();
    std::env::set_current_dir(view.join("roles")).unwrap();
    super::images::tests::transfer_client(admitted.role, admitted.root);
}

/// Pause after the last byte, while the authenticated connection and
/// its last Configure are still live. Revoke the actual recipe grant.
#[cfg(all(target_os = "linux", not(t461_slot)))]
#[test]
fn a_completed_transfer_cannot_outlive_its_recipe_or_configure() {
    use crate::namespace_launch::dispatch::transfer::Case;
    let parent = super::image_budget::ImageBudget::new(super::image_budget::ALL_APPLICATIONS_BYTES);
    for case in [Case::Current, Case::Superseded, Case::Revoked] {
        exercise_publication(case, &parent);
        assert_eq!(parent.used(), 0);
    }
}

#[cfg(t461_slot)]
#[test]
#[cfg(not(t461_pull))]
#[ignore = "only guest PID 1 supplies the copy device"]
fn guest_fixed_slot_publication() {
    use crate::namespace_launch::dispatch::transfer::Case::*;
    use t461_slot::{CREATE, Key, groups};
    assert_eq!(
        std::fs::read_link("/proc/self/fd/0").unwrap(),
        std::path::Path::new("/dev/t461-copy")
    );
    groups::parent_limits();
    println!("\nslot dispatch pool=139264 attempts=6");
    let parent = super::image_budget::ImageBudget::new(super::image_budget::ALL_APPLICATIONS_BYTES);
    for case in [Current, Superseded, Revoked, Interrupted, Silent] {
        exercise_publication(case, &parent);
        assert_eq!(parent.used(), 0);
    }
    // The interrupted case launched a second application while the first
    // was stalled. Even clean retirements cannot replenish six credits.
    assert_eq!(
        Key(0, 7).issue(CREATE, 0, 0, 0).unwrap_err().raw_os_error(),
        Some(22)
    );
    println!("slot attempts=6 excess=22");
    groups::totals();
}

#[cfg(t461_slot)]
#[cfg(t461_pull)]
#[test]
#[ignore = "only the disposable pull guest supplies the helper and groups"]
fn guest_pull_publication() {
    use crate::namespace_launch::dispatch::transfer::Case::*;
    use t461_slot::groups;
    assert!(
        std::fs::read_to_string("/proc/cmdline")
            .unwrap()
            .split_whitespace()
            .any(|v| v == "sophia.t461=disposable")
    );
    groups::parent_limits();
    groups::member("/cg/lab/owner", std::process::id());
    println!("\npull dispatch attempts=6");
    let parent = super::image_budget::ImageBudget::new(super::image_budget::ALL_APPLICATIONS_BYTES);
    for case in [Current, Superseded, Revoked, Interrupted, Silent] {
        exercise_publication(case, &parent);
        assert_eq!(parent.used(), 0);
    }
    groups::totals();
}

#[cfg(target_os = "linux")]
fn exercise_publication(
    case: crate::namespace_launch::dispatch::transfer::Case,
    parent: &super::image_budget::ImageBudget,
) {
    let mut f = Fixture::new();
    let deadline = Instant::now() + LIMIT;
    #[cfg(not(t461_slot))]
    let (_bootstrap, launch) = window_child("recipe-transfer", "recipe_transfer_child");
    #[cfg(not(t461_slot))]
    let (mut running, reference) = start(&mut f, launch, deadline);
    #[cfg(t461_slot)]
    let ((mut running, reference), group, socket) = {
        use crate::namespace_launch::dispatch::transfer::Case::*;
        let (group, argument) = match case {
            Current => ("/cg/lab/p1", "current"),
            Superseded => ("/cg/lab/p2", "superseded"),
            Revoked => ("/cg/lab/p3", "revoked"),
            Interrupted => ("/cg/lab/p4", "interrupted"),
            Neighbour => ("/cg/lab/p5", "neighbour"),
            Silent => ("/cg/lab/p6", "silent"),
        };
        let (owner, peer) = std::os::unix::net::UnixDatagram::pair().unwrap();
        let launch = ProcessLaunchSpec::new("/usr/bin/slot-child")
            .arg("/owner")
            .arg("unused")
            .arg(argument)
            .protection_domain(
                ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
                    .unwrap()
                    .inherited_fds([0, 1])
                    .unwrap()
                    .path(ProtectionPath::read_only("/owner"))
                    .unwrap(),
            );
        (
            start_with(&mut f, launch, deadline, Some((group, peer.into()))),
            group,
            owner,
        )
    };
    let pid = running.peer_id().unwrap();
    #[cfg(t461_slot)]
    let (launch, receipt) = {
        let limit = running.slot.as_ref().unwrap().limit.as_ref().unwrap();
        limit.check(pid).unwrap();
        assert!(limit.check(std::process::id()).is_err());
        // The wrapper is in the same leaf, but is not the authorized peer.
        assert!(limit.check(running.process_id().unwrap()).is_err());
        t461_slot::groups::member(group, pid);
        t461_slot::groups::member(group, running.process_id().unwrap());
        crate::namespace_launch::dispatch::transfer::slot::Launch::new(case, pid, socket)
    };
    let mut host = image_host(sophia_runtime::EngineInstance::next().unwrap());
    host.account = parent.within(super::image_budget::LAUNCH_ACCOUNT_BYTES);
    let mut limits = *host.grant.channel();
    limits.hello_timeout_ms = 500;
    limits.validation_timeout_ms = 2000;
    host.grant = host.grant.for_channel(limits).unwrap();
    let next = std::sync::atomic::AtomicU32::new(1);
    host.surface =
        Arc::new(move || sophia_protocol::SurfaceId::new(next.fetch_add(1, Ordering::Relaxed), 1));
    let wrapper = sophia_linux_peer::child_exit_handle(running.process_id().unwrap()).unwrap();
    let account = host.account.clone();
    let wake = f.wake.notifier();
    #[cfg(t461_slot)]
    let previous = {
        use crate::namespace_launch::dispatch::transfer::{Case, service, slot};
        #[cfg(not(t461_pull))]
        use t461_slot::{COPYING, STATUS};
        let (windows, signals) = service::setup(host, launch, pid, deadline);
        running
            .serve_application(&reference, windows, wake)
            .unwrap();
        let mut withdrew = false;
        while !running.services[0].finished() {
            assert!(Instant::now() < deadline, "application worker");
            f.auth.tick();
            if let Ok(held) = signals.revoke.try_recv() {
                assert!(!withdrew);
                if let Some(key) = held {
                    let view = running.names.as_ref().unwrap().current().unwrap();
                    service::check_sibling(key, view.directory());
                    assert_eq!(case, Case::Interrupted);
                    assert_eq!(parent.used(), slot::TOTAL);
                    #[cfg(t461_pull)]
                    if std::env::var_os("SOPHIA_PULL_GUEST").is_some() {
                        for peer in ["/usr/bin/pull-c", "/usr/bin/pull-rs"] {
                            key.check_held();
                            crate::shell_component_connections::draw_during_window_stall(peer);
                            key.check_held();
                            assert_eq!(parent.used(), slot::TOTAL);
                            println!("pull overlap held=4 peer={peer} frames=2 refunded=1");
                        }
                    }
                    // A separate worker selects both frames for display
                    // and retires while the first copy is still held.
                    exercise_publication(Case::Neighbour, parent);
                    #[cfg(t461_pull)]
                    key.check_held();
                    #[cfg(not(t461_pull))]
                    assert_eq!(key.control(STATUS), COPYING);
                    assert_eq!(parent.used(), slot::TOTAL);
                    println!(
                        "slot overlap held=4 neighbour=5 retired=5 remaining={}",
                        slot::TOTAL
                    );
                }
                if case == Case::Neighbour {
                    assert_eq!(parent.used(), 2 * slot::TOTAL);
                    println!("slot shared epoch=5 parent={}", parent.used());
                }
                service::check_live(&wrapper);
                running.names.as_mut().unwrap().revoke_grants();
                withdrew = true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!running.services[0].failed());
        assert!(withdrew);
        signals.done.try_recv().unwrap()
    };
    #[cfg(not(t461_slot))]
    {
        let index = running
            .endpoints
            .iter()
            .position(|e| e.listener.endpoint.endpoint.service == reference)
            .unwrap();
        let endpoint = running.endpoints.remove(index);
        let (complete, ready) = std::sync::mpsc::sync_channel(1);
        let (release, revoked) = std::sync::mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            crate::namespace_launch::dispatch::transfer::run(
                endpoint,
                pid,
                host,
                wake,
                deadline,
                case,
                || {
                    complete.send(()).unwrap();
                    revoked
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .unwrap();
                },
            );
        });
        let mut withdrew = false;
        while !worker.is_finished() {
            assert!(Instant::now() < deadline, "recipe transfer");
            f.auth.tick();
            if ready.try_recv().is_ok() {
                assert!(!withdrew);
                use rustix::event::{PollFd, PollFlags, Timespec, poll};
                let mut fds = [PollFd::new(&wrapper, PollFlags::IN)];
                assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);
                running.names.as_mut().unwrap().revoke_grants();
                withdrew = true;
                release.send(()).unwrap();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        worker.join().unwrap();
        assert!(withdrew);
    }
    #[cfg(not(t461_slot))]
    assert_eq!(account.used(), 0);
    #[cfg(t461_slot)]
    receipt.pending(&account);
    loop {
        assert!(Instant::now() < deadline, "application exit");
        f.auth.tick();
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(status.success(), "{status:?}");
            break;
        }
    }
    drop(running);
    f.reclaimed();
    #[cfg(t461_slot)]
    {
        println!("limit launch group={group} peer={pid} waited=1 empty=1");
        receipt.finish(group, &account, previous);
    }
}
