//! Capture the Session worker's actual grant records in an isolated test process.
use super::*;

#[test]
fn reduced_policy_restart_does_not_republish_a_previous_issuer() {
    use std::io::Read;
    let mut f = Fixture::new();
    f.auth.coordinator.configure_issuers(1).unwrap();
    let (_service, assignment) = observer(&f);
    let mut pending = f
        .service
        .start_with(
            f.request(),
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
            Some(assignment),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let issuer = loop {
        assert!(Instant::now() < deadline);
        f.auth.tick();
        if let Some(child) = pending
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            break child;
        }
    };
    let path = issuer
        .names
        .as_ref()
        .unwrap()
        .current()
        .unwrap()
        .directory()
        .join("provision");
    let mut retained = UnixStream::connect(&path).unwrap();
    retained
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    assert_eq!(wire::call(&mut retained, &wire::version())[4], 101);
    drop(issuer);
    f.reclaimed();
    drop(f);
    let mut reduced = Fixture::new();
    let mut pending = reduced.start();
    let deadline = Instant::now() + Duration::from_secs(10);
    let ordinary = loop {
        assert!(Instant::now() < deadline);
        reduced.auth.tick();
        if let Some(child) = pending
            .poll(
                &mut reduced.auth.coordinator,
                reduced.wake.notifier(),
                Instant::now(),
            )
            .unwrap()
        {
            break child;
        }
    };
    assert!(
        !ordinary
            .names
            .as_ref()
            .unwrap()
            .current()
            .unwrap()
            .directory()
            .join("provision")
            .exists()
    );
    assert!(UnixStream::connect(path).is_err());
    assert_eq!(retained.read(&mut [0]).unwrap(), 0);
    drop(ordinary);
    reduced.reclaimed();
}

pub(super) fn grant_pressure(a: &str, b: &str) -> Vec<Pipeline> {
    use sophia_9p_client::pipeline::PipelineLimits;
    let mut held = Vec::new();
    for dir in [a, b] {
        let names = sophia_namespace_client::Namespace::open(std::path::Path::new(dir)).unwrap();
        for _ in 0..4 {
            let end = Instant::now() + Duration::from_secs(3);
            let mut role = Pipeline::over(
                names.connect("roles/portal").unwrap(),
                PipelineLimits::default(),
                Duration::from_secs(2),
            )
            .unwrap();
            let (t, fid) = role.auth(NAMESPACE_CLIENT_UNAME, b"portal-client").unwrap();
            assert!(matches!(role.wait(t, end), Ok(Reply::Auth(_))));
            let t = role.read(fid, 0, 40).unwrap();
            assert!(matches!(role.wait(t,end),Ok(Reply::Read(v)) if v.len()==40));
            held.push(role);
        }
    }
    let names = sophia_namespace_client::Namespace::open(std::path::Path::new(a)).unwrap();
    let mut ninth = names.connect("roles/status").unwrap();
    use std::io::Read;
    ninth.set_nonblocking(false).unwrap();
    ninth
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(ninth.read(&mut [0u8]).unwrap(), 0);
    held
}

/// Eight grant peers are holding real challenges. The other endpoints
/// use the same coordinator and Factotum ingress.
pub(super) fn supervised_share(
    f: &mut Fixture,
    active: &mut RunningNamespaceClient,
    reports: &std::path::Path,
) {
    use sophia_9p::{ConnectionId, Errno, Limits, ReadOutcome, unix::Server};
    use sophia_factotum::{export::FactotumExport, proto::Settings};
    let server = Server::new(
        FactotumExport::new(Settings {
            owner: "test".into(),
            pam_service: "test".into(),
        }),
        Limits::default(),
    )
    .unwrap();
    let coordinator = &mut f.auth.coordinator;
    let worker = coordinator
        .worker_authority(
            active.registration.as_ref().unwrap().registration(),
            active.supervisor.as_mut().unwrap(),
            Instant::now(),
        )
        .unwrap();
    let mut endpoints: Vec<_> = (0..5)
        .map(|_| {
            coordinator
                .endpoint()
                .bind(worker.clone(), b"role".to_vec(), b"role".to_vec())
                .unwrap()
        })
        .collect();
    let mut held = Vec::new();
    let end = Instant::now() + Duration::from_secs(3);
    for n in 0..24 {
        let mut owner = endpoints[n / 8]
            .create(ConnectionId(100 + n as u64), Instant::now(), server.wake())
            .unwrap();
        let attempt = owner.begin(sophia_9p::Fid(1), Instant::now()).unwrap();
        loop {
            assert!(Instant::now() < end);
            f.auth.tick();
            if let ReadOutcome::Ready(v) = owner.read(attempt, 0, 40, Instant::now()).unwrap() {
                assert_eq!(v.len(), 40);
                break;
            }
        }
        held.push(owner);
    }
    assert!(matches!(
        endpoints[3].create(ConnectionId(200), Instant::now(), server.wake()),
        Err(Errno::EAGAIN)
    ));
    std::fs::write(reports.join("supervised"), "ready").unwrap();
    for owner in &mut held {
        owner.close(Instant::now());
    }
    let cleanup = Instant::now() + Duration::from_secs(5);
    while !held.is_empty() {
        assert!(
            Instant::now() < cleanup,
            "{} cancellations pending",
            held.len()
        );
        f.auth.tick();
        held.retain_mut(|owner| {
            let _ = owner.poll(Instant::now());
            !owner.drained()
        });
    }
    // Release returns credit only after remote cancellation. Claim all
    // slots through distinct endpoints before allowing the next attach.
    while held.len() < 32 {
        assert!(
            Instant::now() < cleanup,
            "only {} returned slots",
            held.len()
        );
        let n = held.len();
        match endpoints[n / 8].create(ConnectionId(201 + n as u64), Instant::now(), server.wake()) {
            Ok(owner) => held.push(owner),
            Err(Errno::EAGAIN) => f.auth.tick(),
            Err(error) => panic!("transport cleanup: {error:?}"),
        }
    }
    assert!(matches!(
        endpoints[4].create(ConnectionId(240), Instant::now(), server.wake()),
        Err(Errno::EAGAIN)
    ));
}

#[test]
#[ignore = "isolates the global tracing subscriber in a subprocess"]
fn grant_journal_child() {
    tracing_subscriber::fmt()
        .with_ansi(false)
        .without_time()
        .with_level(false)
        .with_target(false)
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::INFO)
        .init();
    run(None, None);
}

#[test]
fn grant_journal_identifies_each_transition_without_credentials() {
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--nocapture", "grant_journal_child"])
        .output()
        .unwrap();
    let log = String::from_utf8(child.stderr).unwrap();
    assert!(child.status.success(), "{log}");
    let rows: Vec<_> = log
        .lines()
        .filter(|l| l.contains("independent grant "))
        .collect();
    let expected = [
        ("issued", 2, None),
        ("renewed", 2, None),
        ("ended", 2, Some("revoke")),
        ("issued", 3, None),
        ("renewed", 3, None),
        ("ended", 3, Some("reset")),
        ("issued", 4, None),
        ("ended", 4, Some("channel closed")),
        ("issued", 5, None),
        ("ended", 5, Some("opener exited")),
    ];
    assert_eq!(rows.len(), expected.len(), "{rows:?}");
    for (row, (verb, id, reason)) in rows.iter().zip(expected) {
        let suffix = reason.map_or_else(String::new, |r| format!(" reason={r:?}"));
        assert_eq!(
            row.trim(),
            format!("independent grant {verb} issuer=1 grant={id} recipe=inspect{suffix}")
        );
    }
}
