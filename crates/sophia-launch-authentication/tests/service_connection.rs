//! A provider and a reader, each in its own sandbox, sign in through one real
//! Factotum and pass one value between them. The children are this test binary.
#![cfg(target_os = "linux")]

#[path = "support/agent.rs"]
mod shared;

use sophia_9p::Errno;
use sophia_9p_client::client::{Client, ClientError, ClientLimits};
use sophia_9p_client::pipeline::{Pipeline, Reply};
use sophia_9p_client::records::Fid;
use sophia_launch_authentication::files::EndpointBudget;
use sophia_launch_authentication::{
    LaunchCoordinator, LaunchPolicy, LaunchService, Phase, Registration,
};
use sophia_protocol::service_files::*;
use sophia_runtime::service_files::{ServiceFileTransport, ServiceTurn, SystemService};
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionDomainSpec,
    ProtectionPath, SOPHIA_SERVICE_9P_SOCKET_ENV, SupervisedProcessKind,
};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SAMPLE: ServiceState<SystemFacts> = ServiceState::Available(SystemFacts {
    cpu_busy_permille: Some(250),
    logical_cpus: Some(8),
    memory: None,
    swap: None,
});

struct Session {
    agent: shared::Agent,
    coordinator: LaunchCoordinator,
    budget: EndpointBudget,
    service: SystemService,
    root: PathBuf,
}

struct Launch {
    id: Registration,
    supervisor: ProcessSupervisor,
    transport: ServiceFileTransport,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Session {
    fn new(label: &str) -> Self {
        let publication = LaunchService::default();
        let mut coordinator = LaunchCoordinator::new(publication.clone(), shared::namespaces());
        let mut agent = shared::Agent::new();
        assert!(publication.publish(Some(agent.ingress.clone())));
        agent.until(&mut coordinator, LaunchCoordinator::ready);
        let root = std::env::temp_dir().join(format!("t110-{label}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        Self {
            agent,
            budget: coordinator.endpoint(),
            coordinator,
            service: SystemService::new(false),
            root,
        }
    }

    fn tick(&mut self) {
        self.agent.owner.poll(Instant::now()).unwrap();
        self.coordinator.poll(Instant::now()).unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }

    /// Launch `child`, one of the ignored tests below, or an idle program.
    fn launch(&mut self, profile: ServiceProfile, child: Option<&str>) -> Launch {
        let (name, role, kind) = match profile {
            ServiceProfile::Reader => (
                "reader",
                ProtectionDomainRole::MetadataShell,
                SupervisedProcessKind::Shell,
            ),
            ServiceProfile::Provider(_) => (
                "provider",
                ProtectionDomainRole::ServiceProvider,
                SupervisedProcessKind::ServiceProvider,
            ),
        };
        let mut transport = ServiceFileTransport::bind(
            self.root.join(name),
            rustix::process::geteuid().as_raw(),
            profile,
            ServiceFileLimits::default(),
            self.service.clone(),
        )
        .unwrap();
        let program = std::env::current_exe().unwrap();
        let domain = ProtectionDomainSpec::bubblewrap([role])
            .unwrap()
            .path(ProtectionPath::read_only(&program))
            .unwrap()
            .path(ProtectionPath::read_only(self.root.join(name)))
            .unwrap();
        let spec = match child {
            Some(child) => ProcessLaunchSpec::new(&program)
                .arg("--ignored")
                .arg("--exact")
                .arg(child)
                .arg("--nocapture"),
            None => ProcessLaunchSpec::new("/usr/bin/sleep").arg("30"),
        };
        let mut supervisor = ProcessSupervisor::new(
            kind,
            spec.env(SOPHIA_SERVICE_9P_SOCKET_ENV, transport.socket_path())
                .protection_domain(domain),
        );
        let id = self
            .coordinator
            .reserve(
                LaunchPolicy {
                    principal: 1,
                    namespace: 1,
                    audience: 2,
                    role,
                },
                Instant::now(),
            )
            .unwrap();
        self.agent
            .until(&mut self.coordinator, |c| c.phase(id) == Some(Phase::Ready));
        let channel = self.coordinator.take_channel(id, Instant::now()).unwrap();
        supervisor.start_with_launch_channel(channel).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self
            .coordinator
            .activate(id, &mut supervisor, Instant::now())
            .unwrap()
        {
            assert!(Instant::now() < deadline, "{name} activation");
            self.tick();
        }
        let worker = self
            .coordinator
            .worker_authority(id, &mut supervisor, Instant::now())
            .unwrap();
        let login = self
            .budget
            .bind(worker, b"service".to_vec(), name.into())
            .unwrap();
        transport
            .authorize(&supervisor, Box::new(login), Instant::now())
            .unwrap();
        Launch {
            id,
            supervisor,
            transport,
        }
    }

    /// Reap a child that has nothing left to do, and check its own assertions.
    fn finish(&mut self, launch: &mut Launch) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while launch.supervisor.poll().unwrap().is_none() {
            assert!(Instant::now() < deadline, "child did not exit");
            self.tick();
        }
        assert!(launch.supervisor.take_exit_status().unwrap().success());
        let _ = self.coordinator.revoke(launch.id, Instant::now());
    }
}

#[test]
fn a_value_crosses_two_sandboxes_and_leaves_with_its_provider() {
    let mut session = Session::new("value");
    let mut provider = session.launch(
        ServiceProfile::Provider(ServiceId::System),
        Some("provider_child"),
    );
    // This process is not the one launched, and cannot disturb it.
    let _stranger = UnixStream::connect(provider.transport.socket_path()).unwrap();
    let mut reader = session.launch(ServiceProfile::Reader, Some("reader_child"));

    let deadline = Instant::now() + Duration::from_secs(15);
    let (mut reader_ends, mut provider_ended, mut published) = (0, false, false);
    while !provider_ended {
        assert!(
            Instant::now() < deadline,
            "reader ended {reader_ends} times"
        );
        session.tick();
        // The reader's first connection is refused, then it signs in properly.
        if reader.transport.poll(Instant::now()).unwrap() == ServiceTurn::Ended {
            reader_ends += 1;
        }
        provider_ended = provider.transport.poll(Instant::now()).unwrap() == ServiceTurn::Ended;
        published |= session.service.state().current().1 == SAMPLE;
    }
    assert!(published);
    assert_eq!(reader_ends, 2);
    assert_eq!(session.service.state().readers(), 0);
    assert_eq!(session.service.state().current().1, ServiceState::Waiting);
    assert_eq!(session.service.state().demand(), None);
    session.finish(&mut reader);
    session.finish(&mut provider);
}

#[test]
fn a_provider_that_never_connects_fails_after_ten_seconds() {
    let mut session = Session::new("silent");
    let mut provider = session.launch(ServiceProfile::Provider(ServiceId::System), None);
    let now = Instant::now();
    let transport = &mut provider.transport;
    assert_eq!(transport.poll(now).unwrap(), ServiceTurn::Waiting);
    let late = now + Duration::from_secs(10);
    assert_eq!(transport.poll(late).unwrap(), ServiceTurn::Ended);
    // One launch is one failure, and it cannot connect afterwards.
    assert_eq!(transport.poll(late).unwrap(), ServiceTurn::Waiting);
    provider.supervisor.terminate().unwrap();
}

#[test]
fn an_unprotected_process_is_never_authorized() {
    let mut session = Session::new("bare");
    let mut provider = session.launch(ServiceProfile::Provider(ServiceId::System), None);
    let worker = session
        .coordinator
        .worker_authority(provider.id, &mut provider.supervisor, Instant::now())
        .unwrap();
    let login = session
        .budget
        .bind(worker, b"service".to_vec(), b"provider".to_vec())
        .unwrap();
    let bare = ProcessSupervisor::new(
        SupervisedProcessKind::ServiceProvider,
        ProcessLaunchSpec::new("/usr/bin/true"),
    );
    assert!(
        provider
            .transport
            .authorize(&bare, Box::new(login), Instant::now())
            .is_err()
    );
    provider.supervisor.terminate().unwrap();
}

/// The files of one signed-in connection, from inside a sandbox.
struct Peer {
    pipe: Pipeline,
    root: Fid,
    events: Fid,
    epoch: u64,
    offset: u64,
    submission: u64,
}

fn answer(pipe: &mut Pipeline, tag: sophia_9p_client::records::Tag) -> Reply {
    pipe.wait(tag, Instant::now() + Duration::from_secs(5))
        .unwrap()
}

fn open(pipe: &mut Pipeline, root: Fid, name: &[u8], mode: u32) -> Fid {
    let (tag, fid) = pipe.walk(root, &[name]).unwrap();
    assert!(matches!(answer(pipe, tag), Reply::Walk(_)));
    let tag = pipe.lopen(fid, mode).unwrap();
    assert!(matches!(answer(pipe, tag), Reply::Lopen { .. }));
    fid
}

fn write(pipe: &mut Pipeline, fid: Fid, bytes: &[u8]) {
    let tag = pipe.write(fid, 0, bytes).unwrap();
    assert_eq!(answer(pipe, tag), Reply::Write(bytes.len() as u32));
}

fn read(pipe: &mut Pipeline, fid: Fid, offset: u64) -> Vec<u8> {
    let tag = pipe.read(fid, offset, 4096).unwrap();
    match answer(pipe, tag) {
        Reply::Read(bytes) => bytes,
        other => panic!("{other:?}"),
    }
}

impl Peer {
    fn sign_in(profile: &[u8]) -> Self {
        let socket = std::env::var_os(SOPHIA_SERVICE_9P_SOCKET_ENV).unwrap();
        let role = UnixStream::connect(socket).unwrap();
        let relay = sophia_runtime::inherited_launch_channel().unwrap();
        let mut login =
            sophia_launch_client::Client::over(role, relay, b"service", profile).unwrap();
        while !login.ready() {
            login.poll().unwrap();
            login.wait_for_io(Duration::from_millis(10)).unwrap();
        }
        let signed_in = login.into_authenticated().unwrap();
        let (mut pipe, root) = (signed_in.role, signed_in.root);
        let api = open(&mut pipe, root, b"api", 0);
        let api = String::from_utf8(read(&mut pipe, api, 0)).unwrap();
        let epoch = api
            .split_whitespace()
            .find_map(|word| word.strip_prefix("epoch="))
            .unwrap()
            .parse()
            .unwrap();
        let events = open(&mut pipe, root, b"events", 0);
        let mut peer = Self {
            pipe,
            root,
            events,
            epoch,
            offset: 0,
            submission: 0,
        };
        peer.submit(ServiceFileCandidate::Negotiate {
            minimum_revision: 1,
            maximum_revision: 1,
        });
        peer
    }

    fn submit(&mut self, value: ServiceFileCandidate) {
        self.submission += 1;
        let bytes = encode_service_file_candidate(self.epoch, self.submission, value).unwrap();
        let control = ServiceFileSubmit {
            connection_epoch: self.epoch,
            submission_id: self.submission,
            candidate_bytes: bytes.len() as u32,
        };
        let transaction = open(&mut self.pipe, self.root, b"transaction", 2);
        write(&mut self.pipe, transaction, &bytes);
        let submit = open(&mut self.pipe, self.root, b"submit", 1);
        write(&mut self.pipe, submit, &control.encode().unwrap());
        for fid in [transaction, submit] {
            let tag = self.pipe.clunk(fid).unwrap();
            answer(&mut self.pipe, tag);
        }
    }

    /// Wait for the next events, acknowledge them and return them.
    fn events(&mut self) -> Vec<ServiceFileEvent> {
        let bytes = read(&mut self.pipe, self.events, self.offset);
        self.offset += bytes.len() as u64;
        let (mut rest, mut events, mut sequence) = (&bytes[..], Vec::new(), 0);
        while !rest.is_empty() {
            let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
            let (header, event) = decode_service_file_event(&rest[..size]).unwrap();
            sequence = header.sequence;
            events.push(event);
            rest = &rest[size..];
        }
        let ack = open(&mut self.pipe, self.root, b"ack", 1);
        let record = ServiceFileAck {
            connection_epoch: self.epoch,
            sequence,
        };
        write(&mut self.pipe, ack, &record.encode().unwrap());
        let tag = self.pipe.clunk(ack).unwrap();
        answer(&mut self.pipe, tag);
        events
    }

    fn demand(&mut self, wanted: bool) -> u64 {
        loop {
            for event in self.events() {
                if let ServiceFileEvent::Demand { generation, active } = event
                    && active == wanted
                {
                    return generation;
                }
            }
        }
    }
}

#[test]
#[ignore = "run by its parent test inside a provider sandbox"]
fn provider_child() {
    let mut peer = Peer::sign_in(b"provider");
    let demand_generation = peer.demand(true);
    peer.submit(ServiceFileCandidate::SystemSnapshot {
        demand_generation,
        state: SAMPLE,
    });
    // The only reader leaves once it has the value.
    assert!(peer.demand(false) > demand_generation);
}

#[test]
#[ignore = "run by its parent test inside a shell sandbox"]
fn reader_child() {
    let socket = std::env::var_os(SOPHIA_SERVICE_9P_SOCKET_ENV).unwrap();
    {
        let stream = UnixStream::connect(socket).unwrap();
        let mut bare = Client::over(stream, ClientLimits::default()).unwrap();
        assert!(matches!(
            bare.attach(b"service", b"reader"),
            Err(ClientError::Remote(Errno::EACCES))
        ));
    }
    let mut peer = Peer::sign_in(b"reader");
    loop {
        let published = peer
            .events()
            .iter()
            .any(|event| matches!(event, ServiceFileEvent::SystemPublished { .. }));
        if !published {
            continue;
        }
        let system = open(&mut peer.pipe, peer.root, b"system", 0);
        let bytes = read(&mut peer.pipe, system, 0);
        let tag = peer.pipe.clunk(system).unwrap();
        answer(&mut peer.pipe, tag);
        match decode_service_file_object(&bytes).unwrap().1 {
            ServiceFileObject::System { state, .. } if state == SAMPLE => return,
            ServiceFileObject::System { state, .. } => assert_eq!(state, ServiceState::Waiting),
            other => panic!("{other:?}"),
        }
    }
}
