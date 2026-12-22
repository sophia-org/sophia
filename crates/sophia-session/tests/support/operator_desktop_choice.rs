//! Independent inspection, input and screenshot grants on one bound application.
use super::*;
use sophia_protocol::inspection::{InspectionState, decode_inspection_snapshot};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Role {
    Inspect,
    Input,
    Capture,
}

struct Client {
    principal: Principal,
    agent: (WorkerAuthority, [u8; 32]),
    enrolled: bool,
}

pub(super) struct Clients {
    clients: Vec<Client>,
    current: Role,
    capture: bool,
}

impl Clients {
    pub(super) fn new() -> Self {
        Self {
            clients: Vec::new(),
            current: Role::Inspect,
            capture: false,
        }
    }

    pub(super) fn principal(&self) -> Principal {
        self.clients[self.current as usize].principal
    }

    pub(super) fn inspecting(&self) -> bool {
        self.current == Role::Inspect
    }

    fn add(
        &mut self,
        principal: u64,
        staged: writer::Staged,
        events: &SyncSender<Event>,
    ) -> TrialResult {
        self.clients.push(Client {
            principal: Principal::ConfinedAgent(
                NonZeroU64::new(principal).ok_or("invalid principal")?,
            ),
            agent: staged.agent,
            enrolled: false,
        });
        events.try_send(staged.event)?;
        Ok(())
    }
}

impl Trial {
    pub(super) fn launch_clients(
        &mut self,
        launches: &mut LaunchCoordinator,
        registry: &Arc<Mutex<NamespaceRegistry>>,
        bubblewrap: &std::path::Path,
        event: Event,
    ) -> TrialResult {
        let expires = self.expires_unix.to_string();
        let grants = (self.renewals + 1).to_string();
        let mut launch_peer = |principal, role, mode| {
            let spec = ProcessLaunchSpec::new("/build/operator-agent")
                .env("TRIAL_AGENT", role)
                .env("BRIDGE", mode)
                .env("BRIDGE_GRANTS", grants.clone())
                .env("ACTIONS", "[]")
                .env("TRIAL_EXPIRES", expires.clone())
                .env("RESUMED", "false");
            writer::Staged::launch(launches, registry, bubblewrap, principal, spec)
        };
        let capture = std::env::var("BRIDGE_CAPTURE").as_deref() == Ok("1");
        if let Some(clients) = &mut self.clients {
            clients.add(43, launch_peer(43, "preview", "inspect")?, &self.events)?;
            let driver = writer::Staged {
                agent: self.agent.take().ok_or("missing driver")?,
                event,
            };
            clients.add(42, driver, &self.events)?;
            if capture {
                clients.add(44, launch_peer(44, "after", "capture")?, &self.events)?;
            }
            return self.activate(Role::Inspect);
        }
        if capture {
            require(
                self.windows.as_ref().is_some_and(|w| w.single),
                "expected one X11 application",
            )?;
            self.followup = Some(launch_peer(43, "capture", "capture")?);
        }
        if !self.bridge.is_empty() {
            self.console
                .write_all(&self.agent.as_ref().ok_or("missing client")?.1)?;
        }
        self.events.try_send(event)?;
        Ok(())
    }

    fn activate(&mut self, role: Role) -> TrialResult {
        let clients = self.clients.as_mut().ok_or("no application clients")?;
        let client = clients
            .clients
            .get_mut(role as usize)
            .ok_or("role unavailable")?;
        clients.current = role;
        self.agent = Some(client.agent.clone());
        self.enrolled = client.enrolled;
        self.window_access = (role == Role::Input).then_some(WindowAccess::Input);
        self.single_capture = role == Role::Capture;
        self.desktop = self.single_capture.then_some(DesktopAccess::Capture);
        self.console.write_all(&client.agent.1)?;
        self.phase = Phase::Waiting;
        Ok(())
    }

    pub(super) fn advance(&mut self, seat: &AuthenticatedSeat) -> TrialResult {
        let reply = match self.replies.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(()),
            result => result?,
        };
        require(
            !seat.needs_notice() && console_connected(&self.console),
            "unsafe handoff",
        )?;
        let Some(clients) = &mut self.clients else {
            require(matches!(reply, Reply::InputClosed), "missing input stop")?;
            let next = self.followup.take().ok_or("missing capture agent")?;
            self.window_access = None;
            self.desktop = Some(DesktopAccess::Capture);
            self.single_capture = true;
            self.console.write_all(&next.agent.1)?;
            self.agent = Some(next.agent);
            self.enrolled = false;
            self.phase = Phase::Waiting;
            self.events.try_send(next.event)?;
            return Ok(());
        };
        clients.clients[clients.current as usize].enrolled = true;
        match reply {
            Reply::Choice(records, capture) if clients.inspecting() => {
                self.windows
                    .as_mut()
                    .ok_or("lost driver")?
                    .approve(records)?;
                clients.capture = capture;
                self.activate(Role::Input)
            }
            Reply::InputClosed if clients.current == Role::Input && clients.capture => {
                self.activate(Role::Capture)
            }
            Reply::Inspect
                if !clients.inspecting()
                    && self.renewals > 0
                    && clients.capture == (clients.current == Role::Capture) =>
            {
                self.renewals -= 1;
                self.activate(Role::Inspect)
            }
            Reply::Finished => {
                self.windows.take();
                self.phase = Phase::Stopped;
                self.completed.try_send(())?;
                Ok(())
            }
            _ => Err("unexpected application handoff".into()),
        }
    }
}

pub(super) fn check_snapshot(data: &[u8], target: sophia_protocol::SurfaceId) -> TrialResult {
    let target = crate::live_session::inspection_surface_id(target);
    let view = decode_inspection_snapshot(data)
        .map_err(|_| "invalid inspection")?
        .snapshot;
    require(
        view.state == InspectionState::Ready
            && matches!(view.outputs.as_slice(), [o] if o.focus == Some(target))
            && matches!(view.surfaces.as_slice(), [s] if s.id == target),
        "inspection differs from the bound surface",
    )?;
    Ok(())
}

// This private pair keeps the approval channel quiet while the caller thinks.
fn decision(console: &UnixStream) -> TrialResult<UnixStream> {
    let (caller, choice) = UnixStream::pair()?;
    choice.set_read_timeout(Some(Duration::from_secs(8)))?;
    send_stream(console, b'Q', caller)?;
    Ok(choice)
}

pub(super) fn serve(
    rx: &Receiver<Event>,
    tx: &SyncSender<Reply>,
    console: &UnixStream,
    grants: u8,
    may_capture: bool,
) -> TrialResult {
    let next = || rx.recv_timeout(Duration::from_secs(8));
    let mut peers = Vec::new();
    for _ in 0..2 + usize::from(may_capture) {
        let Event::Launched(process, wire, launch) = next()? else {
            return Err("missing application client".into());
        };
        peers.push((process, wire, launch));
    }
    let mut run = |role: Role| -> TrialResult {
        let (_, wire, launch) = &mut peers[role as usize];
        loop {
            let Event::Challenge(ch) = next()? else {
                return Err("missing application challenge".into());
            };
            let enroll = ch.statement.purpose == Purpose::Enroll;
            wire.write_all(&[if enroll { 1 } else { 2 }])?;
            wire.write_all(&ch.statement.attempt.to_le_bytes())?;
            answer(wire, Some(*launch), &ch, tx)?;
            if !enroll {
                break;
            }
        }
        let event = next()?;
        let target = match (&event, role) {
            (Event::Preview(_, target), Role::Inspect) => Some(*target),
            (Event::Window(_, Some(_)), Role::Input) | (Event::Desktop(_), Role::Capture) => None,
            _ => return Err("wrong application stream".into()),
        };
        deliver(wire, event)?;
        complete(wire, rx, tx, Some(console), false, target)?;
        // The peer checks EOF on its old 9P stream before asking for another proof.
        require(read::<1>(wire)? == [3], "application stream not retired")?;
        eprintln!("operator_trial stop=pass");
        Ok(())
    };
    for cycle in 0..grants {
        if cycle > 0 {
            match read::<1>(&mut decision(console)?)? {
                [0] => break,
                [1] => tx.send(Reply::Inspect)?,
                _ => return Err("invalid inspection choice".into()),
            }
        }
        run(Role::Inspect)?;
        let mut choice = decision(console)?;
        let [count, capture] = read(&mut choice)?;
        require(
            count <= 16 && capture <= u8::from(may_capture && count != 0),
            "invalid input choice",
        )?;
        if count == 0 {
            break;
        }
        let mut records = vec![0; usize::from(count) * 16];
        choice.read_exact(&mut records)?;
        tx.send(Reply::Choice(records, capture == 1))?;
        run(Role::Input)?;
        if capture == 1 {
            tx.send(Reply::InputClosed)?;
            run(Role::Capture)?;
        }
    }
    for (process, mut wire, _) in peers {
        wire.write_all(&[0])?;
        wait_success(*process)?;
    }
    tx.send(Reply::Finished)?;
    Ok(())
}
