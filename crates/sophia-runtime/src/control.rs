mod admin_client;
mod admission;
mod agent;
mod client;
mod files;
pub(crate) mod operator;
pub use operator::{
    OperatorCommands, OperatorCustody, OperatorIdentity, OperatorInput, OperatorPrincipal,
    OperatorProfile, OperatorVisibility,
};

pub use admin_client::AdminClient;
pub use agent::{AgentArrival, AgentProcess, AgentRecord, utc};

use sophia_protocol::{ControlCatalog, ControlCommand, ControlOutcome};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering};
use std::sync::{
    Arc, Mutex,
    mpsc::{Receiver, sync_channel},
};
use std::thread::JoinHandle;
use std::time::Instant;

pub const SOPHIA_CONTROL_SOCKET_ENV: &str = "SOPHIA_CONTROL_SOCKET";
pub const CONTROL_MAX_PENDING: usize = 16;

struct TicketState {
    // 0 queued, 3 asks for a fresh admission check, 4 checked, 1 dispatched,
    // 2 cancelled, 5 operator commit taken. Only the worker inspects peers.
    phase: AtomicU8,
    outcome: AtomicU16,
    settled: AtomicBool,
    wake: Arc<UnixStream>,
    operator: Option<Arc<operator::Lease>>,
}

#[derive(Clone)]
pub struct ControlTicket {
    pub connection: u64,
    pub request: u64,
    pub generation: u64,
    pub command: ControlCommand,
    pub received: Instant,
    state: Arc<TicketState>,
}

impl ControlTicket {
    /// For a command that comes to Session on another way than this service's
    /// files. The owner has checked who asks, and answers them itself. Nothing
    /// but the owner ends this ticket: `finish` before its dispatch cancels it.
    pub fn by_session(generation: u64, command: ControlCommand) -> io::Result<Self> {
        // No worker waits for the outcome, so that waking one goes nowhere.
        let (wake, _) = UnixStream::pair()?;
        Ok(Self {
            connection: 0,
            request: 0,
            generation,
            command,
            received: Instant::now(),
            state: Arc::new(TicketState {
                // There is no peer that a worker could check.
                phase: AtomicU8::new(4),
                outcome: AtomicU16::new(0),
                settled: AtomicBool::new(false),
                wake: Arc::new(wake),
                operator: None,
            }),
        })
    }

    /// None until it is settled.
    pub fn outcome(&self) -> Option<ControlOutcome> {
        let settled = self.state.settled.load(Ordering::Acquire);
        let outcome = self.state.outcome.load(Ordering::Acquire);
        settled
            .then(|| ControlOutcome::from_wire(outcome).ok())
            .flatten()
    }

    pub fn operator(&self) -> Option<OperatorIdentity> {
        self.state.operator.as_ref().map(|grant| grant.identity)
    }

    /// Claim only immediately before dispatch. A cancelled queued request
    /// cannot subsequently take effect, even if its event remained buffered.
    pub fn claim(&self) -> bool {
        let _live = if let Some(grant) = &self.state.operator {
            let Some(live) = grant.live() else {
                self.finish(ControlOutcome::Denied);
                return false;
            };
            Some(live)
        } else {
            None
        };
        if self
            .state
            .phase
            .compare_exchange(0, 3, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            wake(&self.state.wake);
        }
        self.state
            .phase
            .compare_exchange(4, 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
    /// Serialize one short, nonblocking owner effect with grant revocation.
    /// Never wait for another party or re-enter the grant inside the closure.
    /// A proposal may have been prepared earlier, while authority was valid.
    pub fn commit_operator(
        &self,
        current_catalog: u64,
        apply: impl FnOnce() -> ControlOutcome,
    ) -> bool {
        let Some(grant) = self.state.operator.as_ref() else {
            return false;
        };
        if self
            .state
            .phase
            .compare_exchange(1, 5, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        let Some(live) = grant.live() else {
            self.finish(ControlOutcome::Denied);
            return false;
        };
        if self.state.settled.load(Ordering::Acquire)
            || self.received.elapsed() >= files::COMMAND_TIMEOUT
        {
            drop(live);
            self.finish(ControlOutcome::TimedOut);
            return false;
        }
        if self.generation != current_catalog {
            drop(live);
            self.finish(ControlOutcome::Stale);
            return false;
        }
        let outcome = apply();
        drop(live);
        self.finish(outcome);
        true
    }

    pub fn dispatched(&self) -> bool {
        matches!(self.state.phase.load(Ordering::Acquire), 1 | 5)
    }
    pub fn cancelled(&self) -> bool {
        self.state.phase.load(Ordering::Acquire) == 2
    }
    pub fn finish(&self, outcome: ControlOutcome) {
        self.cancel_queued();
        if self
            .state
            .outcome
            .compare_exchange(0, outcome as u16, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
            && let Some(identity) = self.operator()
        {
            tracing::info!(
                ?identity,
                request = self.request,
                catalog = self.generation,
                ?outcome,
                "operator command settled"
            );
        }
        self.state.settled.store(true, Ordering::Release);
        wake(&self.state.wake);
    }
    fn expire(&self) {
        if self.cancel_queued() {
            self.finish(ControlOutcome::TimedOut);
        } else {
            let _ = self.state.outcome.compare_exchange(
                0,
                ControlOutcome::Indeterminate as u16,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }
    fn disconnect(&self) {
        if self.cancel_queued() {
            self.state.settled.store(true, Ordering::Release);
        }
    }
    fn cancel_queued(&self) -> bool {
        self.state
            .phase
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |phase| {
                matches!(phase, 0 | 3 | 4).then_some(2)
            })
            .is_ok()
    }
}

fn wake(stream: &UnixStream) {
    let _ = (&*stream).write(&[1]);
}

struct View {
    catalog: Arc<ControlCatalog>,
    excluded: Vec<u32>,
    /// What Session says about the desktop profile.
    profile: Option<String>,
}

/// One worker owns all untrusted byte streams. The owner loop never parses
/// sockets, inspects /proc, or waits on a client or a worker result.
pub struct ControlService {
    directory: PathBuf,
    socket: PathBuf,
    view: Arc<Mutex<View>>,
    requests: Receiver<ControlTicket>,
    stop: Arc<AtomicBool>,
    wake: Arc<UnixStream>,
    /// The owner's wake. The worker rings it after queuing a ticket, after
    /// settling a claim's admission recheck, and when it stops.
    owner_wake: sophia_wake::WakeSlot,
    agent: Option<AgentSide>,
    thread: Option<JoinHandle<()>>,
}

struct AgentSide {
    socket: PathBuf,
    pictures: PathBuf,
    record: AgentRecord,
    arrivals: Receiver<AgentArrival>,
    takers: Receiver<UnixStream>,
}

impl ControlService {
    /// Serve the administrative file contract through the shared 9P core,
    /// with the service's tickets and HostDomain admission.
    pub fn bind_files(runtime_directory: &Path) -> io::Result<Self> {
        Self::bind(runtime_directory, false)
    }

    /// With the two files about an agent's access and its socket beside this one.
    pub fn bind_files_for_agent(runtime_directory: &Path) -> io::Result<Self> {
        Self::bind(runtime_directory, true)
    }

    fn bind(runtime_directory: &Path, agent: bool) -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let metadata = std::fs::symlink_metadata(runtime_directory)?;
        if !runtime_directory.is_absolute()
            || !metadata.is_dir()
            || metadata.file_type().is_symlink()
            || metadata.uid() != rustix::process::geteuid().as_raw()
            || metadata.permissions().mode() & 0o077 != 0
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "control runtime directory must be private and owned",
            ));
        }
        let domain = admission::HostDomain::new()?;
        let mut nonce = [0_u8; 16];
        rustix::rand::getrandom(&mut nonce, rustix::rand::GetRandomFlags::empty())?;
        let session_id = [
            u64::from_le_bytes(nonce[..8].try_into().unwrap()),
            u64::from_le_bytes(nonce[8..].try_into().unwrap()),
        ];
        if session_id == [0, 0] {
            return Err(io::Error::other("invalid random session identity"));
        }
        let directory = runtime_directory.join(format!(
            "sophia-control-{:016x}{:016x}",
            session_id[0], session_id[1]
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&directory)?;
        let socket = directory.join("admin.9p");
        let agent_socket = directory.join("agent.9p");
        let picture_socket = directory.join("agent-picture");
        let setup = (|| {
            let listener = UnixListener::bind(&socket)?;
            std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
            listener.set_nonblocking(true)?;
            let (wake_tx, wake_rx) = UnixStream::pair()?;
            wake_tx.set_nonblocking(true)?;
            wake_rx.set_nonblocking(true)?;
            let wake = Arc::new(wake_tx);
            let view = Arc::new(Mutex::new(View {
                catalog: Arc::new(ControlCatalog {
                    generation: 1,
                    commands: Vec::new(),
                }),
                excluded: Vec::new(),
                profile: None,
            }));
            let stop = Arc::new(AtomicBool::new(false));
            let (tx, requests) = sync_channel(CONTROL_MAX_PENDING);
            let owner_wake = sophia_wake::WakeSlot::default();
            let (agent, door) = if agent {
                let bind = |socket: &Path| {
                    let listener = UnixListener::bind(socket)?;
                    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
                    listener.set_nonblocking(true)?;
                    Ok::<_, io::Error>(listener)
                };
                let (tx, arrivals) = sync_channel(agent::ARRIVALS);
                let (picture_tx, takers) = sync_channel(1);
                let record = AgentRecord::default();
                let door = agent::AgentDoor {
                    listener: bind(&agent_socket)?,
                    pictures: bind(&picture_socket)?,
                    takers: sophia_wake::SignalSender::new(picture_tx, owner_wake.clone()),
                    record: record.clone(),
                    arrivals: sophia_wake::SignalSender::new(tx, owner_wake.clone()),
                };
                let side = AgentSide {
                    socket: agent_socket.clone(),
                    pictures: picture_socket.clone(),
                    record,
                    arrivals,
                    takers,
                };
                (Some(side), Some(door))
            } else {
                (None, None)
            };
            let thread_owner_wake = owner_wake.clone();
            let thread_view = view.clone();
            let thread_stop = stop.clone();
            let thread_wake = wake.clone();
            let thread = std::thread::Builder::new()
                .name("sophia-admin-files".into())
                .spawn(move || {
                    // Dropped when the worker returns, which rings the owner
                    // after the queue is already disconnected.
                    let requests = sophia_wake::SignalSender::new(tx, thread_owner_wake.clone());
                    files::run(
                        listener,
                        wake_rx,
                        thread_wake,
                        domain,
                        session_id,
                        thread_view,
                        thread_stop,
                        requests,
                        thread_owner_wake,
                        door,
                    );
                })?;
            Ok(Self {
                directory: directory.clone(),
                socket: socket.clone(),
                view,
                requests,
                stop,
                wake,
                owner_wake,
                agent,
                thread: Some(thread),
            })
        })();
        if setup.is_err() {
            let _ = std::fs::remove_file(&socket);
            let _ = std::fs::remove_file(&agent_socket);
            let _ = std::fs::remove_file(&picture_socket);
            let _ = std::fs::remove_dir(&directory);
        }
        setup
    }
    pub fn socket_path(&self) -> &Path {
        &self.socket
    }
    /// Returns false under brief contention; the owner retries the publication
    /// next turn and continues rejecting old generations independently.
    pub fn publish(&self, catalog: Arc<ControlCatalog>, excluded: &[u32]) -> bool {
        if excluded.len() > 32 || sophia_protocol::validate_control_catalog(&catalog).is_err() {
            return false;
        }
        let Ok(mut view) = self.view.try_lock() else {
            return false;
        };
        view.catalog = catalog;
        view.excluded.clear();
        view.excluded.extend(excluded.iter());
        drop(view);
        wake(&self.wake);
        true
    }
    /// The file `profile`. Without it there is none.
    pub fn set_profile(&self, text: String) {
        if let Ok(mut view) = self.view.lock() {
            view.profile = Some(text);
        }
    }
    pub fn agent_record(&self) -> Option<&AgentRecord> {
        self.agent.as_ref().map(|agent| &agent.record)
    }
    pub fn agent_socket(&self) -> Option<&Path> {
        self.agent.as_ref().map(|agent| agent.socket.as_path())
    }
    pub fn try_agent(&self) -> Option<AgentArrival> {
        self.agent.as_ref()?.arrivals.try_recv().ok()
    }
    /// The process of `AgentRecord::set_picture_for`, at the socket
    /// `agent-picture` beside the agent's.
    pub fn try_picture_taker(&self) -> Option<UnixStream> {
        self.agent.as_ref()?.takers.try_recv().ok()
    }
    pub fn try_request(&self) -> Option<ControlTicket> {
        self.requests.try_recv().ok()
    }
    /// Installs the owner's wake. Installation rings once, so a ticket queued
    /// before the owner attached is not left for the next one.
    pub fn set_owner_wake(&self, notifier: sophia_wake::Notifier) {
        self.owner_wake.set(notifier);
    }
    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

use std::os::unix::fs::DirBuilderExt;

impl Drop for ControlService {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        wake(&self.wake);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = std::fs::remove_file(&self.socket);
        if let Some(agent) = &self.agent {
            let _ = std::fs::remove_file(&agent.socket);
            let _ = std::fs::remove_file(&agent.pictures);
        }
        let _ = std::fs::remove_dir(&self.directory);
    }
}
