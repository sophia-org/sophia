//! An application logs in as it does in a session: a real process with its own
//! launch channel, the SDK's login client, Factotum, and the window connection
//! that serves it. Only the grant and the listening sockets are supplied here.
//! It runs unconfined, so this is no evidence for a protected role.
use super::*;
use crate::Registration;
use sophia_9p_authority::windows::{ImagePath, WindowConnection};
use sophia_9p_client::pipeline::Reply;
use sophia_protocol::{
    NamespaceId,
    namespace_view::{EndpointProtocol, ServiceReference},
};
use sophia_runtime::{
    EndpointGrantLease, EndpointGrantPolicy, NamespaceRegistry, SupervisorEvent,
    authenticated_files::FileAuthenticationFactory,
};
use std::{
    io::{ErrorKind, Read, Write},
    os::{
        fd::{AsFd, OwnedFd},
        unix::{fs::DirBuilderExt, net::UnixListener},
    },
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[cfg(all(target_os = "macos", feature = "experimental-procage-wm"))]
#[path = "procage_wm.rs"]
mod procage_wm;

const SOCKETS: &str = "SOPHIA_LOGIN_RUN_SOCKETS";
const SERVICE: &[u8] = b"application";
const AUDIENCE: u64 = 2;

struct Session {
    agent: Agent,
    coordinator: LaunchCoordinator,
    namespaces: Arc<Mutex<NamespaceRegistry>>,
}

struct Application {
    registration: Registration,
    supervisor: ProcessSupervisor,
    grant: EndpointGrantLease,
    role: Option<UnixStream>,
    report: UnixStream,
}

struct Directory(PathBuf);
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Session {
    fn new() -> Self {
        let service = LaunchService::default();
        let namespaces = namespaces();
        let mut coordinator = LaunchCoordinator::new(service.clone(), namespaces.clone());
        let mut agent = Agent::new();
        assert!(service.publish(Some(agent.ingress.clone())));
        agent.until(&mut coordinator, LaunchCoordinator::ready);
        Self {
            agent,
            coordinator,
            namespaces,
        }
    }

    /// Turns the owners until `step` has an answer.
    fn until<T>(&mut self, what: &str, mut step: impl FnMut(&mut Self) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() < deadline, "no progress: {what}");
            self.agent.owner.poll(Instant::now()).unwrap();
            self.coordinator.poll(Instant::now()).unwrap();
            if let Some(answer) = step(self) {
                return answer;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn launch(&mut self, principal: u64) -> Application {
        let policy = LaunchPolicy {
            principal,
            namespace: 1,
            audience: AUDIENCE,
            role: ProtectionDomainRole::NamespaceClient,
        };
        let registration = self.coordinator.reserve(policy, Instant::now()).unwrap();
        let grant = self
            .namespaces
            .lock()
            .unwrap()
            .grant_endpoint(EndpointGrantPolicy {
                namespace: NamespaceId::from_raw(1),
                principal,
                launch_generation: registration.launch_generation(),
                audience: AUDIENCE,
                service: ServiceReference {
                    identity: 20,
                    generation: 1,
                    protocol: EndpointProtocol::NineP2000L,
                    interface: "application".into(),
                    version: 1,
                },
            })
            .unwrap();
        self.until("registration", |s| {
            (s.coordinator.phase(registration) == Some(Phase::Ready)).then_some(())
        });

        let name = format!("sophia-login-{}-{principal}", std::process::id());
        let sockets = Directory(std::env::temp_dir().join(name));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&sockets.0)
            .unwrap();
        let [role, report] = ["role", "report"].map(|name| {
            let listener = UnixListener::bind(sockets.0.join(name)).unwrap();
            listener.set_nonblocking(true).unwrap();
            listener
        });
        let mut supervisor = ProcessSupervisor::new(
            SupervisedProcessKind::NamespaceClient,
            ProcessLaunchSpec::new(std::env::current_exe().unwrap())
                .arg("--ignored")
                .arg("--exact")
                .arg(concat!(module_path!(), "::the_application").replacen(
                    "sophia_launch_authentication::",
                    "",
                    1,
                ))
                .env(SOCKETS, &sockets.0)
                .stdin_null(),
        );
        let channel = self
            .coordinator
            .take_channel(registration, Instant::now())
            .unwrap();
        supervisor.start_host_namespace_client(channel).unwrap();
        self.until("activation", |s| {
            s.coordinator
                .activate(registration, &mut supervisor, Instant::now())
                .unwrap()
                .then_some(())
        });
        let [role, report] = [role, report].map(|listener| {
            let stream = self.until("connection", |_| listener.accept().ok()).0;
            stream.set_nonblocking(true).unwrap();
            stream
        });
        Application {
            registration,
            supervisor,
            grant,
            role: Some(role),
            report,
        }
    }

    /// What Session puts in front of the files it serves to `application`.
    fn login_of(
        &mut self,
        application: &mut Application,
        grant: &EndpointGrantLease,
    ) -> Result<Box<dyn FileAuthenticationFactory>, sophia_9p::Errno> {
        let worker = self
            .coordinator
            .worker_authority_for_audience(
                application.registration,
                AUDIENCE,
                &mut application.supervisor,
                Instant::now(),
            )
            .unwrap();
        let factory = self.coordinator.endpoint().bind_grant(
            worker,
            grant.clone(),
            grant.endpoint(),
            SERVICE.to_vec(),
            SERVICE.to_vec(),
        )?;
        Ok(Box::new(factory))
    }

    fn report(&mut self, serving: &mut WindowConnection, report: &mut UnixStream) -> String {
        self.until("report", |_| {
            serving.poll().unwrap();
            let mut text = [0; 128];
            match report.read(&mut text) {
                Ok(size) => Some(String::from_utf8(text[..size].to_vec()).unwrap()),
                Err(error) if error.kind() == ErrorKind::WouldBlock => None,
                Err(error) => panic!("report: {error}"),
            }
        })
    }
}

fn serve(stream: UnixStream, login: Box<dyn FileAuthenticationFactory>) -> WindowConnection {
    WindowConnection::adopt(
        stream,
        ImagePath::Unproved,
        std::sync::Arc::from(&b"map"[..]),
        login,
        Box::new(|| ()),
    )
    .unwrap()
    .0
}

#[test]
fn an_application_logs_in_with_its_own_grant_until_it_exits() {
    let mut session = Session::new();
    let mut first = session.launch(1);
    let mut second = session.launch(2);

    // The second is as alive and as verified as the first, and is not it.
    let own = first.grant.clone();
    let foreign = second.grant.clone();
    assert!(matches!(
        session.login_of(&mut first, &foreign),
        Err(sophia_9p::Errno::EACCES)
    ));
    let login = session.login_of(&mut first, &own).unwrap();
    let mut serving = serve(second.role.take().unwrap(), login);
    assert_eq!(
        session.report(&mut serving, &mut second.report),
        "launch authentication refused: 116"
    );
    drop(serving);

    let login = session.login_of(&mut first, &own).unwrap();
    let late = session.login_of(&mut first, &own).unwrap();
    let mut serving = serve(first.role.take().unwrap(), login);
    assert_eq!(session.report(&mut serving, &mut first.report), "in");
    let quiet = Instant::now() + Duration::from_millis(100);
    session.until("quiet application", |_| {
        assert!(serving.poll().unwrap(), "it is alive and keeps its access");
        (Instant::now() >= quiet).then_some(())
    });

    first.report.write_all(b"Q").unwrap();
    session.until("exit", |_| {
        (first.supervisor.poll().unwrap() == Some(SupervisorEvent::ProcessExited)).then_some(())
    });
    assert!(first.supervisor.take_exit_status().unwrap().success());
    // Another process still holds the application's stream open, so only the
    // exit of the launched process can end the access.
    let held = first.report.read(&mut [0]).unwrap_err();
    assert_eq!(held.kind(), ErrorKind::WouldBlock);
    session.until("end of access", |_| {
        (!serving.poll().unwrap()).then_some(())
    });
    drop(serving);
    session.until("closed stream", |_| {
        matches!(first.report.read(&mut [0]), Ok(0)).then_some(())
    });

    let (stream, _peer) = UnixStream::pair().unwrap();
    let refused = WindowConnection::adopt(
        stream,
        ImagePath::Unproved,
        std::sync::Arc::from(&b"map"[..]),
        late,
        Box::new(|| ()),
    );
    assert!(refused.is_err(), "nobody logs in for an ended application");
    session.until("retirement", |s| {
        s.coordinator
            .phase(first.registration)
            .is_none()
            .then_some(())
    });
    assert!(matches!(
        session.coordinator.worker_authority_for_audience(
            first.registration,
            AUDIENCE,
            &mut first.supervisor,
            Instant::now()
        ),
        Err(Error::Stale)
    ));
}

#[test]
fn a_busy_namespace_registry_delays_a_login_and_does_not_refuse_it() {
    let mut session = Session::new();
    let mut application = session.launch(3);
    let own = application.grant.clone();
    let hold = |session: &Session, time| {
        let (held, ready) = mpsc::sync_channel(1);
        let namespaces = session.namespaces.clone();
        let holder = std::thread::spawn(move || {
            let _namespaces = namespaces.lock().unwrap();
            held.send(()).unwrap();
            std::thread::sleep(time);
        });
        ready.recv().unwrap();
        holder
    };
    let holder = hold(&session, Duration::from_millis(100));
    let login = session.login_of(&mut application, &own).unwrap();
    holder.join().unwrap();

    // Longer than all steps before the attach take together.
    let holder = hold(&session, Duration::from_secs(1));
    let mut serving = serve(application.role.take().unwrap(), login);
    let report = session.report(&mut serving, &mut application.report);
    assert_eq!(report, "in");
    assert!(holder.is_finished(), "the attach did wait");
    application.report.write_all(b"Q").unwrap();
    session.until("exit", |_| {
        (application.supervisor.poll().unwrap() == Some(SupervisorEvent::ProcessExited))
            .then_some(())
    });
}

/// The launched program: this test program again, with only this test.
#[test]
#[ignore = "started by an_application_logs_in_with_its_own_grant_until_it_exits"]
fn the_application() {
    let sockets = PathBuf::from(std::env::var_os(SOCKETS).expect("started by the other test"));
    let relay = sophia_runtime::inherited_launch_channel().unwrap();
    let role = UnixStream::connect(sockets.join("role")).unwrap();
    let mut report = UnixStream::connect(sockets.join("report")).unwrap();
    report
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let mut application = match log_in(role, relay) {
        Ok(application) => application,
        Err(error) => return report.write_all(error.to_string().as_bytes()).unwrap(),
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    let role = &mut application.role;
    let (tag, app) = role.walk(application.root, &[b"app-v1"]).unwrap();
    assert!(matches!(role.wait(tag, deadline).unwrap(), Reply::Walk(_)));
    let tag = role.lopen(app, 2).unwrap();
    let opened = role.wait(tag, deadline).unwrap();
    assert!(matches!(opened, Reply::Lopen { .. }), "{opened:?}");

    // Leaves the stream open in a process that was never launched. It reads
    // until the server closes it.
    let held = UnixStream::from(role.as_fd().try_clone_to_owned().unwrap());
    held.set_nonblocking(false).unwrap();
    let holder = std::process::Command::new("cat")
        .stdin(OwnedFd::from(held))
        .stdout(OwnedFd::from(report.try_clone().unwrap()))
        .spawn()
        .unwrap();
    report.write_all(b"in").unwrap();
    report.read_exact(&mut [0]).unwrap();
    drop(holder);
}

fn log_in(
    role: UnixStream,
    relay: UnixStream,
) -> Result<sophia_launch_client::Authenticated, sophia_launch_client::Error> {
    let mut login = sophia_launch_client::Client::over(role, relay, SERVICE, SERVICE)?;
    while !login.ready() {
        login.poll()?;
        login.wait_for_io(Duration::from_millis(10))?;
    }
    login.into_authenticated()
}
