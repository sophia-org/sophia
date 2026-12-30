//! A real issuer in a protected launch and a grant with its own Factotum identity.
use super::*;
use sophia_config::namespace_policy::{IssuerPolicy, RecipePortalCapability};
use sophia_protocol::{NamespaceCapabilities, NamespacePortalCapability, NamespaceProfile};
use std::os::unix::net::UnixStream;
#[cfg(all(
    feature = "portal-transport",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[path = "portal_handoff.rs"]
mod handoff;
#[path = "notification_peer.rs"]
mod notifications;
#[path = "policy_provider.rs"]
mod provider;
#[path = "../../../sophia-runtime/tests/support/inspection_wire.rs"]
mod wire;

#[test]
fn independent_observer_reads_status_and_loses_a_pending_read_on_revoke() {
    run(None, None);
}

#[test]
#[ignore = "requires SOPHIA_PROVISION_PEER built by an independent SDK"]
fn independent_observer_external_sdk() {
    let path = PathBuf::from(std::env::var_os("SOPHIA_PROVISION_PEER").unwrap());
    assert!(path.is_absolute() && path.is_file());
    run(Some(path), None);
}

#[test]
#[ignore = "requires SOPHIA_PROVISION_CLI naming the real Sophia binary"]
fn independent_observer_cli() {
    let cli = PathBuf::from(std::env::var_os("SOPHIA_PROVISION_CLI").unwrap());
    assert!(cli.is_absolute() && cli.is_file());
    run(None, Some(cli));
}

fn run(peer: Option<PathBuf>, cli: Option<PathBuf>) {
    protected(peer, cli, false);
}

fn protected(peer: Option<PathBuf>, cli: Option<PathBuf>, policy: bool) {
    run_role(peer, cli, policy, None)
}

fn external_bootstrap() -> Bootstrap {
    let bootstrap = Bootstrap(std::env::current_exe().unwrap().with_file_name(format!(
        "grant-bootstrap-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    )));
    assert!(
        std::process::Command::new("/usr/bin/cc")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-O2",
                "-DSOPHIA_TEST_EXTERNAL_PEER",
                "-DSOPHIA_TEST_GRANT_ISSUER"
            ])
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/support/lock_rust_bootstrap.c"
            ))
            .arg("-o")
            .arg(&bootstrap.0)
            .status()
            .unwrap()
            .success()
    );
    bootstrap
}

fn run_role(
    peer: Option<PathBuf>,
    cli: Option<PathBuf>,
    policy: bool,
    operation: Option<&'static str>,
) {
    let mut f = Fixture::new();
    f.auth.coordinator.configure_issuers(1).unwrap();
    let (_service, assignment) = observer(&f);
    #[cfg(all(
        feature = "portal-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    let (assignment, capture) = {
        let mut assignment = assignment;
        let target = &mut assignment.recipes.get_mut("inspect").unwrap().1;
        let capture = super::super::portal_dispatch::capture_fixture::Fixture::for_target(
            target.context.id,
            3840,
            2160,
        );
        target.portal.1 = capture.objects.clone();
        (assignment, capture)
    };
    let mut assignment = assignment;
    let waits_for_progress = peer.is_none();
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    let handoff = operation.map(|name| handoff::Trial::new(name, &f, &assignment));
    let mut joined = policy.then(|| provider::Join::new(&f.root, &mut assignment));
    let mut request = f.request();
    let bootstrap;
    let domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient]).unwrap();
    request.launch = if let Some(cli) = cli {
        let child = std::env::current_exe().unwrap();
        // The terminal must remain the issuer. Replacing the terminal
        // itself drops its last launch channel and correctly retires it.
        ProcessLaunchSpec::new("/usr/bin/dash")
            .arg("-ec")
            .arg(
                r#""$1" grants
"$1" run --recipe inspect -- "$2" --ignored --nocapture independent_observer_wrapped_child
"$1" grants reset
exit 0"#,
            )
            .arg("issuer")
            .arg(&cli)
            .arg(&child)
            .protection_domain(
                domain
                    .path(ProtectionPath::read_only(cli))
                    .unwrap()
                    .path(ProtectionPath::read_only(child))
                    .unwrap(),
            )
    } else if let Some(peer) = peer {
        bootstrap = external_bootstrap();
        ProcessLaunchSpec::new(&bootstrap.0)
            .arg(&peer)
            .arg(operation.unwrap_or("unused"))
            .arg("unused")
            .protection_domain(domain.path(ProtectionPath::read_only(peer)).unwrap())
    } else if let Some(operation) = operation {
        ProcessLaunchSpec::new(std::env::current_exe().unwrap())
            .arg("--ignored")
            .arg("--nocapture")
            .arg("handoff_client_child")
            .env("SOPHIA_TEST_HANDOFF", operation)
            .protection_domain(domain)
    } else if let Some(test) = &joined {
        ProcessLaunchSpec::new(std::env::current_exe().unwrap())
            .arg("--ignored")
            .arg("--nocapture")
            .arg("policy_provider_child")
            .env("SOPHIA_TEST_REPORTS", &test.reports)
            .protection_domain(
                domain
                    .path(ProtectionPath::read_write(&test.reports))
                    .unwrap(),
            )
    } else {
        ProcessLaunchSpec::new(std::env::current_exe().unwrap())
            .arg("--ignored")
            .arg("--nocapture")
            .arg("independent_observer_child")
            .protection_domain(domain)
    };
    let mut pending = f
        .service
        .start_with(
            request,
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
            Some(assignment),
        )
        .unwrap();
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    if let Some(trial) = &handoff {
        trial.install(&mut pending);
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut running = loop {
        assert!(Instant::now() < deadline, "SDK client startup deadline");
        f.auth.tick();
        if let Some(running) = pending
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            break running;
        }
    };

    loop {
        assert!(Instant::now() < deadline, "independent observer timeout");
        if let Some(test) = &mut joined {
            test.tick();
        }
        #[cfg(all(
            feature = "portal-transport",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        capture.service();
        f.auth.tick();
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(status.success(), "{status}");
            break;
        }
    }
    drop(running);
    if let Some(test) = joined {
        test.finish(waits_for_progress);
    }
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    if let Some(trial) = handoff {
        trial.check();
    }
    f.reclaimed();
}

fn admitted_portal(
    end: Instant,
) -> (
    u64,
    sophia_namespace_client::Namespace,
    sophia_launch_client::Authenticated,
) {
    admitted_recipe(end, "inspect")
}

fn admitted_recipe(
    end: Instant,
    name: &str,
) -> (
    u64,
    sophia_namespace_client::Namespace,
    sophia_launch_client::Authenticated,
) {
    let (relay, result) = settle_recipe("issue", None, name);
    assert_eq!(result["status"], "granted");
    let grant = result["grant"].as_u64().unwrap();
    let names = sophia_namespace_client::Namespace::open(std::path::Path::new(
        result["directory"].as_str().unwrap(),
    ))
    .unwrap();
    let mut auth = sophia_launch_client::Client::over(
        names.connect("roles/portal").unwrap(),
        relay,
        NAMESPACE_CLIENT_UNAME,
        b"portal-client",
    )
    .unwrap();
    while !auth.ready() {
        assert!(Instant::now() < end);
        auth.poll().unwrap();
        auth.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let admitted = auth.into_authenticated().unwrap();
    (grant, names, admitted)
}

fn settle(op: &str, id: Option<u64>) -> (UnixStream, serde_json::Value) {
    settle_recipe(op, id, "inspect")
}

fn settle_recipe(op: &str, id: Option<u64>, name: &str) -> (UnixStream, serde_json::Value) {
    use wire::*;
    let path = PathBuf::from(std::env::var_os(NAMESPACE_DIRECTORY_ENV).unwrap()).join("provision");
    let mut s = UnixStream::connect(path).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    assert_eq!(call(&mut s, &version())[4], 101);
    let mut b = 0u32.to_le_bytes().to_vec();
    b.extend(u32::MAX.to_le_bytes());
    string(&mut b, b"");
    string(&mut b, b"sophia-provision-v1");
    b.extend(u32::MAX.to_le_bytes());
    assert_eq!(call(&mut s, &frame(104, 1, &b))[4], 105);
    for (fid, name, mode) in [
        (1, b"request".as_slice(), 1),
        (2, b"ticket", 0),
        (3, b"result", 0),
    ] {
        assert_eq!(call(&mut s, &walk(2, fid, name))[4], 111);
        assert_eq!(call(&mut s, &open(3, fid, mode))[4], 13);
    }
    let recipe = (op == "issue").then_some(name);
    let data = serde_json::to_vec(
        &serde_json::json!({"version":1,"operation":op,"recipe":recipe,"grant":id}),
    )
    .unwrap();
    let mut b = 1u32.to_le_bytes().to_vec();
    b.extend(0u64.to_le_bytes());
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    assert_eq!(call(&mut s, &frame(118, 4, &b))[4], 119);
    let ticket = call(&mut s, &read(5, 2, 0, 32));
    let opcode: u32 = match op {
        "issue" => 1,
        "renew" => 2,
        "revoke" => 3,
        "revoke-all" => 4,
        "list" => 5,
        _ => unreachable!(),
    };
    let mut packet = 1u32.to_le_bytes().to_vec();
    packet.extend(opcode.to_le_bytes());
    packet.extend(body(&ticket));
    packet.extend(id.unwrap_or_default().to_le_bytes());
    packet.extend(recipe.unwrap_or_default().as_bytes());
    let fd = std::env::var(sophia_runtime::GRANT_ISSUER_FD_ENV)
        .unwrap()
        .parse()
        .unwrap();
    let sender = sophia_linux_peer::duplicate_inherited_fd(fd).unwrap();
    rustix::net::send(&sender, &packet, rustix::net::SendFlags::NOSIGNAL).unwrap();
    let end = Instant::now() + Duration::from_secs(4);
    loop {
        let r = call(&mut s, &read(6, 3, 0, 4096));
        if r[4] == 117 {
            return (s, serde_json::from_slice(body(&r)).unwrap());
        }
        assert_eq!(errno(&r), 11);
        assert!(Instant::now() < end, "issuer timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "protected issuer launched by the parent fixture"]
fn independent_observer_child() {
    let (relay, result) = settle("issue", None);
    assert_eq!(result["status"], "granted", "{result}");
    let generation = result["grant"].as_u64().unwrap();
    let id = Some(generation);
    assert_eq!(settle("list", None).1["grants"][0]["grant"], generation);
    assert_eq!(settle("issue", None).1["status"], "denied");
    assert_eq!(settle("renew", id).1["status"], "done");
    let directory = result["directory"].as_str().unwrap();
    #[cfg(all(
        feature = "observer-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    swapped_channels(directory, &relay, generation);
    #[cfg(all(
        feature = "portal-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    let (mut portal, frame) = recipient_ring(directory, relay.try_clone().unwrap());
    let (mut admitted, event_offset) = status(directory, relay);
    #[cfg(all(
        feature = "observer-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    let side = {
        use std::os::fd::AsFd;
        sophia_namespace_client::Namespace::open(std::path::Path::new(directory))
            .unwrap()
            .inspection_channel(admitted.role.as_fd())
            .unwrap()
            .unwrap()
    };
    let events = open(&mut admitted.role, admitted.root, b"events");
    let pending = admitted.role.read(events, event_offset, 4096).unwrap();
    admitted.role.poll().unwrap();
    #[cfg(all(
        feature = "observer-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    {
        switch(&mut admitted, side);
        let role = &mut admitted.role;
        assert_eq!(role.outstanding(), 1);
        eprintln!("Fresh observer switched with pending read and denied foreign names");
    }

    #[cfg(all(
        feature = "portal-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    let watching = {
        let role = &mut portal.role;
        let watch = open(role, portal.root, b"watch");
        let watching = role.read(watch, 0, 1).unwrap();
        let tag = role.read(frame, 0, 256).unwrap();
        assert!(
            matches!(role.wait(tag, Instant::now() + Duration::from_secs(2)),
            Ok(Reply::Read(bytes)) if bytes == [17; 256])
        );
        assert_eq!(role.outstanding(), 1);
        watching
    };
    assert_eq!(settle("revoke", id).1["status"], "done");
    #[cfg(all(
        feature = "portal-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    {
        let role = &mut portal.role;
        let end = Instant::now() + Duration::from_secs(2);
        let watch = role.wait(watching, end);
        let closed = watch.is_err();
        assert_revoked(watch);
        let next = role
            .read(frame, 256, 256)
            .and_then(|tag| role.wait(tag, end));
        if closed {
            assert!(matches!(
                next,
                Err(sophia_9p_client::pipeline::PipelineError::Poisoned)
            ));
        } else {
            assert_revoked(next);
        }
    }
    assert_eq!(settle("renew", id).1["status"], "unknown");
    assert_revoked(
        admitted
            .role
            .wait(pending, Instant::now() + Duration::from_secs(5)),
    );

    let (second, result) = settle("issue", None);
    assert_eq!(result["status"], "granted", "{result}");
    let next = result["grant"].as_u64().unwrap();
    assert!(next > generation);
    assert_eq!(settle("revoke", id).1["status"], "unknown");
    assert_eq!(settle("renew", Some(next)).1["status"], "done");
    assert_eq!(settle("revoke-all", None).1["status"], "done");
    assert_eq!(settle("renew", Some(next)).1["status"], "unknown");
    assert_eq!(settle("list", None).1["grants"], serde_json::json!([]));
    drop(second);
    let (third, result) = settle("issue", None);
    let third_id = result["grant"].as_u64().unwrap();
    assert!(third_id > next);
    drop(third);
    assert_eq!(settle("renew", Some(third_id)).1["status"], "unknown");
    delegation::passed_channel();
}

fn assert_revoked(result: Result<Reply, sophia_9p_client::pipeline::PipelineError>) {
    match result {
        Ok(Reply::Error(errno)) => assert_eq!(errno.0, 116),
        Err(sophia_9p_client::pipeline::PipelineError::Io(
            std::io::ErrorKind::UnexpectedEof
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::BrokenPipe,
        )) => {}
        other => panic!("revoked role read returned {other:?}"),
    }
}

#[cfg(all(
    feature = "observer-transport",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
fn swapped_channels(directory: &str, relay: &UnixStream, grant: u64) {
    use rustix::event::{PollFd, PollFlags, poll};
    use sophia_ring_transport::{
        Local,
        local::{Binding, Packet},
    };
    use std::os::fd::AsFd;
    let view = sophia_namespace_client::Namespace::open(std::path::Path::new(directory)).unwrap();
    let (mut a, _) = status(directory, relay.try_clone().unwrap());
    let (mut b, _) = status(directory, relay.try_clone().unwrap());
    // Connect in reverse order so FIFO pairing would accept the swapped Offers.
    let second = view.inspection_channel(b.role.as_fd()).unwrap().unwrap();
    let first = view.inspection_channel(a.role.as_fd()).unwrap().unwrap();
    let prepare = |client: &mut sophia_launch_client::Authenticated| {
        let role = &mut client.role;
        let _ = open(role, client.root, b"api");
        let fid = open(role, client.root, b"transport-ring-v1");
        let tag = role.read(fid, 0, 72).unwrap();
        let Reply::Read(bytes) = role
            .wait(tag, Instant::now() + Duration::from_secs(1))
            .unwrap()
        else {
            panic!("expected Prepare")
        };
        assert_eq!(bytes[16..24], grant.to_le_bytes());
        Binding::parse(&bytes).unwrap()
    };
    let left = prepare(&mut a);
    let right = prepare(&mut b);
    assert_ne!(left.prepare()[8..16], right.prepare()[8..16]);
    let (_a, af) = Local::create().unwrap();
    let (_b, bf) = Local::create().unwrap();
    left.send(second.as_fd(), Packet::Offer, &af).unwrap();
    right.send(first.as_fd(), Packet::Offer, &bf).unwrap();
    for fd in [
        first.as_fd(),
        second.as_fd(),
        a.role.as_fd(),
        b.role.as_fd(),
    ] {
        let timeout = Duration::from_secs(1).try_into().unwrap();
        let mut watch = [PollFd::from_borrowed_fd(fd, PollFlags::IN)];
        assert_eq!(poll(&mut watch, Some(&timeout)).unwrap(), 1);
        assert!(watch[0].revents().contains(PollFlags::HUP));
        assert_eq!(rustix::io::read(fd, &mut [0; 1][..]).unwrap(), 0);
    }
    eprintln!("Two same-grant observer admissions rejected both swapped Offers");
}

#[cfg(all(
    feature = "observer-transport",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
fn switch(admitted: &mut sophia_launch_client::Authenticated, side: std::os::fd::OwnedFd) {
    use rustix::event::{PollFd, PollFlags, poll};
    let role = &mut admitted.role;
    role.discover_local_transport(admitted.root, side, Instant::now())
        .unwrap();
    while let Some(end) = role.control_deadline() {
        let interest = role.io_interest().unwrap();
        if !interest.immediate {
            let mut flags = PollFlags::IN;
            if interest.writable {
                flags |= PollFlags::OUT;
            }
            let timeout = end
                .saturating_duration_since(Instant::now())
                .try_into()
                .unwrap();
            let mut fds = [
                PollFd::new(role, flags),
                PollFd::from_borrowed_fd(
                    role.local_transport_source().unwrap(),
                    role.control_interest(),
                ),
            ];
            poll(&mut fds, Some(&timeout)).unwrap();
        }
        role.poll().unwrap();
    }
    check_switched_role(admitted);
}

#[cfg(all(
    feature = "observer-transport",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
fn check_switched_role(admitted: &mut sophia_launch_client::Authenticated) {
    let role = &mut admitted.role;
    assert!(role.uses_control_ring());
    for name in [
        b"image".as_slice(),
        b"wm",
        b"transport-ring-v1",
        b"handoff-v1",
        b"notify-v1",
        b"notices-v1",
        b"policy-v1",
    ] {
        let (tag, _) = role.walk(admitted.root, &[name]).unwrap();
        assert!(
            matches!(role.wait(tag, Instant::now() + Duration::from_secs(1)), Ok(Reply::Error(e)) if e.0 == 2)
        );
    }
}

#[cfg(all(
    feature = "portal-transport",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
fn recipient_ring(
    directory: &str,
    relay: UnixStream,
) -> (sophia_launch_client::Authenticated, Fid) {
    let names = sophia_namespace_client::Namespace::open(std::path::Path::new(directory)).unwrap();
    let mut client = sophia_launch_client::Client::over(
        names.connect("roles/portal").unwrap(),
        relay,
        NAMESPACE_CLIENT_UNAME,
        b"portal-client",
    )
    .unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    while !client.ready() {
        assert!(Instant::now() < end);
        client.poll().unwrap();
        client.wait_for_io(Duration::from_millis(20)).unwrap();
    }
    let mut admitted = client.into_authenticated().unwrap();
    let api = names
        .open_portal_api(&mut admitted.role, admitted.root)
        .unwrap();
    check_switched_role(&mut admitted);
    let tag = admitted.role.read(api, 0, 256).unwrap();
    assert!(
        matches!(admitted.role.wait(tag, end), Ok(Reply::Read(bytes)) if bytes.starts_with(b"sophia-portal-client version=1 "))
    );
    let (tag, _) = admitted.role.walk(admitted.root, &[b"snapshot"]).unwrap();
    assert!(matches!(admitted.role.wait(tag, end), Ok(Reply::Error(e)) if e.0 == 2));
    let frame = read_frame(&mut admitted);
    (admitted, frame)
}

#[cfg(all(
    feature = "portal-transport",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
fn read_frame(admitted: &mut sophia_launch_client::Authenticated) -> Fid {
    use sophia_protocol::output_capture_request::{
        OutputCaptureRequest, OutputCaptureState, OutputCaptureStatus,
    };
    let end = Instant::now() + Duration::from_secs(3);
    let role = &mut admitted.role;
    let (tag, ctl) = role.walk(admitted.root, &[b"capture"]).unwrap();
    assert!(matches!(role.wait(tag, end), Ok(Reply::Walk(_))));
    let tag = role.lopen(ctl, 1).unwrap();
    assert!(matches!(role.wait(tag, end), Ok(Reply::Lopen { .. })));
    let request = OutputCaptureRequest {
        serial: 1,
        output: sophia_protocol::OutputId::from_raw(7),
    };
    let tag = role.write(ctl, 0, &request.encode().unwrap()).unwrap();
    assert!(matches!(role.wait(tag, end), Ok(Reply::Write(24))));
    loop {
        assert!(Instant::now() < end);
        let status = open(role, admitted.root, b"capture-status");
        let tag = role.read(status, 0, 32).unwrap();
        let Reply::Read(bytes) = role.wait(tag, end).unwrap() else {
            panic!("missing capture status")
        };
        let state = OutputCaptureStatus::decode(&bytes).unwrap();
        assert_eq!(state.request, Some(request));
        let tag = role.clunk(status).unwrap();
        assert!(matches!(role.wait(tag, end), Ok(Reply::Clunk)));
        if state.state.terminal() {
            assert_eq!(state.state, OutputCaptureState::Ready);
            break;
        }
    }
    let frame = open(role, admitted.root, b"frame");
    let mut offset = 0;
    loop {
        let tag = role.read(frame, offset, 65000).unwrap();
        let Reply::Read(bytes) = role.wait(tag, end).unwrap() else {
            panic!("capture read at {offset}")
        };
        if bytes.is_empty() {
            break;
        }
        assert!(bytes.iter().all(|&b| b == 17));
        offset += bytes.len() as u64;
    }
    assert_eq!(offset, 3840 * 2160 * 4);
    frame
}

fn status(directory: &str, relay: UnixStream) -> (sophia_launch_client::Authenticated, u64) {
    let names = sophia_namespace_client::Namespace::open(std::path::Path::new(directory)).unwrap();
    let mut client = sophia_launch_client::Client::over(
        names.connect("roles/status").unwrap(),
        relay,
        NAMESPACE_CLIENT_UNAME,
        b"inspection",
    )
    .unwrap();
    while !client.ready() {
        client.poll().unwrap();
        client.wait_for_io(Duration::from_millis(20)).unwrap();
    }
    let mut admitted = client.into_authenticated().unwrap();
    let snapshot = open(&mut admitted.role, admitted.root, b"snapshot");
    let tag = admitted.role.read(snapshot, 0, 65_000).unwrap();
    let Reply::Read(bytes) = admitted
        .role
        .wait(tag, Instant::now() + Duration::from_secs(3))
        .unwrap()
    else {
        panic!("inspection snapshot");
    };
    let snapshot = sophia_protocol::inspection::decode_inspection_snapshot(&bytes).unwrap();
    assert_eq!(snapshot.snapshot.scene_generation, 4);

    (admitted, snapshot.event_offset)
}

#[test]
#[ignore = "the real CLI execs this client in the issuer domain"]
fn independent_observer_wrapped_child() {
    assert!(std::env::var_os(sophia_runtime::GRANT_ISSUER_FD_ENV).is_none());
    let relay_fd = std::env::var(sophia_runtime::LAUNCH_AUTH_FD_ENV)
        .unwrap()
        .parse::<i32>()
        .unwrap();
    assert!(relay_fd >= 3);
    let sockets: Vec<_> = std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let fd = entry.file_name().to_str()?.parse::<i32>().ok()?;
            let link = std::fs::read_link(entry.path()).ok()?;
            (fd >= 3 && link.to_string_lossy().starts_with("socket:")).then_some(fd)
        })
        .collect();
    assert_eq!(sockets, [relay_fd]);
    let directory = std::env::var(NAMESPACE_DIRECTORY_ENV).unwrap();
    let relay = sophia_runtime::inherited_launch_channel().unwrap();
    let _authenticated = status(&directory, relay);
}

fn observer(f: &Fixture) -> (InspectionService, issuer::Assignment) {
    observer_named(f, "inspect")
}

fn observer_named(f: &Fixture, name: &str) -> (InspectionService, issuer::Assignment) {
    let context = f.service.registry.lock().unwrap().create_namespace(
        NamespaceProfile::Confined,
        NamespaceCapabilities::NONE.with_request(NamespacePortalCapability::ScreenCapture),
    );
    let request = f.request();
    let mut service = InspectionService::private().unwrap();
    service.fence(9, None).unwrap();
    service
        .publisher()
        .publish(
            InspectionSnapshot {
                session_generation: 31,
                wm_epoch: 9,
                scene_generation: 4,
                selected_capabilities: 0,
                wire: InspectionWire::Files,
                state: InspectionState::Ready,
                outputs: vec![],
                surfaces: vec![],
            },
            None,
        )
        .unwrap();

    let mut inspection = request.approved["inspection"].clone();
    inspection.service.generation = service.generation().unwrap();
    inspection.audience = 5;
    let mut portal = inspection.clone();
    portal.service.identity += 1;
    portal.service.interface = "portal-client".into();
    portal.audience = 4;
    let target = RecipeLaunchTarget {
        context,
        principal: 1 << 31,
        x11: None,
        inspection: Some((
            inspection,
            service
                .authenticated_acceptor(service.generation().unwrap())
                .unwrap(),
        )),
        application: None,
        services: None,
        portal: (
            portal,
            Arc::new(sophia_portal::recipient_object::PortalObjectRecipient::new(
                context.id,
            )),
        ),
        bubblewrap: "/usr/bin/bwrap".into(),
        host_control: None,
        host_inspection: None,
    };
    let recipe = LoadedNamespaceRecipe::load(
        &NamespaceRecipeConfig {
            name: name.into(),
            profile: NamespaceRecipeProfile::Observer,
            source: None,
            request: vec![RecipePortalCapability::ScreenCapture],
            publish: vec![],
            developer_launch: false,
            capture_outputs: vec![],
            services: vec![],
        },
        &f.root,
    )
    .unwrap();
    let assignment = issuer::Assignment {
        provider: None,
        policy: IssuerPolicy {
            maximum: 1,
            lifetimes: BTreeMap::from([(name.into(), Duration::from_secs(60))]),
        },
        recipes: BTreeMap::from([(name.into(), (Arc::new(recipe), target))]),
    };

    (service, assignment)
}
#[path = "grant_isolation.rs"]
mod isolation;

#[path = "grant_delegation.rs"]
mod delegation;

#[path = "grant_checks.rs"]
mod checks;
