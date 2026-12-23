//! Startup entry for a protected launcher. Ordinary login never calls this.
use super::*;
use crate::diagnostics::assistant::{Recorder, Stage, record_login};
use crate::launch_authentication::{LaunchCoordinator, LaunchPolicy, WorkerAuthority};
use crate::operator::{
    AssistantProgram, AuthenticatedSeat, Desktop, EnrollmentSource, Indicator, OwnerEvent,
    RequestKey, SessionHandoff,
};
use crate::session_lock::SessionLockState;
use sophia_backend_live::PresentedSessionNotice;
use sophia_protocol::ControlCatalog;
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
        _registry: &Arc<Mutex<NamespaceRegistry>>,
        wake: sophia_wake::Notifier,
        bubblewrap: &std::path::Path,
    ) -> ResultBox<AuthenticatedSeat> {
        let (mut seat, agent) = Agent::connect(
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
        self.agent = Some(agent);
        Ok(seat)
    }

    fn unavailable(&mut self) {
        if let Some(agent) = &mut self.agent {
            agent.indicator = None;
            // Never save an instruction for unlock or the return of a head.
            if agent.program.next_instruction().is_err() {
                agent.disable();
            }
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
    program: AssistantProgram,
    pub(super) supervisor: ProcessSupervisor,
    worker: WorkerAuthority,
    wire: UnixStream,
    indicator: Option<Box<Indicator>>,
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
                wake,
                disabled: false,
            },
        ))
    }

    fn disable(&mut self) {
        self.disabled = true;
        self.indicator = None;
        let _ = self.wire.shutdown(std::net::Shutdown::Both);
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
            if streams.input.is_some() || streams.desktop.is_some() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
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
