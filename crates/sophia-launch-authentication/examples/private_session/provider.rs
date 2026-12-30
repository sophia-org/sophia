//! Drive a real Session launch against an empty export and a private Factotum.
use sophia_9p::{Errno, Limits};
use sophia_launch_authentication::{
    LaunchCoordinator, LaunchPolicy, LaunchService,
    headless::{Error, HeadlessSession},
};
use sophia_protocol::ClientAuthenticationMethod;
use sophia_runtime::{LAUNCH_AUTH_FD_ENV, ProtectionDomainRole, SERVICE_FD_ENV};
use std::{
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

#[path = "../../tests/support/empty_root.rs"]
mod empty_root;
#[path = "../../tests/support/agent.rs"]
mod shared;
use empty_root::Root;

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
    let (tag, _) = client.role.walk(client.root, &[b"absent"]).unwrap();
    assert!(matches!(
        client
            .role
            .wait(tag, Instant::now() + Duration::from_secs(5)),
        Ok(sophia_9p_client::pipeline::Reply::Error(Errno::ENOENT))
    ));
    // The owner sees this walk only after the child checked the first reply.
    let (tag, _) = client.role.walk(client.root, &[b"api"]).unwrap();
    let _ = client
        .role
        .wait(tag, Instant::now() + Duration::from_secs(5));
    // Keep custody until Session retires this generation.
    std::thread::sleep(Duration::from_secs(15));
    drop(client);
    panic!("provider was never retired");
}

fn until(
    agent: &mut shared::Agent,
    session: &mut HeadlessSession<Root>,
    done: impl Fn(&mut HeadlessSession<Root>) -> bool,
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
    let mut session = HeadlessSession::new(coordinator);
    let start = |s: &mut HeadlessSession<Root>, principal, role| {
        s.start(
            program.clone(),
            LaunchPolicy {
                principal,
                namespace: 1,
                audience: 2,
                role,
            },
            Root::default(),
            Limits::default(),
            Instant::now(),
        )
    };
    let role = ProtectionDomainRole::ServiceProvider;
    assert!(matches!(
        start(&mut session, 1, ProtectionDomainRole::MetadataShell),
        Err(Error::Registration(
            sophia_launch_authentication::Error::Invalid
        ))
    ));
    let cancelled = start(&mut session, 1, role).unwrap();
    session.stop().unwrap();
    assert!(matches!(start(&mut session, 1, role), Err(Error::Busy)));
    until(&mut agent, &mut session, |s| s.ready());
    let mut previous = cancelled.launch_generation();
    for principal in [2, 3] {
        let generation = start(&mut session, principal, role)
            .unwrap()
            .launch_generation();
        assert!(generation > previous);
        previous = generation;
        until(&mut agent, &mut session, |s| {
            let Some((context, root)) = s.admitted(Instant::now()).unwrap() else {
                return false;
            };
            assert_eq!(context.namespace.id.raw(), 1);
            assert_eq!(
                context.auth_provenance.method,
                ClientAuthenticationMethod::FactotumLaunch {
                    principal,
                    launch_generation: generation
                }
            );
            root.api_requested
        });
        println!("PROVIDER admitted {generation}");
        session.stop().unwrap();
        assert!(session.admitted(Instant::now()).unwrap().is_none());
        assert!(matches!(
            start(&mut session, principal, role),
            Err(Error::Busy)
        ));
        until(&mut agent, &mut session, |s| s.ready());
        println!("PROVIDER retired {generation}");
    }
}
