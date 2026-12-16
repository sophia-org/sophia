//! Cross-issuer administration, global capacity, concurrency and expiry.
use super::*;

#[test]
fn a_second_issuer_cannot_revoke_the_first_or_take_supervised_capacity() {
    let mut f = Fixture::new();
    f.auth.coordinator.configure_issuers(3).unwrap();
    let (_service, base) = observer(&f);
    let reports = f.root.join("coordination");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&reports)
        .unwrap();
    let mut running = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(18);
    for participant in ["first", "second", "third"] {
        let mut request = f.request();
        let policy = IssuerPolicy {
            maximum: 3,
            lifetimes: BTreeMap::from([(
                "inspect".into(),
                Duration::from_secs(if participant == "second" { 3 } else { 30 }),
            )]),
        };
        let assignment = issuer::Assignment {
            policy,
            recipes: base.recipes.clone(),
        };
        request.launch = ProcessLaunchSpec::new(std::env::current_exe().unwrap())
            .arg("--ignored")
            .arg("--nocapture")
            .arg("independent_observer_isolation_child")
            .env("SOPHIA_TEST_REPORTS", &reports)
            .env("SOPHIA_TEST_PARTICIPANT", participant)
            .protection_domain(
                ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
                    .unwrap()
                    .path(ProtectionPath::read_write(&reports))
                    .unwrap(),
            );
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
        loop {
            assert!(Instant::now() < deadline);
            f.auth.tick();
            if let Some(child) = pending
                .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
                .unwrap()
            {
                running.push(child);
                break;
            }
        }
    }
    while !reports.join("full").exists() {
        assert!(Instant::now() < deadline);
        f.auth.tick();
    }
    let mut supervised = f.start();
    let active = loop {
        assert!(Instant::now() < deadline);
        f.auth.tick();
        if let Some(child) = supervised
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            break child;
        }
    };
    std::fs::write(reports.join("supervised"), "ready").unwrap();
    for child in &mut running {
        let supervisor = child.supervisor.as_mut().unwrap();
        loop {
            assert!(Instant::now() < deadline);
            f.auth.tick();
            supervisor.poll().unwrap();
            if let Some(status) = supervisor.take_exit_status() {
                assert!(status.success(), "{status}");
                break;
            }
        }
    }
    assert_eq!(
        f.auth
            .coordinator
            .phase(active.registration.as_ref().unwrap().registration()),
        Some(Phase::Active)
    );
    drop(active);
    drop(running);
    f.reclaimed();
}

#[test]
#[ignore = "protected child for the cross-issuer test"]
fn independent_observer_isolation_child() {
    let root = PathBuf::from(std::env::var_os("SOPHIA_TEST_REPORTS").unwrap());
    let publish = |label: &str, n: u64| {
        let stage = root.join(format!("{label}.tmp"));
        std::fs::write(&stage, n.to_string()).unwrap();
        std::fs::rename(&stage, root.join(label)).unwrap();
    };
    let wait = |label: &str| {
        let end = Instant::now() + Duration::from_secs(12);
        while !root.join(label).exists() {
            assert!(Instant::now() < end, "waiting for {label}");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::read_to_string(root.join(label)).unwrap()
    };
    match std::env::var("SOPHIA_TEST_PARTICIPANT").unwrap().as_str() {
        "first" => {
            let a = std::thread::spawn(|| settle("issue", None));
            let (other, second) = settle("issue", None);
            let (relay, result) = a.join().unwrap();
            let id = result["grant"].as_u64().unwrap();
            assert_ne!(id, second["grant"].as_u64().unwrap());
            let dir = result["directory"].as_str().unwrap();
            // A valid observer grant for the same recipe still cannot
            // authenticate the role endpoint of a different generation.
            for wrong in [
                other.try_clone().unwrap(),
                sophia_runtime::inherited_launch_channel().unwrap(),
            ] {
                let names =
                    sophia_namespace_client::Namespace::open(std::path::Path::new(dir)).unwrap();
                wrong_relay(names.connect("roles/status").unwrap(), wrong);
            }
            publish("a", id);
            wait("expired");
            assert_eq!(settle("renew", Some(id)).1["status"], "done");
            assert_eq!(
                settle("list", None).1["grants"].as_array().unwrap().len(),
                2
            );
            let (previous, _) = status(dir, relay.try_clone().unwrap());
            drop(previous);
            let (auth, _) = status(dir, relay);
            assert_eq!(settle("revoke-all", None).1["status"], "done");
            drop((auth, other));
        }
        "second" => {
            let a = Some(wait("a").parse().unwrap());
            assert_eq!(settle("revoke", a).1["status"], "unknown");
            assert_eq!(settle("renew", a).1["status"], "unknown");
            assert_eq!(settle("list", None).1["grants"], serde_json::json!([]));
            let (relay, result) = settle("issue", None);
            let id = result["grant"].as_u64().unwrap();
            let dir = result["directory"].as_str().unwrap();
            let (mut auth, offset) = status(dir, relay);
            let events = open(&mut auth.role, auth.root, b"events");
            let tag = auth.role.read(events, offset, 4096).unwrap();
            auth.role.poll().unwrap();
            publish("b", id);
            wait("supervised");
            // A timeout would mean expiry never woke the retained read.
            match auth.role.wait(tag, Instant::now() + Duration::from_secs(5)) {
                Ok(Reply::Error(e)) => assert_eq!(e.0, 116),
                Err(sophia_9p_client::pipeline::PipelineError::Io(
                    std::io::ErrorKind::UnexpectedEof
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::BrokenPipe,
                )) => (),
                r => panic!("read across expiry: {r:?}"),
            }
            assert_eq!(settle("renew", Some(id)).1["status"], "unknown");
            publish("expired", id);
        }
        "third" => {
            wait("b");
            assert_eq!(settle("issue", None).1["status"], "unavailable");
            assert_eq!(settle("revoke-all", None).1["status"], "done");
            publish("full", 1);
        }
        _ => unreachable!(),
    }
}

// A failed SDK Client shuts down both streams, including all duplicates.
// Drive the two conversations directly so the refusal itself is observable
// while the other grant and the terminal keep their relays.
fn wrong_relay(role: UnixStream, wrong: UnixStream) {
    use sophia_9p_client::pipeline::PipelineLimits;
    let end = Instant::now() + Duration::from_secs(3);
    let wire = |s| Pipeline::over(s, PipelineLimits::default(), Duration::from_secs(2)).unwrap();
    let mut grant = wire(wrong);
    let mut target = wire(role);
    let (t, root) = grant.attach(b"", b"sophia-launch-relay-v1").unwrap();
    assert!(matches!(grant.wait(t, end), Ok(Reply::Attach(_))));
    let (t, rpc) = grant.walk(root, &[b"rpc"]).unwrap();
    assert!(matches!(grant.wait(t,end),Ok(Reply::Walk(q)) if q.len()==1));
    let t = grant.lopen(rpc, 2).unwrap();
    assert!(matches!(grant.wait(t, end), Ok(Reply::Lopen { .. })));
    let (t, fid) = target.auth(NAMESPACE_CLIENT_UNAME, b"inspection").unwrap();
    assert!(matches!(target.wait(t, end), Ok(Reply::Auth(_))));
    let t = target.read(fid, 0, 40).unwrap();
    let Reply::Read(challenge) = target.wait(t, end).unwrap() else {
        panic!("missing challenge")
    };
    assert_eq!(challenge.len(), 40);
    let t = grant.write(rpc, 0, &challenge).unwrap();
    assert_eq!(grant.wait(t, end).unwrap(), Reply::Write(40));
    let t = grant.read(rpc, 0, 8).unwrap();
    let Reply::Read(status) = grant.wait(t, end).unwrap() else {
        panic!("missing relay status")
    };
    assert_eq!(status.len(), 8);
    if status[4..] == [0; 4] {
        let t = target.read(fid, 40, 8).unwrap();
        assert!(matches!(target.wait(t,end),Ok(Reply::Error(e)) if matches!(e.0,13|116)));
        let t = grant.write(rpc, 0, &challenge).unwrap();
        assert_eq!(grant.wait(t, end).unwrap(), Reply::Write(40));
        let t = grant.read(rpc, 0, 8).unwrap();
        let Reply::Read(replayed) = grant.wait(t, end).unwrap() else {
            panic!("missing replay status")
        };
        assert_eq!(replayed.len(), 8);
        assert_ne!(replayed[4..], [0; 4]);
    }
}
