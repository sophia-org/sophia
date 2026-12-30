use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::Instant;

fn configure_host_options(command: &mut Command, spec: &ProcessLaunchSpec) {
    for key in &spec.removed_environment {
        command.env_remove(key);
    }
    if let Some(directory) = &spec.working_directory {
        command.current_dir(directory);
    }
    if spec.null_stdin {
        command.stdin(std::process::Stdio::null());
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessLaunchSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub environment: Vec<(OsString, OsString)>,
    pub removed_environment: Vec<OsString>,
    pub working_directory: Option<std::path::PathBuf>,
    pub null_stdin: bool,
    pub process_group: bool,
    pub protection_domain: Option<ProtectionDomainSpec>,
}

impl ProcessLaunchSpec {
    pub fn new(program: impl Into<OsString>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            environment: Vec::new(),
            removed_environment: Vec::new(),
            working_directory: None,
            null_stdin: false,
            process_group: false,
            protection_domain: None,
        }
    }

    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn process_group(mut self) -> Self {
        self.process_group = true;
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        let key = key.into();
        self.removed_environment.retain(|removed| *removed != key);
        self.environment.push((key, value.into()));
        self
    }

    pub fn env_remove(mut self, key: impl Into<OsString>) -> Self {
        let key = key.into();
        self.environment.retain(|(present, _)| *present != key);
        if !self.removed_environment.contains(&key) {
            self.removed_environment.push(key);
        }
        self
    }

    pub fn current_dir(mut self, directory: impl Into<std::path::PathBuf>) -> Self {
        self.working_directory = Some(directory.into());
        self
    }

    pub fn stdin_null(mut self) -> Self {
        self.null_stdin = true;
        self
    }

    pub fn protection_domain(mut self, protection_domain: ProtectionDomainSpec) -> Self {
        self.protection_domain = Some(protection_domain);
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProcessSupervisorError {
    LaunchChannelRequired,
    StaleLaunchGeneration,
    ProtectedLaunchRequired,
    HostLaunchDomainConflict,
    WrongProcess {
        expected: SupervisedProcessKind,
        actual: SupervisedProcessKind,
    },
    AlreadyRunning {
        process: SupervisedProcessKind,
    },
    SpawnFailed {
        process: SupervisedProcessKind,
        message: String,
    },
    WaitFailed {
        process: SupervisedProcessKind,
        message: String,
    },
    ProtectionDomainFailed {
        process: SupervisedProcessKind,
        message: String,
    },
}

impl fmt::Display for ProcessSupervisorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LaunchChannelRequired => f.write_str("a fresh launch channel is required"),
            Self::StaleLaunchGeneration => f.write_str("launch generation was already spent"),
            Self::ProtectedLaunchRequired => {
                f.write_str("launch channel requires a protection domain")
            }
            Self::HostLaunchDomainConflict => {
                f.write_str("host namespace launch cannot replace a required protection domain")
            }
            Self::WrongProcess { expected, actual } => write!(
                f,
                "supervisor command for {:?} cannot be applied to {:?}",
                actual, expected
            ),
            Self::AlreadyRunning { process } => {
                write!(f, "{process:?} process is already running")
            }
            Self::SpawnFailed { process, message } => {
                write!(f, "failed to spawn {process:?}: {message}")
            }
            Self::WaitFailed { process, message } => {
                write!(f, "failed to wait for {process:?}: {message}")
            }
            Self::ProtectionDomainFailed { process, message } => {
                write!(f, "failed to isolate {process:?}: {message}")
            }
        }
    }
}

impl std::error::Error for ProcessSupervisorError {}

impl SophiaErrorExt for ProcessSupervisorError {
    fn kind(&self) -> SophiaErrorKind {
        SophiaErrorKind::ExternalProcess
    }
}

#[derive(Debug)]
pub struct ProcessSupervisor {
    process: SupervisedProcessKind,
    spec: ProcessLaunchSpec,
    child: Option<ManagedChild>,
    termination_deadline: Option<Instant>,
    exit_status: Option<std::process::ExitStatus>,
    last_launch_generation: u64,
    launch_stderr: Option<std::os::fd::OwnedFd>,
    launch_pipes: Option<[std::os::fd::OwnedFd; 2]>,
    exec_gate: Option<sophia_linux_peer::ExecGateChild>,
    spawned_pid: Option<u32>,
}

#[derive(Debug)]
pub(super) enum ProcessHandle {
    Native(Child),
    #[cfg(all(sophia_puredarwin, target_os = "macos", feature = "procage-headless"))]
    Procage(Child),
    #[cfg(all(
        not(sophia_puredarwin),
        target_os = "macos",
        feature = "procage-headless"
    ))]
    Procage(Box<procage::Child>),
}

impl ProcessHandle {
    fn id(&self) -> u32 {
        match self {
            Self::Native(child) => child.id(),
            #[cfg(all(target_os = "macos", feature = "procage-headless"))]
            Self::Procage(child) => child.id(),
        }
    }

    fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        match self {
            Self::Native(child) => child.try_wait(),
            #[cfg(all(target_os = "macos", feature = "procage-headless"))]
            Self::Procage(child) => child.try_wait(),
        }
    }

    fn kill(&mut self) -> std::io::Result<()> {
        match self {
            Self::Native(child) => child.kill(),
            #[cfg(all(sophia_puredarwin, target_os = "macos", feature = "procage-headless"))]
            Self::Procage(child) => child.kill(),
            // Signal only the unreaped program. Procage's kill() also waits.
            #[cfg(all(
                not(sophia_puredarwin),
                target_os = "macos",
                feature = "procage-headless"
            ))]
            Self::Procage(child) => child.signal_program(rustix::process::Signal::KILL.as_raw()),
        }
    }
}

#[derive(Debug)]
struct ManagedChild {
    child: ProcessHandle,
    peer_pid: u32,
    protection: Option<ProtectionDomainEvidence>,
    /// What a protection domain runs. The child has not ended before it has.
    inside: Option<super::inside_process::InsideProcess>,
    /// The child itself was reaped. Its number may name another process now.
    reaped: bool,
    /// The program inside is still there long after that, and this was said.
    outlived: bool,
    launch_reservation: Option<LaunchReservation>,
    custody_active: Arc<AtomicBool>,
    // Opened by the first `poll_after_owner_wait`, so only supervisors whose
    // owner uses that visit hold one. `exit_armed` records the one attempt.
    exit: Option<std::os::fd::OwnedFd>,
    #[cfg(target_os = "linux")]
    exit_armed: bool,
    // Registration count above `EXIT_STATE` bits holding one of the states.
    exit_watch: AtomicU64,
}

/// How long a child has to end after it was asked to.
const TERMINATION_LIMIT: Duration = Duration::from_secs(2);

const OUTLIVED: &str = "the program outlived its protection domain";

const EXIT_STATE: u64 = 0b11;
const EXIT_UNOBSERVED: u64 = 0;
/// Not readable in one completed poll; excuses one `poll_after_owner_wait`.
const EXIT_QUIET: u64 = 1;
/// Readable or failed once. Never registered again for this child, so a
/// zombie nobody is ready to reap cannot keep ending the owner's waits.
const EXIT_SIGNALLED: u64 = 2;

/// One registration of a child's exit descriptor in an owner wait. Only the
/// result of a poll made with `fd` under this registration is accepted.
pub struct ExitWait<'a> {
    pub fd: rustix::event::PollFd<'a>,
    token: u64,
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        self.custody_active.store(false, Ordering::Release);
    }
}

impl ProcessSupervisor {
    pub fn new(process: SupervisedProcessKind, spec: ProcessLaunchSpec) -> Self {
        Self {
            process,
            spec,
            child: None,
            termination_deadline: None,
            exit_status: None,
            last_launch_generation: 0,
            launch_stderr: None,
            launch_pipes: None,
            exec_gate: None,
            spawned_pid: None,
        }
    }

    /// The owner supplies a single launch's stderr destination. It is moved
    /// into the spawn command, not retained for restart or cloned with policy.
    pub fn new_with_stderr(
        process: SupervisedProcessKind,
        spec: ProcessLaunchSpec,
        stderr: std::os::fd::OwnedFd,
    ) -> Self {
        let mut supervisor = Self::new(process, spec);
        supervisor.launch_stderr = Some(stderr);
        supervisor
    }

    /// Stdin and stdout of a single protected launch, for someone outside of
    /// Session. Its stderr goes nowhere, since Session keeps what it gets there.
    pub fn with_pipes(mut self, pipes: [std::os::fd::OwnedFd; 2]) -> Self {
        self.launch_pipes = Some(pipes);
        self
    }

    pub const fn process(&self) -> SupervisedProcessKind {
        self.process
    }

    /// One attempt's provenance rendezvous, consumed by the actual spawn.
    /// The caller releases it off this worker; it supplies no custody verdict.
    pub fn with_exec_gate(mut self, gate: sophia_linux_peer::ExecGateChild) -> Self {
        self.exec_gate = Some(gate);
        self
    }

    /// Diagnostic identity of the last actual spawn attempt, including an
    /// already reaped wrapper. This is never evidence of current custody.
    pub fn spawned_process_id(&self) -> Option<u32> {
        self.spawned_pid
    }

    /// Take the most recently reaped child's status once. For protected
    /// processes this is the wrapper's status, not a domain-operation outcome.
    /// A new launch attempt clears any unconsumed status from its predecessor.
    pub fn take_exit_status(&mut self) -> Option<std::process::ExitStatus> {
        self.exit_status.take()
    }

    /// Inspect the last reap for diagnostics without consuming it. Protected
    /// processes report the wrapper status; a new launch clears this value.
    pub fn exit_status(&self) -> Option<std::process::ExitStatus> {
        self.exit_status
    }

    pub fn launch_spec(&self) -> &ProcessLaunchSpec {
        &self.spec
    }

    /// Replace the next launch specification while no child exists.
    ///
    /// Restarting a protected role may require fresh capability epochs and
    /// revalidated resource bindings. A running child keeps the exact spec it
    /// was launched with.
    pub fn replace_launch_spec(
        &mut self,
        spec: ProcessLaunchSpec,
    ) -> Result<(), ProcessSupervisorError> {
        if self.child.is_some() {
            return Err(ProcessSupervisorError::AlreadyRunning {
                process: self.process,
            });
        }
        self.spec = spec;
        Ok(())
    }

    pub fn child_id(&self) -> Option<u32> {
        self.child.as_ref().map(|child| child.child.id())
    }

    pub fn peer_id(&self) -> Option<u32> {
        self.child.as_ref().map(|child| child.peer_pid)
    }

    /// Capture the peer identity before authorization. Bubblewrap reaps its
    /// own child, so check the parent relationship after opening the pidfd.
    #[cfg(target_os = "linux")]
    pub(crate) fn peer_pidfd(&self) -> std::io::Result<Option<std::os::fd::OwnedFd>> {
        let Some(managed) = &self.child else {
            return Ok(None);
        };
        let pid = rustix::process::Pid::from_raw(managed.peer_pid as i32)
            .ok_or_else(|| std::io::Error::other("invalid supervised peer PID"))?;
        let pidfd = match rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()) {
            Ok(pidfd) => pidfd,
            Err(rustix::io::Errno::SRCH) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if managed.protection.is_some() {
            // The wrapper is our unreaped child. If it has lost this peer,
            // the fd may name a recycled PID and must never authorize it.
            let wrapper = managed.child.id();
            let children =
                std::fs::read_to_string(format!("/proc/{wrapper}/task/{wrapper}/children"))?;
            if super::protection::parse_single_child_pid(&children) != Some(managed.peer_pid) {
                return Ok(None);
            }
        }
        Ok(Some(pidfd))
    }

    /// Only a direct unreaped child has a verifiable lifetime here. A
    /// wrapper's exit handle would say nothing about its inner process.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn peer_pidfd(&self) -> std::io::Result<Option<std::os::fd::OwnedFd>> {
        match &self.child {
            #[cfg(all(target_os = "macos", feature = "procage-headless"))]
            Some(managed)
                if matches!(managed.child, ProcessHandle::Procage(_))
                    && managed.peer_pid == managed.child.id()
                    && !managed.reaped =>
            {
                sophia_linux_peer::child_exit_handle(managed.peer_pid).map(Some)
            }
            Some(managed) if managed.protection.is_none() => {
                sophia_linux_peer::child_exit_handle(managed.child.id()).map(Some)
            }
            _ => Ok(None),
        }
    }

    pub fn protection_evidence(&self) -> Option<&ProtectionDomainEvidence> {
        self.child
            .as_ref()
            .and_then(|child| child.protection.as_ref())
    }

    /// The generation consumed by this child's own successful protected spawn.
    /// Session compares it with its reservation before activating the relay.
    pub fn launch_generation(&self) -> Option<u64> {
        self.child.as_ref().and_then(|child| {
            child
                .launch_reservation
                .as_ref()
                .map(LaunchReservation::generation)
        })
    }

    /// Nonblocking custody check immediately before admission. try_wait caches
    /// an observed exit in Child; the ordinary poll still reports/reaps it once.
    /// A termination request withdraws custody before the process actually exits.
    pub fn has_live_launch(
        &mut self,
        reservation: &LaunchReservation,
        role: ProtectionDomainRole,
    ) -> Result<bool, ProcessSupervisorError> {
        if self.termination_deadline.is_some() {
            return Ok(false);
        }
        let Some(child) = self.child.as_mut() else {
            return Ok(false);
        };
        let role_matches = match &child.protection {
            Some(proof) => proof.roles.contains(&role),
            // Host application custody is deliberately weaker than protected
            // desktop-role custody. Only the explicit host handoff below can
            // install a reservation without protection evidence.
            None => {
                self.process == SupervisedProcessKind::NamespaceClient
                    && role == ProtectionDomainRole::NamespaceClient
            }
        };
        if child.launch_reservation.as_ref() != Some(reservation) || !role_matches {
            return Ok(false);
        }
        let live = child
            .child
            .try_wait()
            .map(|status| status.is_none())
            .map_err(|error| ProcessSupervisorError::WaitFailed {
                process: self.process,
                message: error.to_string(),
            });
        if !matches!(live, Ok(true)) {
            child.custody_active.store(false, Ordering::Release);
        }
        live
    }

    /// Hand current custody to a role worker without handing it the supervisor.
    /// The wrapper is our unreaped child when its pidfd is opened; peer_pidfd
    /// separately checks the protected child's parent relationship. Neither
    /// handle is obtained from a connecting socket or a peer's identity claim.
    pub fn launch_custody(
        &mut self,
        reservation: &LaunchReservation,
        role: ProtectionDomainRole,
    ) -> std::io::Result<Option<LaunchCustody>> {
        if !self
            .has_live_launch(reservation, role)
            .map_err(std::io::Error::other)?
        {
            return Ok(None);
        }
        let Some(peer) = self.peer_pidfd()? else {
            return Ok(None);
        };
        let managed = self.child.as_ref().expect("live child");
        let wrapper = sophia_linux_peer::child_exit_handle(managed.child.id())?;
        let custody = LaunchCustody::new(managed.custody_active.clone(), wrapper, peer);
        Ok(custody.is_live()?.then_some(custody))
    }

    /// Consume a new channel, including on failure. Once used, ordinary start
    /// commands cannot silently launch a replacement without authentication.
    pub fn start_with_launch_channel(
        &mut self,
        channel: LaunchChannel,
    ) -> Result<SupervisorEvent, ProcessSupervisorError> {
        if channel.generation <= self.last_launch_generation {
            return Err(ProcessSupervisorError::StaleLaunchGeneration);
        }
        self.last_launch_generation = channel.generation;
        self.start_after_with_channel(Duration::ZERO, Some(channel))
    }

    /// Launch an explicitly trusted-host application without claiming a
    /// protection domain. This path cannot authorize a desktop role, and an
    /// ordinary unauthenticated start cannot manufacture its reservation.
    pub fn start_host_namespace_client(
        &mut self,
        channel: LaunchChannel,
    ) -> Result<SupervisorEvent, ProcessSupervisorError> {
        self.ensure_process(SupervisedProcessKind::NamespaceClient)?;
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-resident-transfer"
        ))]
        if channel.panel_source.is_some() {
            return Err(ProcessSupervisorError::ProtectedLaunchRequired);
        }
        if channel.issuer.is_some() {
            return Err(ProcessSupervisorError::ProtectedLaunchRequired);
        }
        if channel.generation <= self.last_launch_generation {
            return Err(ProcessSupervisorError::StaleLaunchGeneration);
        }
        self.last_launch_generation = channel.generation;
        if self.spec.protection_domain.is_some() {
            return Err(ProcessSupervisorError::HostLaunchDomainConflict);
        }
        if self.child.is_some() {
            return Err(ProcessSupervisorError::AlreadyRunning {
                process: self.process,
            });
        }
        self.spawned_pid = None;
        self.exit_status = None;
        if self
            .spec
            .environment
            .iter()
            .any(|(key, _)| key == LAUNCH_AUTH_FD_ENV || key == GRANT_ISSUER_FD_ENV)
        {
            return Err(ProcessSupervisorError::SpawnFailed {
                process: self.process,
                message: "reserved launch-channel environment".into(),
            });
        }
        use std::os::fd::AsRawFd;
        let reservation = channel.reservation();
        let mut command = Command::new(&self.spec.program);
        command
            .args(&self.spec.args)
            .envs(self.spec.environment.iter().cloned());
        configure_host_options(&mut command, &self.spec);
        command.env_remove(GRANT_ISSUER_FD_ENV);
        command.env(LAUNCH_AUTH_FD_ENV, channel.child.as_raw_fd().to_string());
        if self.spec.process_group {
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
        }
        sophia_linux_peer::inherit_one_fd_on_exec(&mut command, channel.child.into()).map_err(
            |error| ProcessSupervisorError::SpawnFailed {
                process: self.process,
                message: error.to_string(),
            },
        )?;
        if let Some(stderr) = self.launch_stderr.take() {
            command.stderr(std::process::Stdio::from(stderr));
        }
        if let Some(gate) = self.exec_gate.take() {
            gate.install(&mut command);
        }
        let child = command
            .spawn()
            .map_err(|error| ProcessSupervisorError::SpawnFailed {
                process: self.process,
                message: error.to_string(),
            })?;
        drop(command);
        self.exit_status = None;
        self.spawned_pid = Some(child.id());
        self.child = Some(ManagedChild {
            peer_pid: child.id(),
            exit: None,
            #[cfg(target_os = "linux")]
            exit_armed: false,
            exit_watch: AtomicU64::new(EXIT_UNOBSERVED),
            child: ProcessHandle::Native(child),
            protection: None,
            inside: None,
            reaped: false,
            outlived: false,
            launch_reservation: Some(reservation),
            custody_active: Arc::new(AtomicBool::new(true)),
        });
        Ok(SupervisorEvent::ProcessStarted)
    }

    pub fn apply(
        &mut self,
        command: SupervisorCommand,
    ) -> Result<Option<SupervisorEvent>, ProcessSupervisorError> {
        match command {
            SupervisorCommand::None => Ok(None),
            SupervisorCommand::GiveUp { process } => {
                self.ensure_process(process)?;
                Ok(None)
            }
            SupervisorCommand::StartProcess { process, delay } => {
                self.ensure_process(process)?;
                self.start_after(delay).map(Some)
            }
        }
    }

    pub fn poll(&mut self) -> Result<Option<SupervisorEvent>, ProcessSupervisorError> {
        if self.termination_deadline.is_some() {
            return self
                .poll_termination()
                .map(|done| done.then_some(SupervisorEvent::ProcessExited));
        }
        let Some(child) = self.child.as_mut() else {
            return Ok(None);
        };
        // The ordinary visit always reaps; an unused quiet result is spent.
        let _ = child
            .exit_watch
            .try_update(Ordering::AcqRel, Ordering::Acquire, |watch| {
                (watch & EXIT_STATE == EXIT_QUIET).then_some(watch & !EXIT_STATE)
            });

        match child.child.try_wait() {
            Ok(Some(status)) => {
                self.exit_status = Some(status);
                child.reaped = true;
                self.termination_deadline = Some(Instant::now() + TERMINATION_LIMIT);
                self.poll_inside()
                    .map(|done| done.then_some(SupervisorEvent::ProcessExited))
            }
            Ok(None) => Ok(None),
            Err(error) => Err(ProcessSupervisorError::WaitFailed {
                process: self.process,
                message: error.to_string(),
            }),
        }
    }

    /// The reap visit for a caller that has just checked its child is in
    /// steady service: no restart, settlement, stop or proof in progress. If
    /// the owner's last wait polled this exact child's exit descriptor and
    /// found it quiet, that result stands in for this one visit. An exit
    /// after that poll ends the next wait that registers the descriptor, or
    /// is reaped by the next visit. Everything else is `poll`.
    pub fn poll_after_owner_wait(
        &mut self,
    ) -> Result<Option<SupervisorEvent>, ProcessSupervisorError> {
        if self.termination_deadline.is_none()
            && let Some(child) = self.child.as_mut()
        {
            #[cfg(target_os = "linux")]
            if !child.exit_armed {
                // Still our unreaped direct child: the PID cannot be reused.
                child.exit_armed = true;
                child.exit =
                    rustix::process::Pid::from_raw(child.child.id() as i32).and_then(|pid| {
                        rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()).ok()
                    });
            }
            let quiet = child
                .exit_watch
                .try_update(Ordering::AcqRel, Ordering::Acquire, |watch| {
                    (watch & EXIT_STATE == EXIT_QUIET).then_some(watch & !EXIT_STATE)
                });
            if quiet.is_ok() {
                return Ok(None);
            }
        }
        self.poll()
    }

    /// Offer the steady child's exit descriptor to an owner wait that already
    /// polls. Registering discards any earlier result. A terminating or
    /// absent child, one never visited by `poll_after_owner_wait`, or one
    /// whose descriptor already signalled offers nothing.
    pub fn exit_wait(&self) -> Option<ExitWait<'_>> {
        if self.termination_deadline.is_some() {
            return None;
        }
        let child = self.child.as_ref()?;
        let exit = child.exit.as_ref()?;
        let registered = child
            .exit_watch
            .try_update(Ordering::AcqRel, Ordering::Acquire, |watch| {
                (watch & EXIT_STATE != EXIT_SIGNALLED)
                    .then_some((watch >> 2).wrapping_add(1) << 2 | EXIT_UNOBSERVED)
            })
            .ok()?;
        Some(ExitWait {
            fd: rustix::event::PollFd::new(exit, rustix::event::PollFlags::IN),
            token: (registered >> 2).wrapping_add(1) << 2,
        })
    }

    /// Record what a completed poll returned for `wait.fd`. A superseded
    /// registration, another supervisor's registration or another descriptor
    /// records nothing.
    pub fn observe_exit_wait(&self, wait: &ExitWait<'_>, polled: &rustix::event::PollFd<'_>) {
        use std::os::fd::{AsFd, AsRawFd};
        if self.termination_deadline.is_none()
            && let Some(child) = &self.child
            && let Some(exit) = &child.exit
            && wait.fd.as_fd().as_raw_fd() == exit.as_raw_fd()
            && polled.as_fd().as_raw_fd() == exit.as_raw_fd()
        {
            let seen = if polled.revents().is_empty() {
                EXIT_QUIET
            } else {
                EXIT_SIGNALLED
            };
            let _ = child.exit_watch.compare_exchange(
                wait.token | EXIT_UNOBSERVED,
                wait.token | seen,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }

    /// Signal once without sleeping or transferring the child out of custody.
    pub fn request_termination(&mut self) -> Result<(), ProcessSupervisorError> {
        self.request_end(false)
    }

    /// After revoking a confined role, stop its pinned inner process and
    /// leave the wrapper available to reap it. The ordinary deadline still
    /// applies to a wrapper which fails to exit.
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn request_confined_termination(&mut self) -> Result<(), ProcessSupervisorError> {
        self.request_end(true)
    }

    fn request_end(&mut self, inner_first: bool) -> Result<(), ProcessSupervisorError> {
        if self.termination_deadline.is_some() || self.child.is_none() {
            return Ok(());
        }
        self.termination_deadline = Some(Instant::now() + TERMINATION_LIMIT);
        let managed = self.child.as_mut().expect("checked child");
        managed.custody_active.store(false, Ordering::Release);
        if managed
            .child
            .try_wait()
            .map_err(|error| ProcessSupervisorError::WaitFailed {
                process: self.process,
                message: error.to_string(),
            })?
            .is_some()
        {
            return Ok(());
        }
        if inner_first && let Some(inside) = &managed.inside {
            return inside
                .end()
                .map(|_| ())
                .map_err(|error| ProcessSupervisorError::WaitFailed {
                    process: self.process,
                    message: error.to_string(),
                });
        }
        if self.spec.process_group {
            let pid =
                rustix::process::Pid::from_raw(managed.child.id() as i32).ok_or_else(|| {
                    ProcessSupervisorError::WaitFailed {
                        process: self.process,
                        message: "supervised process PID is invalid".into(),
                    }
                })?;
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::TERM);
        } else {
            managed
                .child
                .kill()
                .map_err(|error| ProcessSupervisorError::WaitFailed {
                    process: self.process,
                    message: error.to_string(),
                })?;
        }
        Ok(())
    }

    /// One nonblocking reap visit. A pending or failed visit retains the child
    /// and prevents launch-spec replacement. This does not prove GPU cleanup.
    /// A protected child is done once the program inside has ended as well.
    pub fn poll_termination(&mut self) -> Result<bool, ProcessSupervisorError> {
        let Some(managed) = self.child.as_mut() else {
            self.termination_deadline = None;
            return Ok(true);
        };
        let Some(deadline) = self.termination_deadline else {
            return Ok(false);
        };
        if managed.reaped {
            return self.poll_inside();
        }
        let status =
            managed
                .child
                .try_wait()
                .map_err(|error| ProcessSupervisorError::WaitFailed {
                    process: self.process,
                    message: error.to_string(),
                })?;
        let exited = status.is_some();
        // The single-process Procage domain cannot fork. Its handle owns
        // cleanup, and a reaped pid must never select a process group.
        if matches!(managed.child, ProcessHandle::Native(_))
            && self.spec.process_group
            && (exited || Instant::now() >= deadline)
        {
            let pid =
                rustix::process::Pid::from_raw(managed.child.id() as i32).ok_or_else(|| {
                    ProcessSupervisorError::WaitFailed {
                        process: self.process,
                        message: "supervised process PID is invalid".into(),
                    }
                })?;
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        } else if !exited && Instant::now() >= deadline {
            managed
                .child
                .kill()
                .map_err(|error| ProcessSupervisorError::WaitFailed {
                    process: self.process,
                    message: error.to_string(),
                })?;
        }
        if exited {
            self.exit_status = status;
            managed.reaped = true;
            self.termination_deadline = Some(Instant::now() + TERMINATION_LIMIT);
            return self.poll_inside();
        }
        Ok(false)
    }

    /// The child is reaped. The program inside has a session of its own, and
    /// the launcher's end reaches it only from some point of its start on.
    fn poll_inside(&mut self) -> Result<bool, ProcessSupervisorError> {
        let inside = self.child.as_ref().and_then(|child| child.inside.as_ref());
        let gone = inside
            .map_or(Ok(true), |inside| inside.end())
            .map_err(|error| ProcessSupervisorError::WaitFailed {
                process: self.process,
                message: error.to_string(),
            })?;
        if gone {
            self.child = None;
            self.termination_deadline = None;
        } else if self
            .termination_deadline
            .is_some_and(|at| Instant::now() >= at)
            && let Some(child) = self.child.as_mut()
            && !child.outlived
        {
            // Never called stopped, so nothing replaces it.
            child.outlived = true;
            tracing::error!(process = ?self.process, "{OUTLIVED}");
        }
        Ok(gone)
    }

    pub fn terminate(&mut self) -> Result<(), ProcessSupervisorError> {
        self.request_termination()?;
        while !self.poll_termination()? {
            if self.child.as_ref().is_some_and(|child| child.outlived) {
                return Err(ProcessSupervisorError::WaitFailed {
                    process: self.process,
                    message: OUTLIVED.into(),
                });
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn start_after(&mut self, delay: Duration) -> Result<SupervisorEvent, ProcessSupervisorError> {
        self.start_after_with_channel(delay, None)
    }

    fn start_after_with_channel(
        &mut self,
        delay: Duration,
        channel: Option<LaunchChannel>,
    ) -> Result<SupervisorEvent, ProcessSupervisorError> {
        if self.child.is_some() {
            return Err(ProcessSupervisorError::AlreadyRunning {
                process: self.process,
            });
        }

        #[cfg(all(target_os = "macos", feature = "procage-headless"))]
        if self.process == SupervisedProcessKind::ServiceProvider
            && channel.as_ref().is_none_or(|c| c.role_stream.is_none())
        {
            return Err(ProcessSupervisorError::LaunchChannelRequired);
        }
        if self.last_launch_generation != 0 && channel.is_none() {
            return Err(ProcessSupervisorError::LaunchChannelRequired);
        }
        if (channel.is_some() || self.launch_pipes.is_some())
            && self.spec.protection_domain.is_none()
        {
            return Err(ProcessSupervisorError::ProtectedLaunchRequired);
        }

        self.exit_status = None;

        self.spawned_pid = None;

        if !delay.is_zero() {
            std::thread::sleep(delay);
        }

        let managed = if let Some(domain) = &self.spec.protection_domain {
            let result = super::protection::spawn_protected_with_io(
                self.process,
                &self.spec,
                domain,
                channel,
                self.launch_stderr.take(),
                self.launch_pipes.take(),
                self.exec_gate.take(),
            );
            let protected = match result {
                Err(ProtectionDomainLaunchError::ExitedBeforeReady { process, status })
                    if self.process == SupervisedProcessKind::NamespaceClient =>
                {
                    self.spawned_pid = Some(process);
                    self.exit_status = Some(status);
                    return Ok(SupervisorEvent::ProcessExited);
                }
                result => {
                    result.map_err(|error| ProcessSupervisorError::ProtectionDomainFailed {
                        process: self.process,
                        message: error.to_string(),
                    })?
                }
            };
            ManagedChild {
                peer_pid: protected.evidence.peer_pid,
                exit: None,
                #[cfg(target_os = "linux")]
                exit_armed: false,
                exit_watch: AtomicU64::new(EXIT_UNOBSERVED),
                child: protected.child,
                protection: Some(protected.evidence),
                inside: protected.inside,
                reaped: false,
                outlived: false,
                launch_reservation: protected.launch_reservation,
                custody_active: Arc::new(AtomicBool::new(true)),
            }
        } else {
            let mut command = Command::new(&self.spec.program);
            command.args(&self.spec.args);
            command.envs(self.spec.environment.iter().cloned());
            configure_host_options(&mut command, &self.spec);
            #[cfg(unix)]
            if self.spec.process_group {
                std::os::unix::process::CommandExt::process_group(&mut command, 0);
            }
            if let Some(stderr) = self.launch_stderr.take() {
                command.stderr(std::process::Stdio::from(stderr));
            }
            if let Some(gate) = self.exec_gate.take() {
                gate.install(&mut command);
            }
            let child = command
                .spawn()
                .map_err(|error| ProcessSupervisorError::SpawnFailed {
                    process: self.process,
                    message: error.to_string(),
                })?;
            ManagedChild {
                peer_pid: child.id(),
                exit: None,
                #[cfg(target_os = "linux")]
                exit_armed: false,
                exit_watch: AtomicU64::new(EXIT_UNOBSERVED),
                child: ProcessHandle::Native(child),
                protection: None,
                inside: None,
                reaped: false,
                outlived: false,
                launch_reservation: None,
                custody_active: Arc::new(AtomicBool::new(true)),
            }
        };
        self.spawned_pid = Some(managed.child.id());
        self.child = Some(managed);
        Ok(SupervisorEvent::ProcessStarted)
    }

    fn ensure_process(&self, process: SupervisedProcessKind) -> Result<(), ProcessSupervisorError> {
        if process == self.process {
            Ok(())
        } else {
            Err(ProcessSupervisorError::WrongProcess {
                expected: self.process,
                actual: process,
            })
        }
    }
}

impl Drop for ProcessSupervisor {
    fn drop(&mut self) {
        // Startup can fail after the child exists but before the caller receives a
        // fully constructed role transport. Process ownership must remain with the
        // supervisor even on that partial path.
        let _ = self.terminate();
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../../tests/support/output_peer_identity.rs"]
mod output_peer_identity;
