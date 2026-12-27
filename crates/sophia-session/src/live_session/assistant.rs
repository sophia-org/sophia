//! Startup entry for a protected launcher. Ordinary login never calls this.
use super::demo_window::{DemoDesktop, DemoWindow};
use super::*;
use crate::diagnostics::assistant::{Recorder, Stage, record_login};
use crate::launch_authentication::{LaunchCoordinator, LaunchPolicy, WorkerAuthority};
use crate::namespace_launch::native_windows::NativeWindows;
use crate::operator::{
    AssistantProgram, AuthenticatedSeat, Desktop, EnrollmentSource, Indicator, OwnerEvent,
    RequestKey, SessionHandoff, WindowGrant,
};
use crate::session_lock::SessionLockState;
use sophia_backend_live::PresentedSessionNotice;
use sophia_protocol::{ClientAuthenticationMethod, ControlCatalog};
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionDomainSpec,
    inspection::OperatorInspectionSource,
};
use std::{io, num::NonZeroU64, os::unix::net::UnixStream};

type ResultBox<T> = Result<T, Box<dyn std::error::Error>>;

/// Only a trusted startup process may supply the handoff and launch arguments.
/// No host listener, operator command or environment switch can enter here.
pub fn run_assistant_session(args: &[String], handoff: SessionHandoff) -> ResultBox<()> {
    let (request_key, args) = match args {
        [key, rest @ ..] if key == "--assistant-scroll-lock" => {
            (Some(RequestKey::ScrollLock), rest)
        }
        [key, status, ..] if key == "--assistant-f9" && status == "--assistant-status" => {
            (Some(RequestKey::F9), &args[1..])
        }
        _ => (None, args),
    };
    let run = |args: &[String], status| {
        let mut stage = crate::diagnostics::SessionRunStage::Startup;
        let host = PersonalHost {
            request_key,
            status,
            handoff: Some(handoff),
            agent: None,
        };
        run_session(
            args,
            &mut stage,
            SessionEntry::Local(Some(Box::new(host))),
            LiveMetadataBroker::start,
        )
    };
    if let [flag, rest @ ..] = args
        && flag == "--assistant-status"
    {
        let root = format!("/run/user/{}", rustix::process::getuid().as_raw());
        record_login(std::path::Path::new(&root), |status| {
            run(rest, Some(status))
        })?
    } else {
        run(args, None)
    }
}

struct PersonalHost {
    request_key: Option<RequestKey>,
    status: Option<Recorder>,
    handoff: Option<SessionHandoff>,
    agent: Option<Agent>,
}

impl OperatorHost for PersonalHost {
    fn validate(&self, c: &PersistentXtermSessionConfig) -> ResultBox<()> {
        if !c.native_scanout
            || (c.input_seat.is_none() && c.input_devices.is_empty())
            || c.factotum.is_none()
            || c.admit_xtest
            || c.control_access == sophia_config::DesktopControlAccess::HostAdmin
            || c.inspection_access == sophia_config::DesktopInspectionAccess::HostAdmin
        {
            return Err("personal review requires protected native startup".into());
        }
        Ok(())
    }

    fn connect(
        &mut self,
        launches: &mut LaunchCoordinator,
        namespace: sophia_protocol::NamespaceId,
        registry: &Arc<Mutex<NamespaceRegistry>>,
        wake: sophia_wake::Notifier,
        bubblewrap: &std::path::Path,
    ) -> ResultBox<AuthenticatedSeat> {
        let (mut seat, mut agent) = Agent::connect(
            self.handoff.take().ok_or("missing private handoff")?,
            launches,
            namespace.raw(),
            wake,
            bubblewrap,
        )?;
        if let Some(key) = self.request_key {
            seat.set_request_key(key)?;
        }
        if let Some(status) = self.status.take() {
            seat.record_assistant(status)?;
        }
        if let Some(steps) = agent.program.demo() {
            let driver = registry
                .lock()
                .map_err(|_| "Sophia namespace registry lock was poisoned")?
                .admit(namespace, ClientAuthenticationMethod::PeerCredentials)?;
            let seat = SeatId::from_raw(SESSION_SEAT_RAW);
            agent.demo = Some(DemoWindow::new(seat, driver, steps.recipe)?);
        }
        self.agent = Some(agent);
        Ok(seat)
    }

    fn unavailable(&mut self) {
        if let Some(agent) = &mut self.agent {
            agent.indicator = None;
            agent.approved = None;
            // Never save an instruction for unlock or the return of a head.
            if agent.program.next_instruction().is_err() {
                agent.disable();
            }
        }
    }

    fn demo_turn(
        &mut self,
        seat: &mut AuthenticatedSeat,
        windows: &NativeWindows,
        desktop: Option<&DemoDesktop<'_>>,
        input: &FrontendInput,
    ) {
        if let Some(agent) = &mut self.agent {
            agent.demo_turn(seat, windows, desktop, input);
        }
    }

    fn service(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        public: &LivePublicPolicyState,
        shown: Option<PresentedSessionNotice<'_>>,
    ) {
        let Some(agent) = &mut self.agent else { return };
        let inspection = public
            .inspection
            .as_ref()
            .and_then(|i| i.service.operator_source());
        if agent.turn(seat, lock, catalog, shown, inspection).is_err() {
            seat.interrupt();
            agent.disable();
            seat.assistant_unavailable();
        }
    }
}

pub(super) struct Agent {
    pub(super) program: AssistantProgram,
    pub(super) supervisor: ProcessSupervisor,
    worker: WorkerAuthority,
    wire: UnixStream,
    indicator: Option<Box<Indicator>>,
    pub(super) demo: Option<DemoWindow>,
    /// Until the owner loop opens it, in the same turn.
    approved: Option<WindowGrant>,
    wake: sophia_wake::Notifier,
    disabled: bool,
}

impl Agent {
    pub(super) fn connect(
        mut handoff: SessionHandoff,
        launches: &mut LaunchCoordinator,
        namespace: u64,
        wake: sophia_wake::Notifier,
        bubblewrap: &std::path::Path,
    ) -> ResultBox<(AuthenticatedSeat, Self)> {
        let program = handoff.take_program()?;
        let EnrollmentSource::Launch {
            principal,
            namespace: expected,
            audience,
        } = program.registration.source
        else {
            return Err("missing launch registration".into());
        };
        if expected != namespace {
            return Err("assistant namespace mismatch".into());
        }
        let mut seat = handoff.open(Desktop::Personal, launches)?;
        program.check_seat(&mut seat)?;
        let role = ProtectionDomainRole::NamespaceClient;
        let policy = LaunchPolicy {
            principal,
            namespace,
            audience,
            role,
        };
        let domain = ProtectionDomainSpec::bubblewrap([role])?
            .bubblewrap_path(bubblewrap)
            .inherited_fds([])?;
        let spec = ProcessLaunchSpec::new(&program.registration.program);
        let (_, supervisor, worker, wire, _) = operator_launch::launch(
            launches,
            policy,
            domain,
            spec,
            false,
            "/run/sophia-assistant",
        )?;
        wire.set_nonblocking(true)?;
        Ok((
            seat,
            Self {
                program,
                supervisor,
                worker,
                wire,
                indicator: None,
                demo: None,
                approved: None,
                wake,
                disabled: false,
            },
        ))
    }

    fn disable(&mut self) {
        self.disabled = true;
        self.indicator = None;
        self.approved = None;
        let _ = self.wire.shutdown(std::net::Shutdown::Both);
    }

    /// The approved steps, up to the end of the approval.
    pub(super) fn demo_turn(
        &mut self,
        seat: &mut AuthenticatedSeat,
        windows: &NativeWindows,
        desktop: Option<&DemoDesktop<'_>>,
        input: &impl RoutedInputIngress,
    ) {
        let Some(demo) = &mut self.demo else { return };
        let grant = self.approved.take();
        let active = grant.is_some() || demo.running.is_some();
        if let Some(grant) = grant {
            // Without its stream the agent can do nothing, and the notice goes.
            let _ = demo
                .open(grant, windows)
                .and_then(|stream| operator_launch::send_stream(&self.wire, b'I', stream));
        }
        if !demo.turn(windows, desktop, input) && active {
            self.indicator = None;
            seat.interrupt();
        }
    }

    pub(super) fn turn(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        shown: Option<PresentedSessionNotice<'_>>,
        inspection: Option<OperatorInspectionSource>,
    ) -> io::Result<()> {
        if self.disabled {
            if seat.button_pending() {
                seat.assistant_unavailable();
            }
            return Ok(());
        }
        if self.supervisor.poll().map_err(io::Error::other)?.is_some() {
            seat.report_assistant(Stage::client_exit(self.supervisor.exit_status()));
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        if !seat.needs_notice() {
            self.indicator = None;
        }
        if !seat.admission_pending() && self.indicator.is_none() {
            let generation = inspection
                .as_ref()
                .and_then(|i| NonZeroU64::new(i.generation()));
            return self.program.start_request(
                seat,
                &self.worker,
                &self.wire,
                lock,
                catalog,
                generation,
                &mut || self.demo.as_mut()?.offer(),
            );
        }
        // An overlapping instruction must not outlive the current grant.
        let _ = self.program.next_instruction()?;
        if self.indicator.is_some() {
            return Ok(());
        }
        if let Some(OwnerEvent::Granted(indicator, streams)) =
            seat.admission_turn(lock, catalog, shown, inspection, None, |_| {
                Err(io::ErrorKind::PermissionDenied.into())
            })?
        {
            if streams.input.is_some() != self.demo.is_some() || streams.desktop.is_some() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            self.approved = streams.input;
            self.indicator = Some(indicator);
            seat.set_owner_wake(self.wake.clone());
            for (tag, stream) in [(b'C', streams.commands), (b'V', streams.inspection)] {
                if let Some(stream) = stream {
                    operator_launch::send_stream(&self.wire, tag, stream)?;
                }
            }
        }
        Ok(())
    }
}
