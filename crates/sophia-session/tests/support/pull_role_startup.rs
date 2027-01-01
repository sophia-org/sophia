#![cfg(test)]
//! A protected shell with a real panel, helper and cgroup leaf. Everything here
//! needs the disposable guest: `/usr/bin/sophia-intake`, and a fresh tree in
//! SOPHIA_SHELL_CGROUP_ROOT with p1 to p5.
use super::*;
use crate::launch_authentication::{LaunchPolicy, startup::Recipe};
use crate::live_session::tests::lock_provider_factotum as factotum;
use crate::namespace_launch::NativeLimits;
use sophia_protocol::SurfaceId;
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainSpec, SupervisorCommand,
    image_budget::ImageBudget,
    private_transfer::{Grant, PanelBudget, Pull, PullPanel, Receiver, Scope, Target},
};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(10);
/// Well below the ten seconds that a gated child would wait by itself.
const PROMPT: Duration = Duration::from_secs(2);

fn startup(launches: &LaunchCoordinator, role: ProtectionDomainRole) -> Startup {
    let process = match role {
        ProtectionDomainRole::MetadataShell => SupervisedProcessKind::Shell,
        _ => SupervisedProcessKind::WindowManager,
    };
    let spec = ProcessLaunchSpec::new("/usr/bin/sleep")
        .arg("20")
        .protection_domain(ProtectionDomainSpec::linux_namespace([role]).unwrap());
    Startup::new(
        ProcessSupervisor::new(process, spec),
        SupervisorCommand::StartProcess {
            process,
            delay: Duration::ZERO,
        },
        launches.endpoint(),
        Recipe {
            policy: LaunchPolicy {
                principal: 3,
                namespace: 2,
                audience: 3,
                role,
            },
            uname: b"shell".to_vec(),
            aname: b"panel".to_vec(),
        },
        Instant::now(),
    )
    .unwrap()
}

fn panel() -> NativePull {
    const BYTES: usize = 64 * 32 * 4;
    let budget = PanelBudget {
        bytes: ImageBudget::new(16 << 20),
        sources: ImageBudget::new(1),
    };
    let grant = Grant {
        scope: Scope {
            connection: 1,
            grant: 1,
            channel: 1,
            target: Target::Component(SurfaceId::new(0, 1)),
        },
        max_width: 64,
        max_height: 32,
        capacity: BYTES,
        queue_bytes: Receiver::<Pull>::source_charge(BYTES).unwrap(),
    };
    NativePull::Single(Box::new(PullPanel::prepare(grant, &budget).unwrap().0))
}

#[cfg(feature = "experimental-output-bindings")]
#[test]
#[ignore = "requires sophia-intake, 32 MiB pin allowance and a fresh SOPHIA_SHELL_CGROUP_ROOT in a guest"]
fn guest_each_output_hands_both_helpers_to_the_same_gated_shell() {
    use crate::launch_authentication::startup::preparation::{PullProfile, Queue};
    let limits = NativeLimits::from_environment("SOPHIA_SHELL_CGROUP_ROOT").unwrap();
    let queue = Queue::start(limits).unwrap();
    let mut auth = factotum::Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let mut role = startup(&auth.coordinator, ProtectionDomainRole::MetadataShell);
    let capacity = 4 << 20;
    let charge = Receiver::<Pull>::source_charge(capacity).unwrap();
    let budget = PanelBudget {
        bytes: ImageBudget::new(10 * charge),
        sources: ImageBudget::new(2),
    };
    let grant = Grant {
        scope: Scope {
            connection: 1,
            grant: 1,
            channel: 1,
            target: Target::Component(SurfaceId::new(0, 1)),
        },
        max_width: 3840,
        max_height: 2160,
        capacity,
        queue_bytes: charge,
    };
    role.prepare_pull(&queue, (grant, budget.clone(), PullProfile::EachOutput));
    let end = Instant::now() + LIMIT;
    let mut started = loop {
        assert!(Instant::now() < end, "the output bar starts");
        auth.tick();
        if let Some(started) = role
            .poll(&mut auth.coordinator, wake.notifier(), Instant::now())
            .unwrap()
        {
            break started;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let (NativePull::Outputs(panels), mut limit) = started.pull.take().unwrap() else {
        panic!("per-output launch lost its second source")
    };
    let pid = started.supervisor.peer_id().unwrap();
    limit.check_member(pid).unwrap();
    let panels = panels.into_panels(pid, &budget).unwrap();
    assert!(panels.iter().all(PullPanel::supports_popout));
    assert_eq!(
        (budget.sources.used(), budget.bytes.used()),
        (2, 10 * charge)
    );
    started.supervisor.terminate().unwrap();
    while let Err(error) = limit.retire() {
        assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock, "{error}");
        assert!(Instant::now() < end, "the leaf empties");
        std::thread::sleep(Duration::from_millis(1));
    }
}

struct Guest {
    auth: factotum::Fixture,
    wake: sophia_wake::Wake,
    limits: NativeLimits,
    root: std::path::PathBuf,
}

impl Guest {
    fn number(&self, leaf: &str, file: &str) -> u64 {
        let text = std::fs::read_to_string(self.root.join(leaf).join(file)).unwrap();
        text.trim().parse().unwrap()
    }

    fn poll(&mut self, role: &mut Startup) -> Result<Option<super::super::Started>, String> {
        self.auth.tick();
        role.poll(
            &mut self.auth.coordinator,
            self.wake.notifier(),
            Instant::now(),
        )
    }

    /// A launch whose child waits at the gate, which this owner has not seen.
    fn gated(&mut self) -> Startup {
        let mut role = startup(&self.auth.coordinator, ProtectionDomainRole::MetadataShell);
        role.with_pull(panel(), self.limits.reserve().unwrap())
            .unwrap();
        let end = Instant::now() + LIMIT;
        while role.spawning.is_none() {
            assert!(Instant::now() < end, "the spawn begins");
            assert!(self.poll(&mut role).unwrap().is_none());
        }
        while role
            .pull
            .as_mut()
            .unwrap()
            .gate
            .as_mut()
            .unwrap()
            .poll()
            .unwrap()
            .is_none()
        {
            assert!(Instant::now() < end, "the child reaches its gate");
            std::thread::sleep(Duration::from_millis(1));
        }
        role
    }

    /// The error of a launch that ends without a process.
    fn refused(&mut self, mut role: Startup) -> String {
        let end = Instant::now() + PROMPT;
        let error = loop {
            assert!(Instant::now() < end, "a refused launch ends promptly");
            match self.poll(&mut role) {
                Ok(started) => assert!(started.is_none(), "it must not start"),
                Err(error) => break error,
            }
        };
        assert!(role.finished() && role.supervisor.is_none() && role.pull.is_none());
        error
    }
}

#[test]
#[ignore = "requires sophia-intake and a fresh SOPHIA_SHELL_CGROUP_ROOT in a guest"]
fn guest_a_panel_starts_only_inside_its_leaf_and_a_gated_one_can_be_cancelled() {
    let variable = "SOPHIA_SHELL_CGROUP_ROOT";
    let mut guest = Guest {
        auth: factotum::Fixture::new(),
        wake: sophia_wake::Wake::new().unwrap(),
        limits: NativeLimits::from_environment(variable).unwrap(),
        root: std::env::var_os(variable).unwrap().into(),
    };

    // p1: another role has no panel.
    let mut other = startup(&guest.auth.coordinator, ProtectionDomainRole::SpatialPolicy);
    let refused = other.with_pull(panel(), guest.limits.reserve().unwrap());
    assert_eq!(
        refused.unwrap_err(),
        "a pull panel needs a protected metadata shell"
    );

    // p2: cancelled at the gate.
    let mut role = guest.gated();
    role.cancel(
        &mut guest.auth.coordinator,
        Instant::now(),
        "cancelled at the gate".into(),
    );
    assert_eq!(guest.refused(role), "cancelled at the gate");

    // p3: retired at the gate, without another turn of the owner.
    let role = guest.gated();
    let before = Instant::now();
    role.retire();
    assert!(before.elapsed() < PROMPT);

    // p4: a leaf that takes no process.
    let mut role = guest.gated();
    let _ = role.pull.as_mut().unwrap().limit.place(0).unwrap_err();
    assert_eq!(
        guest.refused(role),
        "pull launch placement: placement already attempted"
    );
    for leaf in ["p1", "p2", "p3", "p4"] {
        assert_eq!(guest.number(leaf, "pids.peak"), 0, "{leaf}");
    }

    // p5: started, with its own process in the leaf.
    let mut role = guest.gated();
    let end = Instant::now() + LIMIT;
    let mut started = loop {
        assert!(Instant::now() < end, "the panel starts");
        if let Some(started) = guest.poll(&mut role).unwrap() {
            break started;
        }
    };
    let (mut panel, mut limit) = started.pull.take().unwrap();
    let inner = started.supervisor.peer_id().unwrap();
    assert_ne!(Some(inner), started.supervisor.child_id());
    limit.check_member(inner).unwrap();
    assert!(guest.number("p5", "pids.current") >= 2);
    assert!(panel.bind_supervisor(&mut started.supervisor).is_err());
    started.supervisor.terminate().unwrap();
    while let Err(error) = limit.retire() {
        assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock, "{error}");
        assert!(Instant::now() < end, "the leaf empties");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(guest.limits.reserve().is_err(), "no leaf is used twice");
}

#[cfg(feature = "experimental-linux-wm")]
#[test]
#[ignore = "requires sophia-intake and a fresh SOPHIA_SHELL_CGROUP_ROOT in a guest"]
fn guest_wm_and_panel_are_refused_before_handoff() {
    use sophia_runtime::WmStreamHandoff;

    let mut source = panel();
    let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
    let (_owner, wm) = WmStreamHandoff::pair().unwrap();
    let mut with_wm = wm.attach(channel).unwrap();
    assert_eq!(
        source.attach(&mut with_wm).unwrap_err().kind(),
        std::io::ErrorKind::InvalidInput
    );
    let (_relay, mut channel) = LaunchChannel::reserve(2).unwrap();
    source.attach(&mut channel).unwrap();
    let (_owner, wm) = WmStreamHandoff::pair().unwrap();
    assert_eq!(
        wm.attach(channel).unwrap_err().kind(),
        std::io::ErrorKind::InvalidInput
    );

    let variable = "SOPHIA_SHELL_CGROUP_ROOT";
    let mut guest = Guest {
        auth: factotum::Fixture::new(),
        wake: sophia_wake::Wake::new().unwrap(),
        limits: NativeLimits::from_environment(variable).unwrap(),
        root: std::env::var_os(variable).unwrap().into(),
    };
    let mut role = startup(&guest.auth.coordinator, ProtectionDomainRole::MetadataShell);
    role.with_pull(panel(), guest.limits.reserve().unwrap())
        .unwrap();
    let (_owner, wm) = WmStreamHandoff::pair().unwrap();
    role.wm_stream = Some(wm);
    let end = Instant::now() + LIMIT;
    loop {
        assert!(Instant::now() < end);
        guest.auth.tick();
        match role.advance(
            &mut guest.auth.coordinator,
            guest.wake.notifier(),
            Instant::now(),
        ) {
            Ok(None) => continue,
            Ok(Some(_)) => panic!("mixed launch started"),
            Err(error) => {
                assert_eq!(error, "a WM stream cannot accompany a pixel source");
                break;
            }
        }
    }
    assert_eq!(
        guest.auth.coordinator.phase(role.registration.unwrap()),
        Some(Phase::Ready)
    );
    assert!(role.wm_stream.is_some() && role.pull.as_ref().unwrap().gate.is_none());
    assert!(role.spawning.is_none());
    assert_eq!(guest.number("p1", "pids.peak"), 0);
    role.cancel(
        &mut guest.auth.coordinator,
        Instant::now(),
        "refused".into(),
    );
    assert_eq!(guest.refused(role), "refused");
}
