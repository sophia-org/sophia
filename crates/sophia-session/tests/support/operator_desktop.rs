//! Disposable Session with a supervised signing agent and no public endpoint.
#[path = "operator_desktop_launch.rs"]
mod application;
#[path = "operator_desktop_choice.rs"]
mod choice;
#[path = "operator_desktop_exchange.rs"]
mod exchange;
#[path = "operator_seat_check.rs"]
mod seat_check;
use exchange::*;
#[path = "operator_desktop_frame.rs"]
mod frame;
#[cfg(test)]
pub(super) use frame::Reader as FrameReader;
#[path = "operator_desktop_remote.rs"]
mod locked;
pub(super) use locked::{Armed, Locked, Turn as LockedTurn};
#[path = "operator_desktop_native.rs"]
mod native;
#[path = "operator_desktop_ssh.rs"]
mod ssh;
#[path = "operator_desktop_window.rs"]
mod window;
use window::hold;
#[path = "operator_desktop_writer.rs"]
mod writer;
use super::operator_process::{bounded, launch, read, read_proof, send_stream, wait_success};
use super::operator_trial_display::{ChangeRequest, DisplayChange, TrialDisplay};
use super::*;
use crate::launch_authentication::{LaunchCoordinator, LaunchPolicy, WorkerAuthority};
use crate::operator::*;
use crate::session_lock::SessionLockState;

use sophia_factotum::operator::Purpose;
use sophia_protocol::{ControlCatalog, ControlOwner};
use sophia_runtime::{
    OperatorProfile, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole,
    ProtectionDomainSpec, ProtectionPath,
};
use std::io::{Read, Write};
use std::num::NonZeroU64;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

type TrialResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn require(ok: bool, reason: &'static str) -> std::io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(reason))
    }
}

const PRINCIPAL: Principal = Principal::ConfinedAgent(NonZeroU64::new(42).unwrap());

fn request(principal: Principal) -> Request {
    Request::Admit {
        principal,
        lease_ms: 10_000,
    }
}

fn policy(
    principal: Principal,
    desktop: Option<DesktopAccess>,
    window_access: Option<WindowAccess>,
    key: [u8; 32],
    commands: ControlCatalog,
    inspection: u64,
    expires_unix: u64,
) -> Policy {
    Policy {
        principal,
        key,
        expires_unix,
        profile: if desktop.is_some() {
            OperatorProfile::Operator
        } else {
            OperatorProfile::Isolated
        },
        consent: AssistantConsent::AskEveryTime,
        commands,
        inspection: NonZeroU64::new(inspection),
        window_access,
        desktop_access: desktop,
    }
}

enum Event {
    Launched(Box<ProcessSupervisor>, UnixStream, u64),
    Challenge(Box<Challenge>),
    Prompt([u8; 32]),
    Enrolled,
    Granted(OperatorStreams),
    Preview(OperatorStreams, sophia_protocol::SurfaceId),
    Window(UnixStream, Option<Vec<u8>>),
    Toggle(UnixStream),
    Clipboard(UnixStream),
    Desktop(DesktopStreams),
    Application(UnixStream),
    Held,
    Stopped,
}

enum Reply {
    Relay(Box<(Peer, [u8; 32])>),
    Proof(u64, Vec<u8>),
    Pam([u8; 32], sophia_factotum::secret::SecretBytes),
    Renew,
    InputClosed,
    Inspect,
    Finished,
    Choice(Vec<u8>, bool),
    Held,
    Cut(hold::Cause),
    Stop,
    Disconnected,
}

enum End {
    Completed,
    Refused,
}

#[derive(PartialEq)]
enum Phase {
    Waiting,
    Switching,
    Proving,
    Active,
    Draining,
    Stopped,
}

struct Trial {
    handoff: Option<SessionHandoff>,
    bridge: String,
    renewals: u8,
    single_surface: bool,
    clients: Option<choice::Clients>,
    followup: Option<writer::Staged>,
    capture_target: Option<sophia_9p_authority::driver::Target>,
    enrolled: bool,
    console: UnixStream,
    indicator: Option<Box<Indicator>>,
    agent: Option<(WorkerAuthority, [u8; 32])>,
    writer: Option<writer::Writer>,
    scope: Vec<String>,
    expires_unix: u64,
    events: SyncSender<Event>,
    completed: SyncSender<End>,
    replies: Receiver<Reply>,
    wake: Option<sophia_wake::Notifier>,
    phase: Phase,
    windows: Option<window::Windows>,
    hold: Option<hold::Hold>,
    window_access: Option<WindowAccess>,
    desktop: Option<DesktopAccess>,
    edit: bool,
    reader: Option<frame::Reader>,
    remote_pam: Option<sophia_factotum::client::SessionClient>,
    locked: Option<Box<locked::Entry>>,
    application: Option<application::Launch>,
    ingress: Option<sophia_x_authority::XWindowIngress>,
    stop_during: String,
    display_change: Option<DisplayChange>,
    change_request: ChangeRequest,
    native: bool,
}

impl OperatorHost for Trial {
    fn command_queued(&mut self, seat: &mut AuthenticatedSeat) {
        if self.hold.is_some() {
            if let Err(error) = self.hold_command(seat) {
                self.failed(seat, error);
            }
            return;
        }
        if let Some(writer) = self.writer.as_mut().filter(|w| w.next.is_none()) {
            writer.queued += 1;
            // Repeat Writer's first successful action, this time revoking before dispatch.
            if writer.queued == 3 && seat.needs_notice() {
                eprintln!("operator_trial writer=pending");
                seat.remove(writer::PRINCIPAL);
            }
        }
    }

    fn needs_disposable_capture(&self) -> bool {
        self.single_surface
            && self.phase == Phase::Active
            && self.reader.as_ref().is_some_and(frame::Reader::needs_frame)
    }

    fn take_trial_lock(&mut self) -> bool {
        self.hold.as_mut().is_some_and(hold::Hold::take_lock)
    }

    fn disposable_complete(&self) -> bool {
        self.phase == Phase::Stopped
            && (self.clients.is_some()
                || self.hold.as_ref().is_some_and(|hold| {
                    hold.quiet()
                        && (self.window_access.is_some()
                            || std::path::Path::new("/tmp/workload-done").is_file())
                })
                || (matches!(self.bridge.as_str(), "browse" | "control")
                    && std::path::Path::new("/tmp/workload-done").is_file()))
    }

    fn namespace_capabilities(&self) -> NamespaceCapabilities {
        window::capabilities(window::right_name(self.window_access), false)
    }

    fn take_armed(&mut self) -> TrialResult<Option<Box<Armed>>> {
        Armed::take(self)
    }

    fn unavailable(&mut self) {
        if self.locked.as_ref().is_some_and(|entry| entry.started()) {
            self.locked.take();
            self.stop_reader();
            self.phase = Phase::Stopped;
        }
    }
    fn disposable_display(&self) -> Option<Box<dyn OperatorDisplay>> {
        let mut display = TrialDisplay::try_new().ok()?;
        display.request = self.change_request.clone();
        Some(Box::new(display))
    }

    fn validate(
        &self,
        config: &PersistentXtermSessionConfig,
    ) -> Result<(), Box<dyn std::error::Error>> {
        require(
            !config.native_scanout
                && config.input_devices.is_empty()
                && config.input_seat.is_none()
                && config
                    .max_runtime
                    .is_some_and(|d| d <= Duration::from_secs(60))
                && !config.admit_xtest
                && config.factotum.is_some()
                && config.control_access != sophia_config::DesktopControlAccess::HostAdmin
                && config.inspection_access != sophia_config::DesktopInspectionAccess::HostAdmin,
            "unsafe trial configuration",
        )?;
        Ok(())
    }

    fn connect(
        &mut self,
        launches: &mut LaunchCoordinator,
        namespace: sophia_protocol::NamespaceId,
        registry: &Arc<Mutex<NamespaceRegistry>>,
        wake: sophia_wake::Notifier,
    ) -> Result<AuthenticatedSeat, Box<dyn std::error::Error>> {
        let mut domain =
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])?;
        let seat_trial = self.handoff.is_none();
        for peer in [
            "command-peer",
            "observe-peer",
            "window-peer",
            "semantic-peer",
            "clipboard-peer",
            "frame-peer",
            "capture-peer",
            "input-peer",
            "desktop-peer",
            "launch-peer",
        ] {
            let path = format!("/build/{peer}");
            if !seat_trial && std::path::Path::new(&path).is_file() {
                domain = domain.path(ProtectionPath::read_only_at(path, format!("/{peer}")))?;
            }
        }
        let relay = !seat_trial && std::path::Path::new("/build/ssh-relay").is_file();
        if relay {
            domain = domain
                .path(ProtectionPath::read_only_at(
                    "/build/ssh-relay",
                    "/ssh-operator",
                ))?
                .path(ProtectionPath::read_only_at("/probe/passwd", "/etc/passwd"))?;
        }
        if !seat_trial && !self.bridge.is_empty() && self.clients.is_none() {
            domain = domain.path(ProtectionPath::read_only_at("/build/intent", "/intent"))?;
        }
        let pair = !seat_trial && std::env::var("SOPHIA_TRIAL_TWO_AGENTS").as_deref() == Ok("1");
        let agent = if seat_trial {
            "/opt/sophia-window-trial/operator-agent"
        } else {
            "/build/operator-agent"
        };
        let spec = ProcessLaunchSpec::new(agent)
            .env(
                "TRIAL_AGENT",
                if seat_trial {
                    "seat-check"
                } else if pair {
                    "reader"
                } else if self.clients.is_some() {
                    "chosen"
                } else {
                    ""
                },
            )
            .env("BRIDGE", self.bridge.clone())
            .env("BRIDGE_GRANTS", (self.renewals + 1).to_string())
            .env("ACTIONS", std::env::var("SOPHIA_TRIAL_ACTIONS")?)
            .env("TRIAL_EXPIRES", std::env::var("TRIAL_EXPIRES")?)
            .env("EXPECT_REFUSAL", (!self.stop_during.is_empty()).to_string())
            .env("TRIAL_HOLD", hold::requested())
            .env("EXPIRE_DRAG", locked::expiry_trial().to_string())
            .env("NATIVE_APPLICATION", self.native.to_string())
            .env("TRIAL_WINDOW_RIGHT", window::right_name(self.window_access))
            .env("TRIAL_EDIT", if self.edit { "1" } else { "" })
            .env("RESUMED", self.enrolled.to_string());
        let (principal, spec) = choice::identity(
            spec,
            self.clients.as_ref().and_then(|c| c.state.as_ref()),
            enrollment::Role::Driver,
        )?;
        let policy = LaunchPolicy {
            principal,
            namespace: namespace.raw(),
            audience: principal,
            role: ProtectionDomainRole::NamespaceClient,
        };
        let (registration, supervisor, worker, mut wire, _) =
            launch(launches, policy, domain, spec, false)?;
        if !relay {
            let key = read(&mut wire)?;
            self.agent = Some((worker, key));
        }
        if self.window_access.is_some() {
            require(!relay, "window trial needs a confined agent")?;
            self.windows = Some(window::Windows::new(
                registry,
                namespace,
                sophia_protocol::ClientAuthenticationMethod::FactotumLaunch {
                    principal,
                    launch_generation: registration.launch_generation(),
                },
                &self.stop_during,
                self.native.then_some(launches),
                window::right_name(self.window_access),
                self.edit,
            )?);
        }
        let agent = Event::Launched(Box::new(supervisor), wire, registration.launch_generation());
        if pair {
            self.writer = Some(writer::Writer::launch(
                launches,
                registry,
                self.enrolled,
                agent,
                &self.events,
            )?);
        } else {
            self.launch_clients(launches, registry, agent)?;
        }
        self.wake = Some(wake);
        if relay && self.desktop == Some(DesktopAccess::InputAndFrames) {
            let pam = self.remote_pam.take().ok_or("missing remote verifier")?;
            self.locked = Some(Box::new(locked::Entry::new(launches, pam)?));
        }
        let mut seat = if let Some(handoff) = self.handoff.take() {
            handoff.open(Desktop::Disposable, launches)?
        } else {
            // Diskless fixture. The post-PAM parent holds the console, with no persistent enrollment.
            let mut seat = AuthenticatedSeat::new(Desktop::Disposable, launches)?;
            seat.bind_owner(self.console.try_clone()?)?;
            seat
        };
        if !self.bridge.is_empty() {
            seat.command_budget = Some(match self.bridge.as_str() {
                "invoke" => 1,
                "control" => 8,
                _ => 0,
            });
        }
        Ok(seat)
    }

    fn attach_x(&mut self, broker: &sophia_x_authority::XServerFrontendRouteBroker) {
        if let Some(entry) = &mut self.locked {
            entry.attach(broker);
        } else if let Some(windows) = &mut self.windows {
            windows.attach(broker.window_ingress());
        } else if self.desktop.is_some_and(DesktopAccess::input) {
            self.ingress = Some(broker.window_ingress());
        }
    }

    fn window_driver(&mut self) -> Option<&mut sophia_9p_authority::driver::DriverService> {
        self.windows.as_mut().map(|windows| &mut windows.service)
    }

    fn launch_turn(
        &mut self,
        seat: &mut AuthenticatedSeat,
        config: &PersistentXtermSessionConfig,
        turn: &mut ApplicationLaunchTurn<'_>,
        children: &mut Vec<ManagedSessionChild>,
        stopping: bool,
    ) {
        if let Some(app) = &mut self.application {
            if stopping
                || self.phase != Phase::Active
                || !seat.needs_notice()
                || !console_connected(&self.console)
            {
                self.failed(seat, "application authority ended".into());
            } else if let Err(error) = app.turn(config, turn, children) {
                self.failed(seat, error);
            }
        }
    }

    fn attach_native(
        &mut self,
        control: &mut crate::session_control::FrontendControl,
        batches: SyncSender<AuthorityObservedTransactionBatch>,
        acks: SyncSender<AuthorityClientControlAck>,
        portal: sophia_portal::execution_fence::PortalExecutionFence,
    ) {
        if let Some(windows) = &mut self.windows
            && let Some(app) = windows.native.as_mut()
        {
            windows.portal = Some(portal);
            app.attach(control, batches, acks);
        }
    }

    fn composed(
        &mut self,
        heads: &[sophia_backend_live::LivePresentedInputProjection],
        frame: Option<&sophia_renderer_live::LiveCpuComposedFrame>,
    ) {
        if self.phase == Phase::Active
            && let Some(reader) = &mut self.reader
        {
            reader.composed(heads, frame);
        }
        if let Some(windows) = &mut self.windows {
            windows.composed(heads);
        }
    }

    fn window_turn(&mut self, seat: &mut AuthenticatedSeat, scene: Option<DriverScene<'_>>) {
        if self.hold.is_some() {
            if let Err(error) = self.hold_turn(seat, scene) {
                self.failed(seat, error);
            }
            return;
        }
        // Preserve the original admission and surface across the gap between grants.
        if self.phase != Phase::Stopped
            && let Some(target) = self.capture_target
            && !scene.as_ref().is_some_and(|s| {
                matches!(s.committed, [only] if only.surface == target.surface)
                    && s.focused
                        .focused_surface(SeatId::from_raw(SESSION_SEAT_RAW))
                        == Some(target.surface)
                    && s.routes.admission_for_surface(target.surface) == Some(target.application)
            })
        {
            self.failed(seat, "capture target changed".into());
            return;
        }
        if let Some(reader) = &mut self.reader {
            if self.phase == Phase::Active
                && let Err(e) =
                    reader.turn(scene, seat, self.stop_during == "drag", self.wake.as_ref())
            {
                self.failed(seat, e);
            }
            return;
        }
        if let Some(windows) = &mut self.windows
            && let Err(error) = windows.turn(
                scene,
                seat,
                self.phase == Phase::Draining,
                self.display_change,
                &self.change_request,
                &self.events,
            )
        {
            self.failed(seat, error);
        }
    }

    fn service(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        public: &LivePublicPolicyState,
        shown: Option<sophia_backend_live::PresentedSessionNotice<'_>>,
    ) {
        if let Err(error) = self.progress(seat, lock, catalog, public, shown) {
            self.failed(seat, error);
        }
    }
}

impl Trial {
    fn failed(&mut self, seat: &mut AuthenticatedSeat, error: Box<dyn std::error::Error>) {
        self.locked.take();
        seat.interrupt();
        // Only the owner journal can name a cancellation. The app shares the trial log.
        if self.phase == Phase::Active
            && let Some(cause) = self
                .windows
                .as_ref()
                .and_then(window::Windows::cancellation)
        {
            let _ = writeln!(self.console, "cancelled {}", cause as u32);
        }
        self.windows.take();
        self.stop_reader();
        self.phase = Phase::Stopped;
        let _ = self.completed.try_send(End::Refused);
        eprintln!("operator_trial status=failed reason={error}");
    }

    fn stop_reader(&mut self) {
        self.application.take();
        if self.reader.as_mut().is_some_and(frame::Reader::stop) {
            self.reader.take();
        }
    }

    fn retire_client(&mut self) -> TrialResult {
        self.indicator.take();
        self.phase = Phase::Switching;
        self.events.try_send(Event::Stopped)?;
        Ok(())
    }

    fn progress(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        public: &LivePublicPolicyState,
        shown: Option<sophia_backend_live::PresentedSessionNotice<'_>>,
    ) -> TrialResult {
        if self.phase == Phase::Switching {
            return self.advance(seat);
        }
        if self.phase == Phase::Draining {
            if let Some(reader) = &mut self.reader {
                if !reader.stop() {
                    return Ok(());
                }
                self.reader
                    .take()
                    .unwrap()
                    .finish(self.stop_during == "drag", self.display_change)?;
            }
            if self.clients.is_some() {
                return self.retire_client();
            }
            if self.windows.as_ref().is_none_or(|w| w.drained()) {
                self.windows.take();
                self.phase = Phase::Stopped;
                self.events.try_send(Event::Stopped)?;
                self.completed.try_send(End::Completed)?;
            }
            return Ok(());
        }
        if self.hold.is_some() && self.hold_owns(seat, lock, catalog)? {
            return Ok(());
        }
        if self.phase == Phase::Active {
            if !console_connected(&self.console) {
                seat.indicator_lost(self.indicator.as_ref().ok_or("missing indicator")?);
                return Err("operator console closed".into());
            }
            match self.replies.try_recv() {
                Ok(Reply::Renew) if self.renewals > 0 => {
                    require(
                        seat.stop_current() && !seat.needs_notice(),
                        "renewal lost grant",
                    )?;
                    self.indicator.take();
                    self.renewals -= 1;
                    seat.command_budget = Some(if self.bridge == "control" { 8 } else { 0 });
                    self.console.write_all(b"stopped\n")?;
                    self.events.try_send(Event::Stopped)?;
                    self.phase = Phase::Waiting;
                    eprintln!("operator_trial renewal=retired");
                }
                Ok(end @ (Reply::Stop | Reply::Disconnected)) => {
                    if matches!(end, Reply::Disconnected) {
                        require(self.reader.is_none(), "unexpected desktop disconnect")?;
                        seat.observe(lock, catalog.generation);
                        require(!seat.needs_notice(), "grant survived disconnect")?;
                        self.console.write_all(b"disconnected\n")?;
                        eprintln!("operator_trial status=disconnected");
                    } else {
                        if let Some(writer) = &mut self.writer {
                            if let Some(next) = writer.next.take() {
                                require(seat.stop_current(), "reader grant ended early")?;
                                self.console.write_all(b"stopped\n")?;
                                self.enrolled = false;
                                self.switch_agent(next)?;
                                return Ok(());
                            }
                            require(writer.queued == 3, "missing pending writer command")?;
                            require(!seat.needs_notice(), "writer grant survived removal")?;
                            eprintln!("operator_trial writer=removed");
                        } else if self
                            .clients
                            .as_ref()
                            .is_some_and(choice::Clients::inspecting)
                        {
                            require(seat.stop_current(), "inspection ended early")?;
                        } else if let Some(windows) = self
                            .windows
                            .as_mut()
                            .filter(|_| self.window_access.is_some())
                        {
                            if !windows.revoked {
                                require(seat.stop_current(), "stop did not retire grant")?;
                            }
                            require(
                                self.change_request.get().is_none(),
                                "display change incomplete",
                            )?;
                            windows.finish(self.display_change)?;
                        } else if !self
                            .reader
                            .as_ref()
                            .is_some_and(|reader| reader.interrupted())
                        {
                            require(seat.stop_current(), "stop did not retire grant")?;
                        }
                        if let Some(app) = self.application.take() {
                            app.finish()?;
                        }
                        self.console.write_all(b"stopped\n")?;
                        eprintln!("operator_trial status=stopped");
                    }
                    if self.clients.is_some() && self.reader.is_none() {
                        self.retire_client()?;
                    } else if self.followup.is_some() {
                        let windows = self.windows.take().ok_or("missing input grant")?;
                        self.capture_target = Some(windows.target().ok_or("missing input target")?);
                        self.retire_client()?;
                    } else if self.native || self.reader.is_some() {
                        self.phase = Phase::Draining;
                    } else {
                        self.windows.take();
                        self.phase = Phase::Stopped;
                        self.events.try_send(Event::Stopped)?;
                        self.completed.try_send(End::Completed)?;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
                _ => return Err("operator disconnected".into()),
            }
            return Ok(());
        }
        if self.phase == Phase::Stopped {
            self.stop_reader();
            return Ok(());
        }
        let minimum = if self.single_surface || self.windows.as_ref().is_some_and(|w| w.single) {
            1
        } else {
            2
        };
        if !public.configured || public.reducer.scene().surfaces.len() < minimum {
            return Ok(());
        }
        if let Some(entry) = &mut self.locked {
            entry.turn(
                &self.console,
                lock,
                catalog,
                self.expires_unix,
                &self.replies,
                &self.events,
            )?;
            return Ok(());
        }
        if self.windows.as_ref().is_some_and(|w| w.scope().is_none()) {
            return Ok(());
        }
        let source = if self.desktop.is_some()
            || self.window_access.is_some()
            || matches!(self.bridge.as_str(), "commands" | "invoke")
        {
            None
        } else if let Some(source) = public
            .inspection
            .as_ref()
            .and_then(|i| i.service.operator_source())
        {
            require(source.generation() != 0, "unavailable inspection")?;
            Some(source)
        } else {
            return Ok(());
        };
        if self.phase == Phase::Waiting {
            let (principal, agent, scope) = match &self.writer {
                Some(w) if w.next.is_some() && w.replacement.is_none() => {
                    (PRINCIPAL, self.agent.as_ref(), &self.scope[..1])
                }
                Some(w) => (writer::PRINCIPAL, Some(&w.agent), &self.scope[..]),
                None if self.capture_target.is_some() => {
                    (writer::PRINCIPAL, self.agent.as_ref(), &self.scope[..])
                }
                None => (
                    self.clients
                        .as_ref()
                        .map_or(PRINCIPAL, choice::Clients::principal),
                    self.agent.as_ref(),
                    &self.scope[..],
                ),
            };
            let (peer, key) = match agent {
                Some((worker, key)) => (seat.protected_peer(worker.clone())?, *key),
                None => match self.replies.try_recv() {
                    Ok(Reply::Relay(facts)) => *facts,
                    Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(()),
                    _ => return Err("missing relay observations".into()),
                },
            };
            let mut permitted = catalog.clone();
            permitted
                .commands
                .retain(|c| c.owner == ControlOwner::Policy && scope.contains(&c.name));
            require(
                permitted.commands.len() == scope.len(),
                "unavailable inspection or ineligible action",
            )?;
            let enrollment = || {
                policy(
                    principal,
                    self.desktop,
                    self.window_access,
                    key,
                    permitted,
                    source.as_ref().map_or(0, |s| s.generation()),
                    self.expires_unix,
                )
            };
            if let Some(writer) = self.writer.take_if(|w| w.replacement.is_some()) {
                writer.check_retired(seat, lock, catalog, enrollment())?;
                self.scope.truncate(1);
                self.switch_agent(writer.next.ok_or("missing reader")?)?;
                return Ok(());
            }
            let request = if self.enrolled {
                match self
                    .windows
                    .as_ref()
                    .filter(|_| self.window_access.is_some())
                    .and_then(window::Windows::scope)
                {
                    Some(window) => Request::Drive {
                        principal,
                        lease_ms: 10_000,
                        window,
                    },
                    None => request(principal),
                }
            } else {
                Request::Enroll(enrollment())
            };
            seat.begin(request, peer, lock, catalog)?;
            self.phase = Phase::Proving;
            return Ok(());
        }
        let proof = match self.replies.try_recv() {
            Ok(Reply::Proof(attempt, proof)) => Some((attempt, proof)),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(e) => return Err(e.into()),
            Ok(_) => return Err("unexpected reply during operator proof".into()),
        };
        match seat.admission_turn(lock, catalog, shown, source, proof, |ch| {
            self.events
                .try_send(Event::Challenge(Box::new(ch)))
                .map_err(|_| std::io::Error::other("operator challenge not queued"))
        })? {
            None => (),
            Some(OwnerEvent::Enrolled) => {
                self.enrolled = true;
                self.phase = Phase::Waiting;
                if self.agent.is_none() {
                    self.events.try_send(Event::Enrolled)?;
                }
            }
            Some(OwnerEvent::Granted(indicator, streams)) => {
                let streams = *streams;
                self.indicator = Some(indicator);
                self.console.write_all(b"active\n")?;
                seat.set_owner_wake(self.wake.as_ref().ok_or("missing wake")?.clone());
                if let Some(access) = self.desktop {
                    let event = if access == DesktopAccess::LaunchWitness {
                        let (app, event) = application::Launch::open(streams)?;
                        self.application = Some(app);
                        event
                    } else {
                        let (reader, event) = frame::Reader::start(
                            streams,
                            access,
                            self.ingress.take(),
                            self.single_surface,
                        )?;
                        self.reader = Some(reader);
                        event
                    };
                    self.events.try_send(event)?;
                    self.phase = Phase::Active;
                    eprintln!(
                        "operator_trial status=active profile=operator access={access:?} consent=once"
                    );
                    return Ok(());
                }
                eprintln!("operator_trial status=active profile=isolated consent=once");
                let event = match self.windows.as_mut() {
                    Some(windows)
                        if self
                            .clients
                            .as_ref()
                            .is_some_and(choice::Clients::inspecting) =>
                    {
                        Some(Event::Preview(
                            streams,
                            windows.target().ok_or("lost input target")?.surface,
                        ))
                    }
                    Some(windows) => windows.open(streams)?,
                    None => Some(Event::Granted(streams)),
                };
                if let Some(event) = event {
                    self.events.try_send(event)?;
                }
                self.phase = Phase::Active;
            }
        }
        Ok(())
    }
}

fn private_input() -> TrialResult<UnixStream> {
    use rustix::net::{AddressFamily, SocketType, sockopt};
    let stdin = std::io::stdin();
    require(
        sockopt::socket_domain(&stdin)? == AddressFamily::UNIX
            && sockopt::socket_type(&stdin)? == SocketType::STREAM,
        "expected private Unix stream",
    )?;
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC)?;
    let channel = UnixStream::from(stdin.as_fd().try_clone_to_owned()?);
    channel.peer_addr()?;
    Ok(channel)
}

/// Only the dedicated test binary calls this entry. The normal Session
/// entry cannot install an operator host.
pub fn run_operator_trial() -> TrialResult {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if matches!(args.as_slice(), [verb] if verb == "signer") {
        // Its namespace has no /proc. It is the first process there, in its key store.
        require(
            rustix::process::geteuid().as_raw() == 0
                && rustix::process::getpid().is_init()
                && std::env::current_dir()? == std::path::Path::new("/key")
                && enrollment::run(&args)?,
            "expected a signer namespace",
        )?;
        return Ok(());
    }
    // Both sandbox layers map exactly one uid. Refuse initial-namespace root.
    let map = std::fs::read_to_string("/proc/self/uid_map")?;
    let ids: Vec<_> = map.split_whitespace().collect();
    if matches!(args.as_slice(), [verb] if verb == "attended-seat") {
        return seat_check::run(private_input()?);
    }
    require(
        rustix::process::geteuid().as_raw() == 0
            && matches!(ids.as_slice(), ["0", _, "1"])
            && std::env::current_dir()? == std::path::Path::new("/tmp"),
        "expected disposable launcher namespace",
    )?;
    if enrollment::run(&args)? {
        return Ok(());
    }
    let channel = private_input()?;
    match args.as_slice() {
        [arg] if arg == "launch" => desktop_launcher(channel),
        [arg] if arg == "session" => {
            delegated_desktop(SessionHandoff::receive_disposable(channel)?)
        }
        _ => Err("expected launch or session".into()),
    }
}

fn session_command() -> std::process::Command {
    let mut command = std::process::Command::new("/usr/bin/bwrap");
    command.args([
        "--die-with-parent",
        "--unshare-user",
        "--unshare-all",
        "--uid",
        "0",
        "--gid",
        "0",
        "--cap-add",
        "CAP_SETFCAP",
        "--ro-bind",
        "/",
        "/",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
        "--tmpfs",
        "/custody",
        "--chdir",
        "/tmp",
        "/build/trial",
        "session",
    ]);
    command
}

fn desktop_launcher(console: UnixStream) -> TrialResult {
    if std::env::var("BRIDGE_CLIENT").as_deref() == Ok("1") {
        require(
            std::env::var("SOPHIA_TRIAL_RESTART")? == "0"
                && std::env::var("BRIDGE_INSPECT")? == "1",
            "enrolled clients require one application Session",
        )?;
        let (custodian, policy, _signers) = enrollment::open(&console)?.ok_or("missing client")?;
        custodian.run_session(policy, &console, session_command())?;
        eprintln!("operator_trial checkpoint=committed round=0");
        return Ok(());
    }
    let directory = |path| -> std::io::Result<_> {
        std::fs::DirBuilder::new().mode(0o700).create(path)?;
        std::fs::File::open(path)
    };
    let scope = CheckpointScope {
        owner: NonZeroU64::new(1).unwrap(),
        authority: NonZeroU64::new(1).unwrap(),
        desktop: Desktop::Disposable,
    };
    let policies = directory("/custody/policies")?;
    let receipts = directory("/custody/receipts")?;
    let rounds = if std::env::var("SOPHIA_TRIAL_RESTART")? == "1" {
        2
    } else {
        1
    };
    for round in 0..rounds {
        let (custodian, policy) = if round == 0 {
            scope.create(&policies, &receipts)
        } else {
            scope.resume(&policies, &receipts)
        }?;
        custodian.run_session(policy, &console, session_command())?;
        eprintln!("operator_trial checkpoint=committed round={round}");
    }
    Ok(())
}

fn delegated_desktop(handoff: SessionHandoff) -> TrialResult {
    require(
        !std::path::Path::new("/custody/receipts").try_exists()?
            && !std::path::Path::new("/custody/policies").try_exists()?,
        "custodian directories visible to Session",
    )?;
    let resumed = handoff.resumed();
    let enrolled_client = std::env::var("BRIDGE_CLIENT").as_deref() == Ok("1");
    let state = enrolled_client
        .then(|| enrollment::state(&handoff))
        .transpose()?;
    for name in ["runtime", "config", "home", "cache", "state"] {
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(format!("/tmp/{name}"))?;
    }
    // Session and its children share the log. Delimit each record in one write.
    let record = |line: &str| {
        std::io::stderr()
            .write_all(format!("\n{line}\n").as_bytes())
            .unwrap()
    };
    crate::install_session_output(crate::SessionOutput::new(record, record))?;
    let bridge = std::env::var("SOPHIA_BRIDGE").unwrap_or_default();
    let launching = bridge == "launch" || std::path::Path::new("/build/launch-peer").is_file();
    let mut desktop = match bridge.as_str() {
        "capture" => Some(DesktopAccess::Capture),
        "frames" => Some(DesktopAccess::Frames),
        "scroll" => Some(DesktopAccess::Input),
        "launch" => Some(DesktopAccess::LaunchWitness),
        _ => None,
    };
    for (peer, access) in [
        ("launch-peer", DesktopAccess::LaunchWitness),
        ("frame-peer", DesktopAccess::Frames),
        ("capture-peer", DesktopAccess::Capture),
        ("desktop-peer", DesktopAccess::InputAndFrames),
        ("input-peer", DesktopAccess::Input),
    ] {
        if std::path::Path::new("/build/").join(peer).is_file() && desktop.replace(access).is_some()
        {
            return Err("ambiguous desktop trial".into());
        }
    }
    let frames = desktop.is_some();
    let relay = std::path::Path::new("/build/ssh-relay").is_file();
    let native = std::path::Path::new("/build/native-peer").is_file();
    let stop_during = std::env::var("SOPHIA_TRIAL_STOP_DURING").unwrap_or_default();
    let clipboard = std::env::var("SOPHIA_TRIAL_CLIPBOARD").unwrap_or_default();
    let window_access = match (
        matches!(bridge.as_str(), "input" | "hold")
            || std::path::Path::new("/build/window-peer").is_file(),
        std::path::Path::new("/build/semantic-peer").is_file(),
        matches!(bridge.as_str(), "paste" | "copy")
            || std::path::Path::new("/build/clipboard-peer").is_file(),
        clipboard.as_str(),
        std::env::var("SOPHIA_TRIAL_TOGGLE")
            .unwrap_or_default()
            .as_str(),
    ) {
        (false, false, false, "", "") if !native => None,
        (true, false, false, "", "") => Some(WindowAccess::Input),
        (false, false, true, "copy", "") if native && stop_during.is_empty() => {
            Some(WindowAccess::CopyFromWindow)
        }
        (false, false, true, "paste", "") if native && stop_during.is_empty() => {
            Some(WindowAccess::PasteToWindow)
        }
        (false, true, false, "", "read") if native && stop_during.is_empty() => {
            Some(WindowAccess::ReadToggle)
        }
        (false, true, false, "", "activate") if native && stop_during.is_empty() => {
            Some(WindowAccess::ActivateToggle)
        }
        _ => return Err("invalid window trial".into()),
    };
    let driving = window_access.is_some();

    if !bridge.is_empty() {
        require(
            resumed == enrolled_client
                && stop_during.is_empty()
                && !std::path::Path::new("/build/ssh-relay").exists()
                && match bridge.as_str() {
                    "commands" | "invoke" | "inspect" | "browse" | "control" => !driving && !frames,
                    "input" => window_access == Some(WindowAccess::Input),
                    "hold" => !native && window_access == Some(WindowAccess::Input),
                    "copy" | "paste" => native && clipboard == bridge,
                    "capture" | "frames" | "launch" => !driving && frames,
                    "scroll" => {
                        !driving
                            && desktop == Some(DesktopAccess::Input)
                            && std::env::var("BRIDGE_APPLICATION").as_deref() == Ok("1")
                    }
                    _ => false,
                },
            "invalid disposable agent scope",
        )?;
    }
    let display_change = match std::env::var("SOPHIA_TRIAL_DISPLAY_LOSS")
        .unwrap_or_default()
        .as_str()
    {
        "" => None,
        mode if (window_access == Some(WindowAccess::Input)
            && matches!(stop_during.as_str(), "key" | "drag"))
            || (desktop == Some(DesktopAccess::InputAndFrames)
                && stop_during == "drag"
                && relay) =>
        {
            Some(match mode {
                "rebind" => DisplayChange::Rebind,
                "suspend" => DisplayChange::Suspend,
                _ => return Err("unknown display change".into()),
            })
        }
        _ => return Err("display change needs a window or locked desktop stop check".into()),
    };
    let edit = match std::env::var("SOPHIA_TRIAL_EDIT")
        .unwrap_or_default()
        .as_str()
    {
        "" => false,
        "1" if window_access == Some(WindowAccess::Input) && stop_during.is_empty() => true,
        _ => return Err("edit needs an uninterrupted window input trial".into()),
    };
    if frames {
        require(
            !driving
                && !native
                && (stop_during.is_empty()
                    || (desktop == Some(DesktopAccess::InputAndFrames) && stop_during == "drag"))
                && (!relay
                    || (desktop == Some(DesktopAccess::InputAndFrames)
                        && !resumed
                        && (stop_during.is_empty()
                            || std::env::var("SOPHIA_TRIAL_DISCONNECT")? == "0")))
                && ["command-peer", "observe-peer"]
                    .iter()
                    .all(|peer| !std::path::Path::new("/build").join(peer).exists()),
            "incompatible frame trial",
        )?;
    }
    if locked::expiry_trial() {
        require(
            desktop == Some(DesktopAccess::InputAndFrames)
                && relay
                && stop_during == "drag"
                && display_change.is_none(),
            "expiry requires a locked remote drag",
        )?;
    }
    let choose = std::env::var("BRIDGE_INSPECT").as_deref() == Ok("1");
    require(
        !enrolled_client || choose,
        "client requires application inspection",
    )?;
    let interactive = matches!(bridge.as_str(), "browse" | "control");
    let hold = hold::Hold::from_trial(&bridge)?;
    let grants = if interactive || choose || hold.is_some() {
        let count = std::env::var("BRIDGE_GRANTS")?.parse::<u8>()?;
        require((1..=5).contains(&count), "invalid grant limit")?;
        count
    } else {
        1
    };
    let runtime = format!("--max-runtime-ms={}000", 10 * grants + 1);
    let mut args = vec![
        "--no-input",
        "--session-mode=normal",
        match (driving || frames, stop_during.as_str()) {
            (true, _) if native => "--session-app=terminal=/usr/bin/true",
            (true, "") if let Some(hold) = &hold => hold.application(),
            (true, "") if edit => "--session-app=terminal=/windows-edit",
            (true, "") if desktop == Some(DesktopAccess::Input) => {
                "--session-app=terminal=/windows-input"
            }
            (false, "") => "--session-app=terminal=/probe/focus",
            (true, "") => "--session-app=terminal=/windows",
            (true, "key") => "--session-app=terminal=/windows-key",
            (true, "drag") => "--session-app=terminal=/windows-drag",
            _ => return Err("invalid stop mode".into()),
        },
        "--session-action-app=terminal=terminal",
        "--session-app=browser=/usr/bin/true",
        "--session-action-app=browser=browser",
        if interactive || choose || hold.is_some() {
            &runtime
        } else {
            "--max-runtime-ms=6000"
        },
        "--wm-interface=sophia_wm_v1",
        "--wm-transport=9p2000.L",
        "--wm-process=/build/wm",
        "--config=/probe/core.kdl",
        "--desktop-profile=/probe/desktop.kdl",
        "--display=:95",
        "--factotum-agent=/build/sophia-factotum",
        "--factotum-pam-helper=/helper/pam",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    if !native {
        args.push("--session-start=terminal".into());
        if bridge == "input" && std::env::var("BRIDGE_APPLICATION").as_deref() != Ok("1") {
            for field in ["BRIDGE_COUNT", "BRIDGE_EXPECT"] {
                args.push(format!(
                    "--session-app-arg=terminal={}",
                    std::env::var(field)?
                ));
            }
        }
    }
    if launching {
        args.push("--session-app=launchproof=/launch-proof".into());
    }
    let actions: Vec<String> = serde_json::from_str(&std::env::var("SOPHIA_TRIAL_ACTIONS")?)?;
    require(
        actions.is_empty() == (driving || frames || bridge == "inspect")
            && actions.len() <= 8
            && actions.iter().all(|a| {
                (1..=128).contains(&a.len())
                    && a.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            }),
        "invalid trial action list",
    )?;
    let pair = std::env::var("SOPHIA_TRIAL_TWO_AGENTS").as_deref() == Ok("1");
    let mut scope = actions;
    if pair {
        require(
            std::env::var("SOPHIA_TRIAL_RESTART")? == "1"
                && bridge.is_empty()
                && !driving
                && !frames
                && !native
                && scope.len() == 2
                && scope[0] != scope[1]
                && ["ssh-relay", "command-peer", "observe-peer"]
                    .iter()
                    .all(|p| !std::path::Path::new("/build").join(p).exists()),
            "expected two distinct actions and a local restart",
        )?;
    } else {
        scope.sort();
        scope.dedup();
    }
    // A handoff can queue the stop, second launch and first challenge together.
    let (events, rx) = sync_channel(if choose {
        4
    } else if pair || interactive || hold.is_some() {
        3
    } else {
        1
    });
    let (tx, replies) = sync_channel(1);
    let (completed, stopped) = sync_channel(1);
    let result_channel = (!bridge.is_empty())
        .then(|| handoff.console.try_clone())
        .transpose()?;
    let followup = std::env::var("BRIDGE_CAPTURE").as_deref() == Ok("1");
    require(
        !(followup || choose)
            || (bridge == "input"
                && !native
                && !frames
                && std::env::var("BRIDGE_APPLICATION").as_deref() == Ok("1")),
        "invalid capture followup",
    )?;
    // Keep the verifier through the grant. Start and reap it outside the owner loop.
    let (_verifier, remote_pam) = (frames && relay)
        .then(locked::verifier)
        .transpose()?
        .unzip();
    let holding = hold.is_some();
    let trial = Trial {
        hold,
        clients: choose.then(|| choice::Clients::new(state)),
        followup: None,
        capture_target: None,
        single_surface: matches!(bridge.as_str(), "capture" | "frames" | "scroll")
            && std::env::var("BRIDGE_APPLICATION").as_deref() == Ok("1"),
        bridge,
        renewals: grants - 1,
        console: handoff.console.try_clone()?,
        handoff: Some(handoff),
        enrolled: resumed,
        indicator: None,
        events,
        completed,
        replies,
        agent: None,
        writer: None,
        scope,
        expires_unix: std::env::var("TRIAL_EXPIRES")?.parse()?,
        wake: None,
        phase: Phase::Waiting,
        windows: None,
        window_access,
        edit,
        desktop,
        ingress: None,
        reader: None,
        remote_pam,
        locked: None,
        application: None,
        native,
        stop_during,
        display_change,
        change_request: Default::default(),
    };
    let worker = std::thread::Builder::new()
        .name("operator-trial".into())
        .spawn(move || {
            if pair {
                operate(&rx, &tx, resumed, None, resumed, false).map_err(|e| e.to_string())?;
            }
            if holding {
                let console = result_channel.as_ref().ok_or("no console")?;
                return hold::serve(&rx, &tx, console).map_err(|e| e.to_string());
            }
            if choose {
                return choice::serve(
                    &rx,
                    &tx,
                    result_channel.as_ref().ok_or("no console")?,
                    grants,
                    followup,
                )
                .map_err(|e| e.to_string());
            }
            if followup {
                let console = result_channel
                    .as_ref()
                    .ok_or("no console")?
                    .try_clone()
                    .map_err(|e| e.to_string())?;
                operate(&rx, &tx, false, Some(console), false, false).map_err(|e| e.to_string())?;
                tx.send(Reply::InputClosed).map_err(|e| e.to_string())?;
            }
            let result = operate(&rx, &tx, resumed, result_channel, false, interactive);
            if interactive {
                std::fs::write("/tmp/end-focus", []).map_err(|e| e.to_string())?;
            }
            result.map_err(|e| e.to_string())
        })?;
    let mut stage = crate::diagnostics::SessionRunStage::Startup;
    let result = run_session(
        &args,
        &mut stage,
        SessionEntry::Local(Some(Box::new(trial))),
        || {
            // Only the normal CLI handles the metadata broker entry.
            LiveMetadataBroker::start_executable(std::path::Path::new("/build/sophia"))
        },
    );
    let outcome = worker.join().map_err(|_| "operator worker failed")?;
    result?;
    let end = stopped.try_recv();
    // After a clean Session shutdown the custodian must retain attempts even on refusal.
    // The console still rejects the operation and never returns a result.
    if enrolled_client && matches!(end, Ok(End::Refused)) {
        return Ok(());
    }
    outcome?;
    require(
        matches!(end, Ok(End::Completed)),
        "host did not confirm stop",
    )?;
    if driving || frames {
        return Ok(());
    }
    require(
        std::path::Path::new("/tmp/workload-done").is_file(),
        "workload did not finish",
    )?;
    eprint!("{}", std::fs::read_to_string("/tmp/witness")?);
    Ok(())
}
