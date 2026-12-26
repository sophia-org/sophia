//! Trusted direct Session proof with one private launch and one endpoint.
use crate::launch_authentication::{LaunchCoordinator, LaunchPolicy, Phase, Registration};
use rustix::event::{PollFd, PollFlags};
use sophia_9p::{Limits, unix::Server};
use sophia_factotum::launch::Audiences;
use sophia_protocol::{
    NamespaceCapabilities, NamespaceId, NamespaceProfile,
    namespace_view::{EndpointProtocol, ServiceReference},
};
use sophia_runtime::{
    EndpointGrantPolicy, NamespaceRegistry, ProcessSupervisor, ProtectionDomainRole,
    authenticated_files::AuthenticatedFiles,
};
use std::{
    io,
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
mod app;
mod child;
mod controls;
mod factotum;
mod files;
mod frames;
mod stream;
mod wire;

use wire::{TIMEOUT, TREE, USER, error, require};

const AUDIENCE: u64 = 1;
const PRINCIPAL: u64 = 1;
type Role = Server<AuthenticatedFiles<files::Status>>;

fn limits() -> Limits {
    Limits::new(16384, 8192, 32, 64, 32768, 8).expect("fixed diagnostic limits")
}

struct Endpoint(String);
impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(format!("{}/app", self.0));
        let _ = std::fs::remove_file(format!("{}/role", self.0));
        let _ = std::fs::remove_dir(&self.0);
    }
}
impl Endpoint {
    fn new() -> io::Result<Self> {
        let path = format!("/tmp/sophia-session-{}", std::process::id());
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

struct Session {
    role: Role,
    launches: LaunchCoordinator,
    end: Instant,
    frames: Option<frames::Frames>,
}
impl Session {
    fn turn(&mut self) -> io::Result<()> {
        if Instant::now() >= self.end {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.role.turn(Some(Duration::ZERO))?;
        self.launches.poll(Instant::now()).map_err(error)
    }

    fn wait(&self, child: Option<&ProcessSupervisor>) -> io::Result<()> {
        let mut fds = self.role.poll_fds();
        let waits = self.launches.subscribe_relays(fds.len(), |fd| fds.push(fd));
        if let Some(process) = child {
            fds.push(PollFd::new(process.exit_event(), PollFlags::IN));
        }
        let until = self
            .launches
            .relay_deadline()
            .map_or(self.end, |d| d.min(self.end));
        sophia_wake::wait(&mut fds, Some(until))?;
        require(
            !fds.iter().any(|fd| fd.revents().contains(PollFlags::NVAL)),
            "invalid wait descriptor",
        )?;
        for wait in waits {
            wait.observe(&fds);
        }
        Ok(())
    }

    fn activate(
        &mut self,
        registration: Registration,
        process: &mut ProcessSupervisor,
    ) -> io::Result<()> {
        self.launches
            .pin_diagnostic(registration, process, Instant::now())
            .map_err(error)?;
        loop {
            self.turn()?;
            if self
                .launches
                .activate(registration, process, Instant::now())
                .map_err(error)?
            {
                return Ok(());
            }
            self.wait(Some(process))?;
        }
    }
}

fn grant(namespace: NamespaceId, registration: Registration) -> EndpointGrantPolicy {
    EndpointGrantPolicy {
        namespace,
        principal: PRINCIPAL,
        launch_generation: registration.launch_generation(),
        audience: AUDIENCE,
        service: ServiceReference {
            identity: 1,
            generation: 1,
            protocol: EndpointProtocol::NineP2000L,
            interface: "headless".into(),
            version: 1,
        },
    }
}

fn launch(mode: &str) -> io::Result<()> {
    launch_with_input(mode, None)
}

fn launch_with_input(mode: &str, keys: Option<&str>) -> io::Result<()> {
    let start = Instant::now();
    let (mode, raw) = match mode {
        "frames-bgra" => ("frames", true),
        "app-bgra" => ("app", true),
        mode => (mode, false),
    };
    let input = if mode == "app" {
        Some(app::Input::new(keys.unwrap_or(app::DEFAULT))?)
    } else {
        None
    };
    let plan = stream::Plan::parse(mode)?;
    let role = Server::new(
        AuthenticatedFiles::pending(files::Status::default()),
        limits(),
    )?;
    let mut agent = factotum::Factotum::start(role.wake())?;
    let mut registry = NamespaceRegistry::new(1).map_err(error)?;
    let ns = registry
        .create_namespace(NamespaceProfile::ClassicShared, NamespaceCapabilities::NONE)
        .id;
    let registry = Arc::new(Mutex::new(registry));
    let launches = LaunchCoordinator::new(agent.service.clone(), registry.clone());
    require(launches.uses_namespaces(&registry), "registry")?;
    let mut session = Session {
        role,
        launches,
        end: start + TIMEOUT,
        frames: (mode == "frames" || plan.is_some() || input.is_some())
            .then(|| frames::Frames::new(plan, input.as_ref())),
    };
    if session.frames.is_some() {
        let status = session.role.export_mut().files_mut();
        status.approved_frames = Some(0);
        status.plan = plan;
        status.input = input;
    }
    loop {
        session.turn()?;
        if session.launches.ready() {
            break;
        }
        session.wait(None)?;
    }
    let policy = LaunchPolicy {
        principal: PRINCIPAL,
        namespace: ns.raw(),
        audience: AUDIENCE,
        role: ProtectionDomainRole::NamespaceClient,
    };
    let owner = session
        .launches
        .reserve_owned(
            policy,
            Audiences::new(&[AUDIENCE]).map_err(error)?,
            Instant::now(),
        )
        .map_err(error)?;
    let registration = owner.registration();
    loop {
        session.turn()?;
        if session.launches.phase(registration) == Some(Phase::Ready) {
            break;
        }
        session.wait(None)?;
    }
    let channel = session
        .launches
        .take_channel(registration, Instant::now())
        .map_err(error)?;
    let endpoint = Endpoint::new()?;
    let companion = (mode == "app").then(|| app::stage(&endpoint)).transpose()?;
    let path = format!("{}/role", endpoint.0);
    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(true)?;
    let mut child = ProcessSupervisor::spawn_diagnostic(channel, &path, mode, companion)?;
    session.activate(registration, &mut child)?;
    let active = Instant::now();
    let worker = session
        .launches
        .worker_authority(registration, &mut child, active)
        .map_err(error)?;
    if mode == "controls" {
        controls::mismatches(
            &mut session,
            &registry,
            ns,
            registration,
            &mut child,
            &worker,
        )?;
    }
    let grant = registry
        .lock()
        .map_err(error)?
        .own_endpoint_grant(grant(ns, registration))
        .map_err(error)?;
    let lease = grant.lease();
    let factory = session
        .launches
        .endpoint()
        .bind_grant(
            worker,
            lease.clone(),
            lease.endpoint(),
            USER.to_vec(),
            TREE.to_vec(),
        )
        .map_err(error)?;
    let mut ready = [
        PollFd::new(&listener, PollFlags::IN),
        PollFd::new(child.exit_event(), PollFlags::IN),
    ];
    sophia_wake::wait(&mut ready, Some(session.end))?;
    let (wire, _) = listener.accept()?;
    drop(listener);
    drop(endpoint);
    let id = factory
        .adopt_darwin(&mut session.role, wire)
        .map_err(error)?;
    if mode == "wrong-channel" {
        controls::wrong_channel(&mut session, &mut child, registration)?;
        return agent.stop();
    }
    let first = verify(&mut session, &child, id, ns, registration)?;
    let verified = Instant::now();
    retire(
        &mut session,
        &mut child,
        id,
        mode,
        registration,
        grant,
        &agent,
    )?;
    agent.stop()?;
    if let Some(frames) = session.frames {
        return frames.finish(raw);
    }
    crate::report(format_args!(
        r#"{{"case":"{mode}","startup_us":{},"auth_us":{},"reauth_and_reads_us":{},"shutdown_us":{},"reads":2,"reset_denied":true,"revoked":true,"reaped":true}}"#,
        active.duration_since(start).as_micros(),
        first.duration_since(active).as_micros(),
        verified.duration_since(first).as_micros(),
        verified.elapsed().as_micros()
    ))?;
    Ok(())
}

// Sample the side channel after processing Tversion and before reattachment.
// A retained namespace lease alone cannot authorize a file operation.
fn verify(
    session: &mut Session,
    child: &ProcessSupervisor,
    id: sophia_9p::ConnectionId,
    ns: NamespaceId,
    reg: Registration,
) -> io::Result<Instant> {
    let mut reset = false;
    let mut identity = None;
    let mut first = None;
    loop {
        session.turn()?;
        let export = session.role.export_mut();
        export.poll(Instant::now()).map_err(error)?;
        if export.files().reads == 1
            && export.files().resets > export.files().initial_resets
            && !reset
        {
            require(
                export.check_side_channel(id, Instant::now()).is_err(),
                "stale verdict after Tversion",
            )?;
            if let Some(frames) = &mut session.frames {
                frames.discard(child, export, id, 2)?;
            }
            reset = true;
        }
        if export.admitted() && (!reset || export.files().reads == 2) {
            let current = export
                .check_side_channel(id, Instant::now())
                .map_err(error)?;
            if let Some(original) = identity {
                require(current == original, "identity changed")?;
            } else {
                require(
                    current.namespace.id == ns
                        && current.auth_provenance.method
                            == sophia_protocol::ClientAuthenticationMethod::FactotumLaunch {
                                principal: PRINCIPAL,
                                launch_generation: reg.launch_generation(),
                            },
                    "unexpected Session identity",
                )?;
                identity = Some(current);
                first = Some(Instant::now());
            }
        }
        if export.files().frame_wait {
            let frames = session.frames.as_mut().ok_or(io::ErrorKind::InvalidData)?;
            frames.accept(child, export, id)?;
            session.role.flush()?;
            if frames.stream.is_some() {
                // Extend only on a completed authorized capture. The number of
                // possible extensions is bounded by the fixed stream length.
                session.end = Instant::now() + TIMEOUT;
                frames.after_flush()?;
            }
            continue;
        }
        if export.files().pending {
            if let Some(metrics) = session.frames.as_mut().and_then(|f| f.stream.as_mut()) {
                metrics.report = export.files().report;
                require(metrics.report.is_some(), "missing final report")?;
            }
            require(
                export.admitted() && identity.is_some() && reset,
                "missing renewed admission",
            )?;
            break;
        }
        require(session.role.connection_count() == 1, "premature disconnect")?;
        session.wait(Some(child))?;
    }
    require(
        reset && session.role.export().files().reads == 2,
        "reauthentication",
    )?;
    first.ok_or_else(|| io::Error::other("no admission"))
}

fn retire(
    session: &mut Session,
    child: &mut ProcessSupervisor,
    id: sophia_9p::ConnectionId,
    mode: &str,
    registration: Registration,
    grant: sophia_runtime::EndpointGrantOwner,
    agent: &factotum::Factotum,
) -> io::Result<()> {
    match mode {
        "idle" => {
            controls::idle(session, child)?;
            session
                .launches
                .revoke(registration, Instant::now())
                .map_err(error)?;
        }
        "loss" => {
            agent.disconnect()?;
            while agent.service.current().is_some() {
                session.wait(Some(child))?;
                session.turn()?;
            }
        }
        "grant" => drop(grant),
        "exit" => {
            session.role.export_mut().files_mut().release = true;
            session.role.flush()?;
            controls::wait_exit(child, session.end)?;
            require(
                session.launches.phase(registration) == Some(Phase::Active),
                "lost registration before exit check",
            )?;
        }
        _ => session
            .launches
            .revoke(registration, Instant::now())
            .map_err(error)?,
    }
    if let Some(frames) = &mut session.frames {
        frames.discard(child, session.role.export_mut(), id, 4)?;
    }
    if mode != "exit" {
        // A live read would now complete. Require the core to send an
        // explicit refusal on this same fid, even before closing the owner.
        session.role.export_mut().files_mut().release = true;
        session.role.flush()?;
    }
    let export = session.role.export_mut();
    require(
        export.check_side_channel(id, Instant::now()).is_err()
            && export.poll(Instant::now()).is_err(),
        "stale verdict after revoke",
    )?;
    if matches!(mode, "exit" | "grant") {
        session
            .launches
            .revoke(registration, Instant::now())
            .map_err(error)?;
    }
    session.role.retire_connection(id);
    loop {
        session.turn()?;
        let status = child.try_wait()?;
        if let Some(status) = status {
            require(status.success(), "child did not confirm revocation")?;
            if session.launches.phase(registration).is_none() {
                break;
            }
        }
        session.wait(if status.is_none() { Some(child) } else { None })?;
    }
    Ok(())
}

pub(super) fn run() -> io::Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match &args[..] {
        [child, path, mode] if child == "--child" => child::run(path, mode),
        [] => launch("revoke"),
        [arg] if arg == "--frames" => launch("frames"),
        [arg, option, n] if arg == "--app" && option == "--iterations" => {
            controls::repeat("app", n.parse().map_err(error)?)
        }
        [arg, keys @ ..] if matches!(arg.as_str(), "--app" | "--app-bgra") && keys.len() <= 1 => {
            launch_with_input(&arg[2..], keys.first().map(String::as_str))
        }
        [arg, seconds, options @ ..] if arg == "--stream" && options.len() <= 3 => {
            let mut mode = format!("stream-{}", seconds.parse::<usize>().map_err(error)?);
            for option in options {
                require(!option.contains(':'), "invalid stream option")?;
                mode.push(':');
                mode.push_str(option);
            }
            launch(&mode)
        }
        [arg] if arg == "--frames-bgra" => launch("frames-bgra"),
        [arg] if arg == "--check" => controls::run(),
        [arg, n] if arg == "--iterations" => controls::repeat("revoke", n.parse().map_err(error)?),
        [arg, option, n] if arg == "--frames" && option == "--iterations" => {
            controls::repeat("frames", n.parse().map_err(error)?)
        }
        _ => Err(io::ErrorKind::InvalidInput.into()),
    }
}
