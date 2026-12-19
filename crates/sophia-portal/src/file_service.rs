//! Session's private in-process requester transport. The bounded owner queue
//! creates socketpairs; there is no listener or peer-selected admission record.
use crate::files::*;
use sophia_9p::{
    Errno, Limits,
    unix::{Server, Wake},
};
use sophia_protocol::{NamespaceId, portal_files::PortalFileLimits};
use std::os::unix::net::UnixStream;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, SyncSender},
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
static NEXT_REGISTRATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub struct PortalRequesterConnection {
    pub stream: UnixStream,
    pub epoch: u64,
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    side: Option<std::os::fd::OwnedFd>,
}
impl PortalRequesterConnection {
    pub fn into_client(
        self,
        budget: Duration,
    ) -> Result<crate::file_client::PortalFileClient, crate::file_client::PortalFileClientError>
    {
        self.into_revision(
            budget,
            sophia_protocol::portal_files::PortalFileRevision::V1,
        )
    }
    pub(crate) fn into_revision(
        self,
        budget: Duration,
        revision: sophia_protocol::portal_files::PortalFileRevision,
    ) -> Result<crate::file_client::PortalFileClient, crate::file_client::PortalFileClientError>
    {
        use crate::file_client::PortalFileClient;
        let client = PortalFileClient::over_revision(self.stream, self.epoch, budget, revision)?;
        #[cfg(all(
            feature = "portal-transport",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(side) = self.side {
            return client.upgrade(side);
        }
        Ok(client)
    }
}
struct Connect {
    source: NamespaceId,
    target: NamespaceId,
    revision: u64,
    deadline: Instant,
    reply: SyncSender<Result<PortalRequesterConnection, Errno>>,
}
pub struct SessionPortalFileService {
    connect: SyncSender<Connect>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    wake: Wake,
}
struct StopOnExit<S: FnOnce()> {
    stop: Arc<AtomicBool>,
    notify: Option<S>,
}
impl<S: FnOnce()> Drop for StopOnExit<S> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(notify) = self.notify.take() {
            notify();
        }
    }
}
impl SessionPortalFileService {
    /// `execute` is the recipient handoff, not policy. It must perform its
    /// final security/source check and must not wait for transport progress.
    pub fn spawn<A, F>(authority: A, limits: PortalFileLimits, execute: F) -> std::io::Result<Self>
    where
        A: PortalFileAuthority + Send + 'static,
        F: FnMut(PortalFileExecution) -> bool + Send + 'static,
    {
        Self::spawn_with_stop(
            authority,
            limits,
            Arc::new(AtomicBool::new(false)),
            || {},
            execute,
        )
    }

    /// The coordinator and service share lifetime, including unexpected
    /// transport-owner termination. Retained leases cannot outlive that owner.
    pub(crate) fn spawn_with_stop<A, F, S>(
        authority: A,
        limits: PortalFileLimits,
        stop: Arc<AtomicBool>,
        on_stop: S,
        mut execute: F,
    ) -> std::io::Result<Self>
    where
        A: PortalFileAuthority + Send + 'static,
        F: FnMut(PortalFileExecution) -> bool + Send + 'static,
        S: FnOnce() + Send + 'static,
    {
        let registration = NEXT_REGISTRATION
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |id| id.checked_add(1))
            .ok()
            .and_then(std::num::NonZeroU64::new)
            .ok_or_else(|| std::io::Error::other("portal authority registrations exhausted"))?;
        let export = PortalFileExport::new(authority, limits)
            .map_err(|e| std::io::Error::from_raw_os_error(e.0 as i32))?;
        let mut server = Server::new(export, Limits::default())?;
        let wake = server.wake();
        tests::capture_probe!(probe);
        let (connect, requests) = mpsc::sync_channel::<Connect>(1);
        let stopping = stop.clone();
        let thread = std::thread::Builder::new()
            .name("portal-files".into())
            .spawn(move || {
                let _lifetime = StopOnExit {
                    stop: stopping.clone(),
                    notify: Some(on_stop),
                };
                let mut active = None;
                let mut epoch = 0_u64;
                while !stopping.load(Ordering::Acquire) {
                    server.export_mut().expire(Instant::now());
                    if server.connection_count() == 0
                        && let Some(connection) = active.take()
                    {
                        server.export_mut().disconnect(connection);
                    }
                    // The requester may close and enqueue its successor after
                    // this turn's socket read. Keep that successor in the
                    // bounded queue until a later turn observes EOF; rejecting
                    // it here makes serial transfers depend on scheduling.
                    let mut queue_empty = false;
                    let request = if active.is_none() {
                        match requests.try_recv() {
                            Ok(request) => Some(request),
                            Err(mpsc::TryRecvError::Empty) => {
                                queue_empty = true;
                                None
                            }
                            Err(mpsc::TryRecvError::Disconnected) => break,
                        }
                    } else {
                        None
                    };
                    if let Some(request) = request {
                        let result = (|| {
                            if Instant::now() >= request.deadline {
                                return Err(Errno::EIO);
                            }
                            if !server.export().authority().live()
                                || server.export().authority().revision() != request.revision
                            {
                                return Err(Errno::ESTALE);
                            }
                            epoch = epoch.checked_add(1).ok_or(Errno::ENOSPC)?;
                            let (owner, stream) = UnixStream::pair().map_err(|_| Errno::EIO)?;
                            let connection = server.adopt(owner).map_err(|_| Errno::EIO)?;
                            active = Some(connection);
                            server.export_mut().admit(PortalRequesterAdmission {
                                connection,
                                epoch,
                                source: request.source,
                                target: request.target,
                                custody: PortalRequesterCustody::SessionAuthority { registration },
                            })?;
                            // The fence may change between the precheck and
                            // admission. Never re-label queued old work as a
                            // request from the newly unlocked interval.
                            if server.export().authority().revision() != request.revision {
                                server.export_mut().revoke();
                                return Err(Errno::ESTALE);
                            }
                            #[cfg(all(
                                feature = "portal-transport",
                                target_os = "linux",
                                target_pointer_width = "64",
                                target_has_atomic = "64"
                            ))]
                            let side =
                                transport::bind(&mut server, connection, registration.get())?;
                            Ok(PortalRequesterConnection {
                                stream,
                                epoch,
                                #[cfg(all(
                                    feature = "portal-transport",
                                    target_os = "linux",
                                    target_pointer_width = "64",
                                    target_has_atomic = "64"
                                ))]
                                side,
                            })
                        })();
                        let _ = request.reply.try_send(result);
                    }
                    if let Some(work) = server.export_mut().take_execution() {
                        let transfer = work.grant.transfer;
                        let succeeded = execute(work);
                        if server
                            .export_mut()
                            .settle_execution(transfer, succeeded)
                            .is_err()
                        {
                            break;
                        }
                    }
                    // Expiry and settlement can unblock a read without any peer traffic.
                    if server.export_mut().take_reader_wake() && !matches!(server.flush(), Ok(true))
                    {
                        break;
                    }
                    if stopping.load(Ordering::Acquire) {
                        break;
                    }
                    // With no connection or owned work, only enqueue and stop can need a turn.
                    let timeout = if queue_empty
                        && server.connection_count() == 0
                        && server.export().idle()
                    {
                        None
                    } else {
                        Some(Duration::from_millis(5))
                    };
                    tests::before_wait!(probe, "portal-files", timeout);
                    #[cfg(all(
                        feature = "portal-transport",
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    if let Some(id) = active
                        && server.export().switch().is_some()
                    {
                        if transport::visit(&mut server, id, timeout).is_err() {
                            server.retire_connection(id);
                        }
                        continue;
                    }
                    if !matches!(server.turn(timeout), Ok(true)) {
                        break;
                    }
                }
                server.export_mut().revoke();
            })?;
        Ok(Self {
            connect,
            stop,
            thread: Some(thread),
            wake,
        })
    }
    /// Called only by an off-owner transfer worker. Queue pressure refuses
    /// before creating a connection; the two-second wait never runs on Session.
    pub fn connect(
        &self,
        source: NamespaceId,
        target: NamespaceId,
        revision: u64,
    ) -> Result<PortalRequesterConnection, Errno> {
        let (reply, answer) = mpsc::sync_channel(1);
        self.connect
            .try_send(Connect {
                source,
                target,
                revision,
                deadline: Instant::now() + Duration::from_secs(2),
                reply,
            })
            .map_err(|_| Errno::EAGAIN)?;
        self.wake.wake();
        answer
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| Errno::EIO)?
    }
}
impl Drop for SessionPortalFileService {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.wake.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) mod tests;
