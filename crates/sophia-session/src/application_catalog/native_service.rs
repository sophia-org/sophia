//! Bounded catalog worker/execution ownership for one native component.
use super::*;
use crate::session_actions::{NativeCatalogLaunch, SessionLaunchQueue};
use sophia_runtime::ShellTransportConnection;
use std::sync::Arc;

const VERIFY_TIMEOUT_MSEC: u64 = 5_000;
struct PendingVerification {
    launch: Arc<NativeCatalogLaunch>,
    deadline: u64,
    submitted: bool,
    /// Why the launch may no longer run. The first cause stays.
    rejected: Option<&'static str>,
}

pub enum NativeCatalogServiceEvent<C = std::process::Child> {
    Idle,
    Catalog(u64, Result<ApplicationCatalog, String>),
    Started(NativeCatalogChild<C>),
    /// A fixed cause code, never text from an entry or a worker.
    Rejected(&'static str),
    SpawnFailed(std::io::Error),
    Unavailable,
}

/// Retain this owner through shutdown until `poll_shutdown` succeeds. A worker
/// result and a launched child are separate owners; the caller must immediately
/// adopt Started's child+origin into Session process supervision.
pub struct NativeCatalogService {
    worker: ApplicationCatalogWorker,
    pending: Option<PendingVerification>,
    stopped: bool,
    last_visit: u64,
}
impl NativeCatalogService {
    /// Exact worker owner to borrow on the next visit. Visiting an unrelated
    /// connected peer must not revoke this verification or consume its result.
    pub fn pending_grant(&self) -> Option<sophia_protocol::ContentGrant> {
        self.pending
            .as_ref()
            .map(|pending| pending.launch.cause.grant())
    }
    pub fn start(
        config: sophia_config::ApplicationCatalogConfig,
        registered: Vec<RegisteredCatalogApplication>,
        environment: ApplicationCatalogEnvironment,
    ) -> std::io::Result<Self> {
        Ok(Self {
            worker: ApplicationCatalogWorker::start(config, registered, environment)?,
            pending: None,
            stopped: false,
            last_visit: 0,
        })
    }
    pub fn refresh(&mut self, generation: u64) -> bool {
        !self.stopped
            && self.pending.is_none()
            && generation != 0
            && self.worker.refresh(generation)
    }
    pub fn request_shutdown(&mut self, launches: &mut SessionLaunchQueue) {
        self.stopped = true;
        if let Some(pending) = &mut self.pending {
            launches.reject_native_before_execution(&pending.launch);
            pending.rejected.get_or_insert("stopped");
        }
        self.worker.request_shutdown();
    }
    pub fn poll_shutdown(&mut self) -> Result<bool, &'static str> {
        if !self.stopped || self.pending.is_some() {
            return Ok(false);
        }
        self.worker.poll_shutdown()
    }

    /// Terminal owner visits drain at most one result without a process
    /// environment or connection. No shutdown result can execute an application.
    /// Keep this owner and its queue while the worker is still outstanding.
    pub fn drain_shutdown(
        &mut self,
        launches: &mut SessionLaunchQueue,
    ) -> Result<bool, &'static str> {
        self.request_shutdown(launches);
        if let Some(result) = self.worker.poll() {
            match result {
                ApplicationCatalogWorkerResult::NativeVerified(launch, _) => {
                    launches.reject_native_before_execution(&launch);
                    if self.pending.as_ref().is_none_or(|pending| {
                        !pending.submitted || !Arc::ptr_eq(&pending.launch, &launch)
                    }) {
                        return Err("shutdown catalog result has no exact owner");
                    }
                    self.pending = None;
                }
                ApplicationCatalogWorkerResult::Built(_, _) => {}
                ApplicationCatalogWorkerResult::Unavailable => {
                    // The worker join still reports a panic independently.
                    self.pending = None;
                }
                ApplicationCatalogWorkerResult::Verified(_, _) => {
                    return Err("legacy verification reached native catalog shutdown");
                }
            }
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| !pending.submitted)
        {
            self.pending = None;
        }
        self.poll_shutdown()
    }

    /// One worker result and at most one dispatch submission per visit. Time is
    /// Session monotonic milliseconds; regression stops effects and drains work.
    pub fn service(
        &mut self,
        connection: Option<&ShellTransportConnection<'_>>,
        launches: &mut SessionLaunchQueue,
        environment: CatalogProcessEnvironment<'_>,
        now_msec: u64,
    ) -> NativeCatalogServiceEvent {
        self.service_with(
            connection,
            launches,
            now_msec,
            |command, identity, transaction| {
                execution::spawn_catalog_process_with_transaction(
                    command,
                    environment,
                    Some(transaction),
                    Some(identity),
                )
            },
        )
    }

    /// The verified command reaches exactly one selected launch owner in this
    /// visit. An asynchronous namespace process stays owned in the result;
    /// the catalog never substitutes the legacy host launcher on refusal.
    pub fn service_with<C>(
        &mut self,
        connection: Option<&ShellTransportConnection<'_>>,
        launches: &mut SessionLaunchQueue,
        now_msec: u64,
        spawn: impl FnOnce(&ApplicationLaunchCommand, &str, u64) -> std::io::Result<C>,
    ) -> NativeCatalogServiceEvent<C> {
        if now_msec < self.last_visit {
            self.request_shutdown(launches);
        }
        self.last_visit = self.last_visit.max(now_msec);
        if let Some(pending) = &mut self.pending {
            let cause = if self.stopped {
                Some("stopped")
            } else if now_msec >= pending.deadline {
                Some("deadline")
            } else if connection
                .is_none_or(|c| !execution::connection_permits_cause(c, &pending.launch.cause))
            {
                Some("grant")
            } else if !launches.native_catalog_admission(&pending.launch) {
                Some("admission")
            } else {
                None
            };
            if let Some(cause) = cause {
                launches.reject_native_before_execution(&pending.launch);
                pending.rejected.get_or_insert(cause);
            }
        }
        if let Some(result) = self.worker.poll() {
            match result {
                ApplicationCatalogWorkerResult::NativeVerified(launch, verified) => {
                    let pending = self.pending.take();
                    let refusal = match &pending {
                        Some(p) if p.submitted && Arc::ptr_eq(&p.launch, &launch) => p.rejected,
                        _ => Some("stale"),
                    };
                    let connection = match (refusal, connection) {
                        (None, Some(connection)) if !self.stopped => connection,
                        (cause, _) => {
                            launches.reject_native_before_execution(&launch);
                            return NativeCatalogServiceEvent::Rejected(cause.unwrap_or("stopped"));
                        }
                    };
                    return match spawn_native_catalog_with(
                        connection, launches, launch, verified, spawn,
                    ) {
                        Ok(child) => NativeCatalogServiceEvent::Started(child),
                        Err(NativeCatalogSpawnError::Refused(cause)) => {
                            NativeCatalogServiceEvent::Rejected(cause)
                        }
                        Err(NativeCatalogSpawnError::Spawn(error)) => {
                            NativeCatalogServiceEvent::SpawnFailed(error)
                        }
                    };
                }
                ApplicationCatalogWorkerResult::Built(generation, catalog) => {
                    return if self.stopped {
                        NativeCatalogServiceEvent::Rejected("stopped")
                    } else {
                        NativeCatalogServiceEvent::Catalog(generation, catalog)
                    };
                }
                ApplicationCatalogWorkerResult::Unavailable if self.stopped => {
                    self.pending = None;
                    return NativeCatalogServiceEvent::Idle;
                }
                _ => {
                    self.request_shutdown(launches);
                    self.pending = None;
                    return NativeCatalogServiceEvent::Unavailable;
                }
            }
        }
        if let Some(PendingVerification {
            rejected: Some(cause),
            submitted: false,
            ..
        }) = self.pending
        {
            self.pending = None;
            return NativeCatalogServiceEvent::Rejected(cause);
        }
        if self.stopped {
            return NativeCatalogServiceEvent::Idle;
        }
        if self.pending.is_none()
            && let Some(launch) = launches.take_native_catalog_dispatch()
        {
            let Some(deadline) = now_msec.checked_add(VERIFY_TIMEOUT_MSEC) else {
                launches.reject_native_before_execution(&launch);
                self.request_shutdown(launches);
                return NativeCatalogServiceEvent::Rejected("stopped");
            };
            self.pending = Some(PendingVerification {
                launch,
                deadline,
                submitted: false,
                rejected: None,
            });
        }
        if let Some(pending) = &mut self.pending
            && !pending.submitted
            && pending.rejected.is_none()
        {
            pending.submitted = self.worker.verify_native(Arc::clone(&pending.launch));
        }
        NativeCatalogServiceEvent::Idle
    }
}
