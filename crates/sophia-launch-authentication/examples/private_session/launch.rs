//! Factotum and registration progress shared by private role examples.
use sophia_launch_authentication::{
    LaunchCoordinator, LaunchPolicy, LaunchService, Phase, Registration, WorkerAuthority,
};
use sophia_runtime::{LaunchCustody, LaunchReservation, ProcessSupervisor, ProtectionDomainRole};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

#[path = "../../tests/support/agent.rs"]
mod shared;
use shared::{Agent, namespaces};

pub(super) struct Launch {
    pub(super) registration: Registration,
    pub(super) reservation: LaunchReservation,
    pub(super) stream: UnixStream,
    pub(super) worker: WorkerAuthority,
    pub(super) custody: LaunchCustody,
}

pub(super) struct Owner {
    agent: Agent,
    pub(super) coordinator: LaunchCoordinator,
}
impl Owner {
    pub(super) fn new() -> Self {
        let service = LaunchService::default();
        let mut coordinator = LaunchCoordinator::new(service.clone(), namespaces());
        let mut agent = Agent::new();
        assert!(service.publish(Some(agent.ingress.clone())));
        agent.until(&mut coordinator, LaunchCoordinator::ready);
        Self { agent, coordinator }
    }

    pub(super) fn start(
        &mut self,
        supervisor: &mut ProcessSupervisor,
        principal: u64,
        role: ProtectionDomainRole,
        previous: Option<&LaunchReservation>,
    ) -> Launch {
        let registration = self
            .coordinator
            .reserve(
                LaunchPolicy {
                    principal,
                    namespace: 1,
                    audience: 2,
                    role,
                },
                Instant::now(),
            )
            .unwrap();
        self.until("registration", |c| {
            (c.phase(registration) == Some(Phase::Ready)).then_some(())
        });
        let channel = self
            .coordinator
            .take_channel(registration, Instant::now())
            .unwrap();
        let reservation = channel.reservation();
        let stream = supervisor.start_with_private_role_probe(channel).unwrap();
        if let Some(old) = previous {
            assert!(!supervisor.has_live_launch(old, role).unwrap());
        }
        let custody = supervisor
            .launch_custody(&reservation, role)
            .unwrap()
            .unwrap();
        self.until("activation", |c| {
            c.activate(registration, supervisor, Instant::now())
                .unwrap()
                .then_some(())
        });
        let worker = self
            .coordinator
            .worker_authority(registration, supervisor, Instant::now())
            .unwrap();
        Launch {
            registration,
            reservation,
            stream,
            worker,
            custody,
        }
    }

    pub(super) fn poll(&mut self) {
        self.agent.owner.poll(Instant::now()).unwrap();
        self.coordinator.poll(Instant::now()).unwrap();
    }

    pub(super) fn until<T>(
        &mut self,
        what: &str,
        mut step: impl FnMut(&mut LaunchCoordinator) -> Option<T>,
    ) -> T {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() < deadline, "timeout during {what}");
            self.poll();
            if let Some(answer) = step(&mut self.coordinator) {
                return answer;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
