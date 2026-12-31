//! A provider and a reader, each in its own sandbox, sign in through one real
//! Factotum and pass one value between them. The children are this test binary,
//! using the Rust SDK, or an independent peer built from the C SDK.
#![cfg(target_os = "linux")]

#[path = "support/agent.rs"]
mod shared;
#[path = "../../sophia-session/src/live_session/service_provider/volume.rs"]
mod volume;

use sophia_9p::Errno;
use sophia_9p_client::client::{Client, ClientError, ClientLimits};
use sophia_launch_authentication::files::{EndpointBudget, RoleFileFactory};
use sophia_launch_authentication::{
    LaunchCoordinator, LaunchPolicy, LaunchService, Phase, Registration,
};
use sophia_protocol::service_files::*;
use sophia_runtime::service_files::{
    HostServices, ServiceAccess, ServiceFileTransport, ServiceTurn,
};
use sophia_runtime::{
    LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole,
    ProtectionDomainSpec, ProtectionPath, SOPHIA_SERVICE_9P_SOCKET_ENV, SupervisedProcessKind,
};
use sophia_service_client as sdk;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SAMPLE: ServiceState<SystemFacts> = ServiceState::Available(SystemFacts {
    cpu_busy_permille: Some(250),
    logical_cpus: Some(8),
    memory: None,
    swap: None,
});

/// The same value in the SDK's own types.
const SDK_SAMPLE: sdk::protocol::State =
    sdk::protocol::State::Available(sdk::protocol::SystemFacts {
        cpu_busy_permille: Some(250),
        logical_cpus: Some(8),
        memory: None,
        swap: None,
    });

const BATTERY: ServiceState<BatteryFacts> = ServiceState::Available(BatteryFacts {
    charge_permille: Some(805),
    flow: Some(BatteryFlow::Discharging),
    external_power: Some(false),
    time_left_seconds: None,
});

const SDK_BATTERY: sdk::protocol::State<sdk::protocol::BatteryFacts> =
    sdk::protocol::State::Available(sdk::protocol::BatteryFacts {
        charge_permille: Some(805),
        flow: Some(sdk::protocol::BatteryFlow::Discharging),
        external_power: Some(false),
        time_left_seconds: None,
    });

enum Program<'a> {
    Idle,
    /// One of the ignored tests below.
    Child(&'a str),
    /// The C SDK's `service_peer`.
    Peer(&'a Path),
    /// `sophia-volume`, with what Session grants it.
    Volume(&'a Path),
}

struct Session {
    agent: shared::Agent,
    coordinator: LaunchCoordinator,
    budget: EndpointBudget,
    service: HostServices,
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
            service: HostServices::new(false),
            root,
        }
    }

    fn tick(&mut self) {
        self.agent.owner.poll(Instant::now()).unwrap();
        self.coordinator.poll(Instant::now()).unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }

    fn launch(&mut self, access: ServiceAccess, program: Program<'_>) -> Launch {
        let (name, role, kind) = match &access {
            ServiceAccess::Reader { .. } => (
                "reader",
                ProtectionDomainRole::MetadataShell,
                SupervisedProcessKind::Shell,
            ),
            ServiceAccess::Provider(_) => (
                "provider",
                ProtectionDomainRole::ServiceProvider,
                SupervisedProcessKind::ServiceProvider,
            ),
        };
        let mut transport = ServiceFileTransport::bind(
            self.root.join(name),
            rustix::process::geteuid().as_raw(),
            access,
            ServiceFileLimits::default(),
            self.service.clone(),
        )
        .unwrap();
        let executable = match program {
            Program::Peer(program) | Program::Volume(program) => program.to_owned(),
            _ => std::env::current_exe().unwrap(),
        };
        let domain = ProtectionDomainSpec::linux_namespace([role])
            .unwrap()
            .path(ProtectionPath::read_only(&executable))
            .unwrap()
            .path(ProtectionPath::read_only(self.root.join(name)))
            .unwrap();
        let spec = match program {
            Program::Child(child) => ProcessLaunchSpec::new(&executable)
                .arg("--ignored")
                .arg("--exact")
                .arg(child)
                .arg("--nocapture"),
            Program::Peer(_) => ProcessLaunchSpec::new(&executable).arg(name),
            Program::Volume(_) => ProcessLaunchSpec::new(&executable),
            Program::Idle => ProcessLaunchSpec::new("/usr/bin/sleep").arg("30"),
        };
        let mut spec = spec
            .env(SOPHIA_SERVICE_9P_SOCKET_ENV, transport.socket_path())
            .protection_domain(domain);
        if let Program::Volume(_) = program {
            let directory = volume::directory().expect("a runtime directory");
            let granted = volume::grant(spec, &directory).unwrap();
            spec = granted.expect("a running sound server");
        }
        let mut supervisor = ProcessSupervisor::new(kind, spec);
        let (id, login, ()) = self.activate(&mut supervisor, name, role, |channel| (channel, ()));
        transport
            .authorize(&supervisor, Box::new(login), Instant::now())
            .unwrap();
        Launch {
            id,
            supervisor,
            transport,
        }
    }

    fn activate<T>(
        &mut self,
        supervisor: &mut ProcessSupervisor,
        name: &str,
        role: ProtectionDomainRole,
        attach: impl FnOnce(LaunchChannel) -> (LaunchChannel, T),
    ) -> (Registration, RoleFileFactory, T) {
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
        let (channel, owner) = attach(channel);
        supervisor.start_with_launch_channel(channel).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self
            .coordinator
            .activate(id, supervisor, Instant::now())
            .unwrap()
        {
            assert!(Instant::now() < deadline, "{name} activation");
            self.tick();
        }
        let worker = self
            .coordinator
            .worker_authority(id, supervisor, Instant::now())
            .unwrap();
        let login = self
            .budget
            .bind(worker, b"service".to_vec(), name.into())
            .unwrap();
        (id, login, owner)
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
    // The reader's first connection is refused, then it signs in properly.
    let reader = Program::Child("reader_child");
    exchange(
        "value",
        ServiceId::System,
        Program::Child("provider_child"),
        reader,
        2,
    );
}

#[test]
fn a_battery_crosses_two_sandboxes_and_leaves_with_its_provider() {
    let provider = Program::Child("battery_provider_child");
    let reader = Program::Child("battery_reader_child");
    exchange("battery", ServiceId::Battery, provider, reader, 1);
}

/// The reader changes the level once, and sees the provider report it.
#[test]
fn a_volume_change_crosses_two_sandboxes_and_happens_once() {
    let provider = Program::Child("volume_provider_child");
    let reader = Program::Child("volume_reader_child");
    exchange("volume", ServiceId::Volume, provider, reader, 1);
}

#[test]
#[ignore = "requires SOPHIA_SERVICE_C_SDK_PEER naming the C SDK's built service_peer"]
fn the_c_and_rust_clients_understand_each_other() {
    let peer = PathBuf::from(std::env::var_os("SOPHIA_SERVICE_C_SDK_PEER").expect("C SDK peer"));
    let reader = Program::Child("reader_child");
    exchange(
        "c-provider",
        ServiceId::System,
        Program::Peer(&peer),
        reader,
        2,
    );
    let provider = Program::Child("provider_child");
    exchange(
        "c-reader",
        ServiceId::System,
        provider,
        Program::Peer(&peer),
        1,
    );
}

fn simulated_sound_provider() -> PathBuf {
    assert_eq!(std::env::var("SIMULATED_SOUND").as_deref(), Ok("1"));
    let sandbox = PathBuf::from(std::env::var_os("SIMULATED_SOUND_DIR").unwrap());
    assert_eq!(volume::directory().unwrap(), sandbox.join("run/pulse"));
    PathBuf::from(std::env::var_os("SOPHIA_VOLUME_PROVIDER").expect("provider"))
}

/// Changes the sound, so it needs a private sound server. The provider's own
/// repository starts one with simulated devices in `checks/with-simulated-sound`.
#[test]
#[ignore = "requires SOPHIA_VOLUME_PROVIDER and SIMULATED_SOUND"]
fn the_volume_provider_obeys_a_reader_from_its_sandbox() {
    let program = simulated_sound_provider();
    let mut session = Session::new("sound");
    let mut provider = session.launch(
        ServiceAccess::Provider(ServiceId::Volume),
        Program::Volume(&program),
    );
    exercise_sound(&mut session, |now| provider.transport.poll(now));
    provider.supervisor.terminate().unwrap();
}

/// Run with the same SDK reader on a fresh copy of the simulated server.
/// No named socket or Linux namespace command is prepared for the provider.
#[cfg(feature = "experimental-linux-services")]
#[test]
#[ignore = "requires SOPHIA_VOLUME_PROVIDER and SIMULATED_SOUND"]
fn the_native_volume_provider_obeys_a_reader_from_its_sandbox() {
    use sophia_runtime::service_files::InheritedProvider;
    let program = simulated_sound_provider();
    let mut session = Session::new("native-sound");
    let service = ServiceId::Volume;
    let domain = ProtectionDomainSpec::linux_provider(service).unwrap();
    let spec = ProcessLaunchSpec::new(program)
        .process_group()
        .protection_domain(domain);
    let spec = volume::grant(spec, &volume::directory().unwrap())
        .unwrap()
        .unwrap();
    let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::ServiceProvider, spec);
    let (id, login, stream) = session.activate(
        &mut supervisor,
        "provider",
        ProtectionDomainRole::ServiceProvider,
        |channel| channel.for_provider(service).unwrap(),
    );
    let mut provider = InheritedProvider::authorize(
        stream,
        service,
        session.service.clone(),
        &mut supervisor,
        Box::new(login),
        Instant::now(),
    )
    .unwrap();
    exercise_sound(&mut session, |now| provider.poll(now));
    provider.withdraw_for_shutdown(Instant::now());
    assert_eq!(
        session.service.state().volume().current().1,
        ServiceState::Waiting
    );
    supervisor.terminate().unwrap();
    provider.revoke(Instant::now());
    let _ = session.coordinator.revoke(id, Instant::now());
}

fn exercise_sound(
    session: &mut Session,
    mut poll_provider: impl FnMut(Instant) -> std::io::Result<ServiceTurn>,
) {
    let access = ServiceAccess::Reader {
        services: vec![ServiceId::Volume],
        actions: vec![ServiceId::Volume],
    };
    let mut reader = session.launch(access, Program::Child("sound_reader_child"));
    let deadline = Instant::now() + Duration::from_secs(15);
    while reader.transport.poll(Instant::now()).unwrap() != ServiceTurn::Ended {
        assert!(Instant::now() < deadline, "reader did not finish");
        session.tick();
        let turn = poll_provider(Instant::now()).unwrap();
        assert!(turn != ServiceTurn::Ended, "provider left");
    }
    session.finish(&mut reader);
}

/// Passes the service's sample from one program to the other. The reader
/// connects `connections` times.
fn exchange(
    label: &str,
    service: ServiceId,
    provider: Program<'_>,
    reader: Program<'_>,
    connections: usize,
) {
    let mut session = Session::new(label);
    let mut provider = session.launch(ServiceAccess::Provider(service), provider);
    // This process is not the one launched, and cannot disturb it.
    let _stranger = UnixStream::connect(provider.transport.socket_path()).unwrap();
    let mut reader = session.launch(
        ServiceAccess::Reader {
            services: vec![service],
            actions: if service == ServiceId::Volume {
                vec![service]
            } else {
                vec![]
            },
        },
        reader,
    );

    let deadline = Instant::now() + Duration::from_secs(15);
    let (mut reader_ends, mut provider_ended, mut published) = (0, false, false);
    while !provider_ended {
        assert!(
            Instant::now() < deadline,
            "reader ended {reader_ends} times"
        );
        session.tick();
        if reader.transport.poll(Instant::now()).unwrap() == ServiceTurn::Ended {
            reader_ends += 1;
        }
        provider_ended = provider.transport.poll(Instant::now()).unwrap() == ServiceTurn::Ended;
        let state = session.service.state();
        published |= match service {
            ServiceId::System => state.system.current().1 == SAMPLE,
            ServiceId::Battery => state.battery.current().1 == BATTERY,
            ServiceId::Volume => matches!(state.volume().current().1, ServiceState::Available(_)),
            ServiceId::Network => matches!(state.network.current().1, ServiceState::Available(_)),
            ServiceId::Session | ServiceId::Power | ServiceId::Theme | ServiceId::Settings => {
                unreachable!("not served yet")
            }
        };
    }
    assert!(published);
    assert_eq!(reader_ends, connections);
    {
        let state = session.service.state();
        assert_eq!((state.system.readers(), state.battery.readers()), (0, 0));
        assert_eq!(state.system.current().1, ServiceState::Waiting);
        assert_eq!(state.battery.current().1, ServiceState::Waiting);
        assert_eq!(state.system.demand(), None);
        assert_eq!(state.battery.demand(), None);
    }
    session.finish(&mut reader);
    session.finish(&mut provider);
}

#[test]
fn a_provider_that_never_connects_fails_after_ten_seconds() {
    let mut session = Session::new("silent");
    let mut provider = session.launch(ServiceAccess::Provider(ServiceId::System), Program::Idle);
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
    let mut provider = session.launch(ServiceAccess::Provider(ServiceId::System), Program::Idle);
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

#[test]
#[ignore = "run by its parent test inside a provider sandbox"]
fn provider_child() {
    let (start, mut session) = sign_in(sdk::protocol::Profile::Provider(
        sdk::protocol::Service::System,
    ));
    drive(start, &mut session, |session, now| {
        if session.publish_at().is_some_and(|at| now >= at) && session.outcome().is_none() {
            let demand = session.demand().unwrap().generation;
            session.publish(demand, SDK_SAMPLE, now).unwrap();
        }
        // The only reader leaves once it has the value.
        session.outcome().is_some() && !session.demand().unwrap().active
    });
    assert_eq!(session.outcome(), Some(sdk::Outcome::Accepted));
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
    let (start, mut session) = sign_in(sdk::protocol::Profile::Reader);
    drive(start, &mut session, |session, _| {
        match session.system().map(|system| system.state) {
            None | Some(sdk::protocol::State::Waiting) => false,
            Some(state) => {
                assert_eq!(state, SDK_SAMPLE);
                true
            }
        }
    });
}

#[test]
#[ignore = "run by its parent test inside a provider sandbox"]
fn battery_provider_child() {
    let (start, mut session) = sign_in(sdk::protocol::Profile::Provider(
        sdk::protocol::Service::Battery,
    ));
    drive(start, &mut session, |session, now| {
        if session.publish_at().is_some_and(|at| now >= at) && session.outcome().is_none() {
            let demand = session.demand().unwrap().generation;
            session.publish_battery(demand, SDK_BATTERY, now).unwrap();
        }
        session.outcome().is_some() && !session.demand().unwrap().active
    });
    assert_eq!(session.outcome(), Some(sdk::Outcome::Accepted));
}

#[test]
#[ignore = "run by its parent test inside a shell sandbox"]
fn battery_reader_child() {
    let (start, mut session) = sign_in(sdk::protocol::Profile::Reader);
    drive(start, &mut session, |session, _| {
        match session.battery().map(|battery| battery.state) {
            None | Some(sdk::protocol::State::Waiting) => false,
            Some(state) => {
                assert_eq!(state, SDK_BATTERY);
                true
            }
        }
    });
    assert_eq!(session.system(), None, "not granted");
}

fn sdk_volume(level: u16) -> sdk::protocol::State<sdk::protocol::VolumeFacts> {
    let output = sdk::protocol::Endpoint {
        default: Some(5),
        level_permille: Some(level),
        can_set_level: true,
        devices: vec![sdk::protocol::Device {
            id: 5,
            name: "Speakers".into(),
        }],
        ..Default::default()
    };
    sdk::protocol::State::Available(sdk::protocol::VolumeFacts {
        output,
        ..Default::default()
    })
}

const SDK_LOUDER: sdk::protocol::Action = sdk::protocol::Action {
    direction: sdk::protocol::Direction::Output,
    device: 5,
    change: sdk::protocol::Change::Level(600),
};

#[test]
#[ignore = "run by its parent test inside a provider sandbox"]
fn volume_provider_child() {
    let (start, mut session) = sign_in(sdk::protocol::Profile::Provider(
        sdk::protocol::Service::Volume,
    ));
    let (mut level, mut reported, mut performed) = (400, 0, 0);
    drive(start, &mut session, |session, now| {
        if let Some(perform) = session.perform() {
            assert_eq!(perform.action, SDK_LOUDER);
            let done = sdk::protocol::ActionOutcome::Done;
            match session.answer(perform.id, done, now) {
                Ok(()) => (level, performed) = (600, performed + 1),
                Err(sdk::Error::Busy) => {}
                Err(error) => panic!("{error:?}"),
            }
        }
        if level != reported && session.publish_at().is_some_and(|at| now >= at) {
            let demand = session.demand().unwrap().generation;
            let state = sdk_volume(level);
            session.publish_volume(demand, &state, now).unwrap();
            reported = level;
        }
        reported == 600 && !session.demand().unwrap().active
    });
    assert_eq!(performed, 1);
}

#[test]
#[ignore = "run by its parent test inside a shell sandbox"]
fn volume_reader_child() {
    let (start, mut session) = sign_in(sdk::protocol::Profile::Reader);
    let done = sdk::ActionStatus::Ended(sdk::protocol::ActionOutcome::Done);
    drive(start, &mut session, |session, now| {
        let Some(volume) = session.volume() else {
            return false;
        };
        let (target, state) = (volume.target_generation, volume.state.clone());
        if state == sdk_volume(400) && session.action_status().is_none() {
            match session.act(target, SDK_LOUDER, now) {
                Ok(()) | Err(sdk::Error::Busy) => {}
                Err(error) => panic!("{error:?}"),
            }
        }
        state == sdk_volume(600) && session.action_status() == Some(done)
    });
}

#[test]
#[ignore = "run by its parent test inside a shell sandbox"]
fn sound_reader_child() {
    use sdk::protocol::{Action, Change, Direction};
    let (start, mut session) = sign_in(sdk::protocol::Profile::Reader);
    let done = sdk::ActionStatus::Ended(sdk::protocol::ActionOutcome::Done);
    let changes = [Change::Level(330), Change::Mute(true), Change::Default];
    let (mut step, mut sent) = (0, None);
    drive(start, &mut session, |session, now| {
        let Some(volume) = session.volume() else {
            return false;
        };
        let sdk::protocol::State::Available(facts) = &volume.state else {
            return false;
        };
        let (target, output) = (volume.target_generation, &facts.output);
        assert_eq!(output.devices.len(), 2);
        let Some(device) = sent else {
            let is_default = |id| Some(id) == output.default;
            let wanted = changes[step] != Change::Default;
            let mut ids = output.devices.iter().map(|device| device.id);
            // The host may list its devices before it has chosen a default.
            let Some(device) = ids.find(|id| is_default(*id) == wanted) else {
                return false;
            };
            let action = Action {
                direction: Direction::Output,
                device,
                change: changes[step],
            };
            match session.act(target, action, now) {
                Ok(()) => sent = Some(action.device),
                Err(sdk::Error::Busy | sdk::Error::Stale) => {}
                Err(error) => panic!("{error:?}"),
            }
            return false;
        };
        let reached = match changes[step] {
            Change::Level(level) => output.level_permille == Some(level),
            Change::Mute(muted) => output.muted == Some(muted),
            Change::Default => output.default == Some(device),
        };
        if reached && session.action_status() == Some(done) {
            (step, sent) = (step + 1, None);
        }
        step == changes.len()
    });
}

fn sign_in(profile: sdk::protocol::Profile) -> (Instant, sdk::Session) {
    let name: &[u8] = match profile {
        sdk::protocol::Profile::Provider(_) => b"provider",
        sdk::protocol::Profile::Reader => b"reader",
    };
    let socket = std::env::var_os(SOPHIA_SERVICE_9P_SOCKET_ENV).unwrap();
    let role = UnixStream::connect(socket).unwrap();
    let relay = sophia_runtime::inherited_launch_channel().unwrap();
    let mut login = sophia_launch_client::Client::over(role, relay, b"service", name).unwrap();
    while !login.ready() {
        login.poll().unwrap();
        login.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let login = login.into_authenticated().unwrap();
    let session = sdk::Session::new(login.role, login.root, profile, 0, 10_000).unwrap();
    (Instant::now(), session)
}

fn drive(
    start: Instant,
    session: &mut sdk::Session,
    mut finished: impl FnMut(&mut sdk::Session, u64) -> bool,
) {
    loop {
        let now = start.elapsed().as_millis() as u64;
        assert!(now < 10_000);
        session.dispatch(now, 65536).unwrap();
        if finished(session, now) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
