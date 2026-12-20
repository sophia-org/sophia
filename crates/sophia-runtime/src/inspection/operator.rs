//! Read-only stream for a Session-selected generation, separate from commands.
use super::{export::InspectionExport, publication::Shared, *};
use crate::{OperatorCommands, OperatorIdentity, control::operator::Lease};
use sophia_9p::{Limits, unix::Server};
use std::{os::fd::OwnedFd, time::Instant};

pub struct OperatorInspectionSource {
    shared: Arc<Shared>,
    generation: u64,
}

impl InspectionService {
    pub fn operator_source(&self) -> Option<OperatorInspectionSource> {
        Some(OperatorInspectionSource {
            shared: self.shared.clone(),
            generation: self.generation()?,
        })
    }
}

pub struct OperatorInspection {
    lease: Arc<Lease>,
    wake: sophia_9p::unix::Wake,
    worker: Option<JoinHandle<()>>,
}

impl OperatorInspectionSource {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// A combined grant ends as a unit when either transport closes.
    pub fn issue(
        &self,
        identity: OperatorIdentity,
        deadline: Instant,
        commands: Option<&OperatorCommands>,
    ) -> io::Result<(OperatorInspection, UnixStream)> {
        let lease = match commands {
            Some(owner)
                if owner.lease.identity == identity
                    && owner.lease.deadline == deadline
                    && owner.active() =>
            {
                owner.lease.clone()
            }
            Some(_) => return Err(io::Error::other("operator binding mismatch")),
            None => Arc::new(Lease::unbound(identity, deadline)),
        };
        self.start(lease)
    }

    /// Trusted owner only. An inspection-only grant that ends when the
    /// admitted, supervised child named by the pidfd exits.
    pub fn issue_bound(
        &self,
        identity: OperatorIdentity,
        deadline: Instant,
        child: OwnedFd,
    ) -> io::Result<(OperatorInspection, UnixStream)> {
        self.start(Arc::new(Lease::bound(identity, deadline, child)?))
    }

    fn start(&self, lease: Arc<Lease>) -> io::Result<(OperatorInspection, UnixStream)> {
        let deadline = lease.deadline;
        if deadline <= Instant::now() {
            return Err(io::Error::other("expired operator grant"));
        }
        let (stream, client) = UnixStream::pair()?;
        let limits = Limits::new(64 * 1024, 512, 8, 16, 128 * 1024, 1).unwrap();
        let grant = lease.clone();
        let shared = self.shared.clone();
        let generation = self.generation;
        if !shared.valid(generation) {
            return Err(io::Error::other("retired inspection generation"));
        }
        let export = InspectionExport::operator(shared, generation, grant.clone())
            .map_err(io::Error::other)?;
        let mut server = Server::new(export, limits)?;
        server.adopt(stream).map_err(|e| e.error)?;
        let wake = server.wake();
        let worker = std::thread::Builder::new()
            .name("sophia-operator-view".into())
            .spawn(move || {
                while server.export().authorized() && server.connection_count() != 0 {
                    let timeout = deadline
                        .saturating_duration_since(Instant::now())
                        .min(INSPECTION_IDLE_CHECK);
                    let mut fds = server.poll_fds();
                    if let Some(pidfd) = &grant.child {
                        fds.push(rustix::event::PollFd::new(
                            pidfd,
                            rustix::event::PollFlags::IN,
                        ));
                    }
                    match rustix::event::poll(&mut fds, Some(&timeout.try_into().unwrap())) {
                        Ok(_) | Err(rustix::io::Errno::INTR) => (),
                        Err(_) => break,
                    }
                    drop(fds);
                    if !server.export().authorized() {
                        break;
                    }
                    server.wake().wake();
                    if !server
                        .turn(Some(std::time::Duration::ZERO))
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
                grant.end();
            })?;
        Ok((
            OperatorInspection {
                lease,
                wake,
                worker: Some(worker),
            },
            client,
        ))
    }
}

impl OperatorInspection {
    pub fn visibility(&self) -> crate::OperatorVisibility {
        crate::OperatorVisibility(Arc::downgrade(&self.lease))
    }

    pub fn bind_launch(
        &self,
        custody: crate::LaunchCustody,
        active: Arc<std::sync::atomic::AtomicBool>,
    ) -> io::Result<()> {
        self.lease.bind_launch(custody, active)
    }

    pub fn active(&self) -> bool {
        self.lease.live().is_some()
            && self
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_finished())
    }
    pub fn revoke(&self) {
        self.lease.end();
        self.wake.stop();
    }
}

impl Drop for OperatorInspection {
    fn drop(&mut self) {
        self.revoke();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
