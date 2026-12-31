//! Disposable Linux guest only. No role authentication or wire traffic.
//! The peer keeps its inherited launch channel open and silent until exit.
use sophia_runtime::{
    ExecGate, LaunchChannel, LaunchCustody, ProcessLaunchSpec, ProcessSupervisor,
    ProtectionDomainRole, ProtectionDomainSpec, SupervisedProcessKind, SupervisorEvent,
    private_transfer::Target,
};
use std::{
    io::{ErrorKind, Read},
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::Path,
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(10);

pub struct Running {
    pub role: ProtectionDomainRole,
    supervisor: ProcessSupervisor,
    custody: LaunchCustody,
    relay: UnixStream,
}

fn tick(deadline: Instant, stage: &str) {
    assert!(
        Instant::now() < deadline,
        "protected launch timed out at {stage}"
    );
    thread::sleep(Duration::from_millis(1));
}

/// The callback runs on the gate thread. Fail by panicking before release.
/// It must finish within the existing ten-second pre-exec gate timeout.
pub fn start(
    peer: &Path,
    target: Target,
    pipes: [OwnedFd; 2],
    gate: impl FnOnce(u32) + Send,
    generation: u64,
) -> Running {
    use ProtectionDomainRole::{MetadataShell, NamespaceClient};
    let (process, role, wrong) = match target {
        Target::Window(_) => (
            SupervisedProcessKind::NamespaceClient,
            NamespaceClient,
            MetadataShell,
        ),
        Target::Component(_) => (SupervisedProcessKind::Shell, MetadataShell, NamespaceClient),
    };
    let domain = ProtectionDomainSpec::linux_namespace([role])
        .unwrap()
        .inherited_fds([0, 1])
        .unwrap();
    let spec = ProcessLaunchSpec::new(peer).protection_domain(domain);
    let (mut relay, channel) = LaunchChannel::reserve(generation).unwrap();
    let reservation = channel.reservation();
    let (mut owner, child) = ExecGate::new(None).unwrap();
    let mut supervisor = ProcessSupervisor::new(process, spec)
        .with_pipes(pipes)
        .with_exec_gate(child);
    // Keep the spawning thread alive through reap. The monitor requests
    // parent-death notification. Only the pre-exec gate runs off-thread.
    let monitor = thread::scope(|threads| {
        let worker = threads.spawn(move || {
            let deadline = Instant::now() + LIMIT;
            let monitor = loop {
                if let Some(pid) = owner.poll().expect("monitor rendezvous") {
                    break pid;
                }
                tick(deadline, "pre-exec");
            };
            gate(monitor);
            assert!(Instant::now() < deadline, "late monitor approval");
            owner.release().expect("monitor release");
            monitor
        });
        let event = supervisor
            .start_with_launch_channel(channel)
            .expect("protected spawn");
        assert_eq!(event, SupervisorEvent::ProcessStarted);
        worker.join().expect("gate worker")
    });
    assert_eq!(supervisor.child_id(), Some(monitor));
    assert_eq!(supervisor.launch_generation(), Some(generation));
    let pid = supervisor.peer_id().expect("missing inside PID");
    assert!(pid > 1 && pid != monitor);
    // A new reservation with the same generation must never identify this child.
    let (_, other) = LaunchChannel::reserve(generation).unwrap();
    assert!(
        supervisor
            .launch_custody(&other.reservation(), role)
            .unwrap()
            .is_none()
    );
    assert!(
        supervisor
            .launch_custody(&reservation, wrong)
            .unwrap()
            .is_none()
    );
    let custody = supervisor
        .launch_custody(&reservation, role)
        .unwrap()
        .expect("missing protected custody");
    relay.set_nonblocking(true).unwrap();
    assert_eq!(
        relay.read(&mut [0]).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    assert!(custody.is_live().unwrap());
    Running {
        role,
        supervisor,
        custody,
        relay,
    }
}

impl Running {
    /// PID in the guest supervisor's namespace. Call while the peer is waiting.
    pub fn pid(&self) -> u32 {
        assert!(self.custody.is_live().unwrap(), "lost protected custody");
        self.supervisor.peer_id().unwrap()
    }

    /// Call after the fixture has verified its own protocol and requested exit.
    pub fn wait(mut self) {
        let deadline = Instant::now() + LIMIT;
        loop {
            if let Some(event) = self.supervisor.poll().expect("protected reap") {
                assert_eq!(event, SupervisorEvent::ProcessExited);
                break;
            }
            tick(deadline, "reap");
        }
        let status = self
            .supervisor
            .take_exit_status()
            .expect("no monitor status");
        assert!(status.success(), "monitor exited {status}");
        assert!(!self.custody.is_live().unwrap());
        assert!(self.supervisor.peer_id().is_none());
        assert_eq!(self.relay.read(&mut [0]).expect("launch relay EOF"), 0);
    }
}
