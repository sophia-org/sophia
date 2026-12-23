//! Keep custody of the exact protected launch until Session exits.
use super::*;
use crate::launch_authentication::{LaunchCoordinator, LaunchPolicy, WorkerAuthority};
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionDomainSpec,
};
use std::{net::Shutdown, os::unix::net::UnixStream, path::Path};

pub(super) struct Agent {
    supervisor: ProcessSupervisor,
    pub worker: WorkerAuthority,
    pub wire: UnixStream,
}

impl Agent {
    pub fn launch(
        launches: &mut LaunchCoordinator,
        pins: remote::registered::Agent,
        bubblewrap: &Path,
    ) -> ResultBox<Self> {
        let role = ProtectionDomainRole::NamespaceClient;
        let policy = LaunchPolicy {
            principal: pins.app.get(),
            namespace: pins.namespace.get(),
            audience: pins.audience.get(),
            role,
        };
        let domain = ProtectionDomainSpec::bubblewrap([role])?
            .bubblewrap_path(bubblewrap)
            .inherited_fds([])?;
        let (_, supervisor, worker, wire, _) = operator_launch::launch(
            launches,
            policy,
            domain,
            ProcessLaunchSpec::new(pins.executable()?),
            false,
            "/run/sophia-remote",
        )?;
        Ok(Self {
            supervisor,
            worker,
            wire,
        })
    }

    pub fn check(&mut self) -> io::Result<()> {
        if self.supervisor.poll().map_err(io::Error::other)?.is_some()
            || !self.worker.operator_connector(&self.wire)
        {
            return Err(denied());
        }
        Ok(())
    }

    pub fn disconnect(&self) {
        let _ = self.wire.shutdown(Shutdown::Both);
    }
}
