//! A protected shell component that draws through a pull panel. Its process
//! enters a reserved cgroup leaf before it runs anything, and gets the panel's
//! sources with its launch channel. Both stay here until the launch has either
//! started or been reaped. A failed one gives the leaf back to nobody.
use super::{Startup, preparation::NativePull};
use crate::launch_authentication::{LaunchCoordinator, Phase};
use sophia_linux_peer::launch_limit::LaunchLimit;
use sophia_runtime::{ExecGate, LaunchChannel, ProtectionDomainRole, SupervisedProcessKind};

impl NativePull {
    fn attach(&mut self, channel: &mut LaunchChannel) -> std::io::Result<()> {
        match self {
            Self::Single(panel) => panel.attach(channel),
            #[cfg(feature = "experimental-output-bindings")]
            Self::Outputs(panels) => panels.attach(channel),
        }
    }

    fn bind_supervisor(
        &mut self,
        supervisor: &mut sophia_runtime::ProcessSupervisor,
    ) -> std::io::Result<sophia_runtime::LaunchCustody> {
        match self {
            Self::Single(panel) => panel.bind_supervisor(supervisor),
            #[cfg(feature = "experimental-output-bindings")]
            Self::Outputs(panels) => panels.bind_supervisor(supervisor),
        }
    }
}

pub(super) struct PullLaunch {
    panel: NativePull,
    limit: LaunchLimit,
    /// Shut until the wrapper is in its leaf. Dropping it ends a spawn that
    /// waits there.
    gate: Option<ExecGate>,
}

impl Startup {
    /// Before the first `poll`. The panel and the leaf serve this launch only,
    /// also if it is refused here.
    pub(crate) fn with_pull(
        &mut self,
        panel: NativePull,
        limit: LaunchLimit,
    ) -> Result<(), String> {
        const ROLE: ProtectionDomainRole = ProtectionDomainRole::MetadataShell;
        if self.pull.is_some()
            || self.finished
            || self.failure.is_some()
            || self.registration.is_some()
            || self.spawning.is_some()
        {
            return Err("a pull panel needs a launch that has not begun".into());
        }
        let protected = self.supervisor.as_ref().is_some_and(|supervisor| {
            supervisor.process() == SupervisedProcessKind::Shell
                && supervisor
                    .launch_spec()
                    .protection_domain
                    .as_ref()
                    .is_some_and(|domain| domain.roles().contains(&ROLE))
        });
        if !protected || self.recipe.policy.role != ROLE {
            return Err("a pull panel needs a protected metadata shell".into());
        }
        self.pull = Some(PullLaunch {
            panel,
            limit,
            gate: None,
        });
        Ok(())
    }

    /// Puts the sources into the channel, and the gate before the program.
    pub(super) fn attach_pull(
        &mut self,
        mut channel: LaunchChannel,
        wake: &sophia_wake::Notifier,
    ) -> Result<LaunchChannel, String> {
        let Some(pull) = self.pull.as_mut() else {
            return Ok(channel);
        };
        crate::namespace_launch::pressure::check(crate::namespace_launch::pressure::Role::Shell, 0)
            .map_err(|e| e.to_string())?;
        let supervisor = self.supervisor.take().ok_or("missing role supervisor")?;
        let notification = wake.duplicate_notification_fd();
        let gate = notification.and_then(|wake| ExecGate::new(Some(wake)));
        let attached = gate.and_then(|gate| pull.panel.attach(&mut channel).map(|()| gate));
        let (gate, child) = match attached {
            Ok(gate) => gate,
            Err(error) => {
                self.supervisor = Some(supervisor);
                return Err(format!("pull panel source: {error}"));
            }
        };
        pull.gate = Some(gate);
        self.supervisor = Some(supervisor.with_exec_gate(child));
        Ok(channel)
    }

    /// Never waits. Until the wrapper has reported there is nothing to do.
    pub(super) fn place_pull(&mut self, launches: &LaunchCoordinator) -> Result<(), String> {
        let Some(pull) = self.pull.as_mut() else {
            return Ok(());
        };
        let Some(gate) = pull.gate.as_mut() else {
            return Ok(());
        };
        let registration = self.registration.ok_or("pull launch cancelled")?;
        if launches.phase(registration) != Some(Phase::Spawning) {
            return Err("pull launch authority retired".into());
        }
        let Some(wrapper) = gate.poll().map_err(|e| format!("pull launch gate: {e}"))? else {
            return Ok(());
        };
        pull.limit
            .place(wrapper)
            .map_err(|e| format!("pull launch placement: {e}"))?;
        let gate = pull.gate.take().expect("polled gate");
        gate.release().map_err(|e| format!("pull launch gate: {e}"))
    }

    pub(super) fn close_pull_gate(&mut self) {
        if let Some(pull) = self.pull.as_mut() {
            pull.gate = None;
        }
    }

    /// The panel follows the process that the supervisor holds, and that one is
    /// in the leaf. On an error both stay here until the process is reaped.
    pub(super) fn finish_pull(&mut self) -> Result<Option<(NativePull, LaunchLimit)>, String> {
        let Some(pull) = self.pull.as_mut() else {
            return Ok(None);
        };
        let supervisor = self.supervisor.as_mut().ok_or("missing role supervisor")?;
        let custody = pull
            .panel
            .bind_supervisor(supervisor)
            .map_err(|e| format!("pull panel custody: {e}"))?;
        let inner = supervisor.peer_id().ok_or("pull launch peer absent")?;
        pull.limit
            .check_member(inner)
            .map_err(|e| format!("pull launch membership: {e}"))?;
        // Last, so that the number was still that process's when it was looked up.
        if !custody.is_live().map_err(|e| e.to_string())? {
            return Err("pull launch ended".into());
        }
        Ok(self.pull.take().map(|pull| (pull.panel, pull.limit)))
    }
}

#[path = "../../../tests/support/pull_role_startup.rs"]
mod tests;
