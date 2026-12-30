//! Drive a real Session launch against the system service and a private Factotum.
use sophia_9p::Errno;
use sophia_launch_authentication::{
    LaunchCoordinator, LaunchPolicy, LaunchService,
    headless::{Error, HeadlessSession},
};
use sophia_protocol::{
    ClientAuthenticationMethod,
    service_files::{ServiceFileCandidate, ServiceState, SystemFacts},
};
use sophia_runtime::service_files::HostServices;
use sophia_runtime::{LAUNCH_AUTH_FD_ENV, ProtectionDomainRole, SERVICE_FD_ENV};
use std::{
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

#[path = "../../tests/support/service_peer.rs"]
mod service_peer;
#[path = "../../tests/support/agent.rs"]
mod shared;
use service_peer::Peer;

fn sample(used: u64) -> ServiceState<SystemFacts> {
    ServiceState::Available(SystemFacts {
        memory: Some(sophia_protocol::service_files::ServiceUsage {
            total_bytes: 1000,
            used_bytes: used,
        }),
        ..SystemFacts::default()
    })
}

fn snapshot(demand_generation: u64, used: u64) -> ServiceFileCandidate {
    ServiceFileCandidate::SystemSnapshot {
        demand_generation,
        state: sample(used),
    }
}

fn child(value: String) {
    use sophia_9p_client::client::{Client, ClientError, ClientLimits};

    assert_ne!(value, std::env::var(LAUNCH_AUTH_FD_ENV).unwrap());
    for key in ["HOME", "PATH", "PROBE_ROLE_FD", "SOPHIA_SERVICE_9P_SOCKET"] {
        assert!(std::env::var_os(key).is_none());
    }
    assert_eq!(
        std::fs::File::open("/private/var/empty")
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let fd = value.parse::<i32>().unwrap();
    assert!(fd >= 3);
    let role = UnixStream::from(sophia_linux_peer::duplicate_inherited_fd(fd).unwrap());
    {
        let mut bare = Client::over(role.try_clone().unwrap(), ClientLimits::default()).unwrap();
        assert!(matches!(
            bare.attach(b"service", b"provider"),
            Err(ClientError::Remote(Errno::EACCES))
        ));
    }
    let relay = sophia_runtime::inherited_launch_channel().unwrap();
    let mut login =
        sophia_launch_client::Client::over(role, relay, b"service", b"provider").unwrap();
    while !login.ready() {
        login.poll().unwrap();
        login.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let mut client = login.into_authenticated().unwrap();
    let (tag, _) = client.role.walk(client.root, &[b"system"]).unwrap();
    assert!(matches!(
        client
            .role
            .wait(tag, Instant::now() + Duration::from_secs(5)),
        Ok(sophia_9p_client::pipeline::Reply::Error(Errno::ENOENT))
    ));
    let mut peer = Peer::negotiate(client.role, client.root);
    match peer.epoch {
        1 => {
            let inactive = peer.demand(false);
            assert_eq!(peer.try_submit(snapshot(inactive, 100)), Err(Errno::ESTALE));
            let active = peer.demand(true);
            peer.submit(snapshot(active, 250));
            assert!(peer.demand(false) > active);
            let resumed = peer.demand(true);
            assert_eq!(peer.try_submit(snapshot(active, 300)), Err(Errno::ESTALE));
            peer.submit(snapshot(resumed, 500));
            // Exit with current facts. Session must withdraw them on its own.
            peer.events();
        }
        2 => {
            let active = peer.demand(true);
            peer.submit(snapshot(active, 750));
            peer.events();
            std::thread::sleep(Duration::from_secs(60));
            panic!("silent provider was never retired");
        }
        epoch => panic!("unexpected epoch {epoch}"),
    }
}

fn published(session: &mut HeadlessSession, generation: u64) {
    let context = session.admitted(Instant::now()).unwrap().unwrap();
    assert_eq!(context.namespace.id.raw(), 1);
    assert_eq!(
        context.auth_provenance.method,
        ClientAuthenticationMethod::FactotumLaunch {
            principal: 11,
            launch_generation: generation
        }
    );
    println!("PROVIDER published {generation}");
}

fn until(
    agent: &mut shared::Agent,
    session: &mut HeadlessSession,
    done: impl Fn(&mut HeadlessSession) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(12);
    while !done(session) {
        let now = Instant::now();
        assert!(now < deadline, "provider progress deadline");
        agent.owner.poll(now).unwrap();
        session.poll(now).unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub fn run() {
    if let Ok(value) = std::env::var(SERVICE_FD_ENV) {
        return child(value);
    }
    #[cfg(sophia_puredarwin)]
    let program = std::path::PathBuf::from("/channel-probe");
    #[cfg(not(sophia_puredarwin))]
    let program = std::env::current_exe().unwrap().canonicalize().unwrap();
    std::fs::File::open("/private/var/empty").unwrap();
    let service = LaunchService::default();
    let mut coordinator = LaunchCoordinator::new(service.clone(), shared::namespaces());
    let mut agent = shared::Agent::new();
    assert!(service.publish(Some(agent.ingress.clone())));
    agent.until(&mut coordinator, LaunchCoordinator::ready);
    let system = HostServices::new(false);
    let mut session = HeadlessSession::new(
        coordinator,
        system.clone(),
        program,
        LaunchPolicy {
            principal: 11,
            namespace: 1,
            audience: 11,
            role: ProtectionDomainRole::ServiceProvider,
        },
        Instant::now(),
    )
    .unwrap();
    until(&mut agent, &mut session, |_| {
        system.state().system.demand().is_some()
    });
    assert!(!system.state().system.demand().unwrap().active);
    system.state().system.set_readers(1, Instant::now());
    until(&mut agent, &mut session, |_| {
        system.state().system.current().1 == sample(250)
    });
    published(&mut session, 1);

    let locked = Instant::now();
    system.state().set_locked(true, locked);
    assert_eq!(system.state().system.current().1, ServiceState::Waiting);
    println!("PROVIDER locked");
    // Preserve the one-second minimum between accepted samples.
    until(&mut agent, &mut session, |_| {
        locked.elapsed() >= Duration::from_secs(1)
    });
    system.state().set_locked(false, Instant::now());
    until(&mut agent, &mut session, |_| {
        system.state().system.current().1 == sample(500)
    });
    println!("PROVIDER resumed");

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let now = Instant::now();
        assert!(now < deadline);
        agent.owner.poll(now).unwrap();
        if let Err(error) = session.poll(now) {
            assert!(
                matches!(error, Error::Ended | Error::Login(Errno::ESTALE)),
                "{error:?}"
            );
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(system.state().system.demand().is_none());
    assert_eq!(system.state().system.current().1, ServiceState::Waiting);
    until(&mut agent, &mut session, |s| s.retry_at().is_some());
    println!("PROVIDER retired 1");
    until(&mut agent, &mut session, |_| {
        system.state().system.current().1 == sample(750)
    });
    published(&mut session, 2);
    until(&mut agent, &mut session, |_| {
        system.state().system.current().1 == ServiceState::Waiting
    });
    assert!(system.state().system.demand().unwrap().active);
    println!("PROVIDER expired");

    // Advance the owner clock to the 30-second failure deadline.
    let failed = system.state().system.deadline().unwrap();
    let start = Instant::now();
    assert!(matches!(session.poll(failed), Err(Error::Silent)));
    assert!(system.state().system.demand().is_none());
    println!("PROVIDER silent");
    session.stop().unwrap();
    while !session.stopped() {
        assert!(start.elapsed() < Duration::from_secs(5));
        let now = failed + start.elapsed();
        agent.owner.poll(now).unwrap();
        session.poll(now).unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("PROVIDER retired 2");
}
