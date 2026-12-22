//! Inspect the bound X11 window, retire that client, then accept one choice.
use super::*;
use sophia_protocol::inspection::{InspectionState, decode_inspection_snapshot};

pub(super) const CAPTURE_AFTER_INSPECTION: Principal =
    Principal::ConfinedAgent(NonZeroU64::new(44).unwrap());

impl Trial {
    pub(super) fn launch_clients(
        &mut self,
        launches: &mut LaunchCoordinator,
        registry: &Arc<Mutex<NamespaceRegistry>>,
        bubblewrap: &std::path::Path,
        mut event: Event,
    ) -> TrialResult {
        let expires = self.expires_unix.to_string();
        let mut launch_peer = |principal, role, mode| {
            let spec = ProcessLaunchSpec::new("/build/operator-agent")
                .env("TRIAL_AGENT", role)
                .env("BRIDGE", mode)
                .env("ACTIONS", "[]")
                .env("TRIAL_EXPIRES", expires.clone())
                .env("RESUMED", "false");
            writer::Staged::launch(launches, registry, bubblewrap, principal, spec)
        };
        if self.choose {
            let inspector = launch_peer(43, "preview", "inspect")?;
            self.pending_driver = Some(writer::Staged {
                agent: self
                    .agent
                    .replace(inspector.agent)
                    .ok_or("missing driver")?,
                event,
            });
            self.window_access = None;
            event = inspector.event;
        }
        if std::env::var("BRIDGE_CAPTURE").as_deref() == Ok("1") {
            require(
                self.windows.as_ref().is_some_and(|w| w.single),
                "expected one X11 application",
            )?;
            self.followup = Some(if self.choose {
                launch_peer(44, "after", "capture")?
            } else {
                launch_peer(43, "capture", "capture")?
            });
        }
        if !self.bridge.is_empty() {
            // Only the supervised launch supplies the key to the independent console.
            self.console
                .write_all(&self.agent.as_ref().ok_or("missing client")?.1)?;
        }
        self.events.try_send(event)?;
        Ok(())
    }

    pub(super) fn advance(&mut self, seat: &AuthenticatedSeat) -> TrialResult {
        let next = match self.replies.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(()),
            Ok(Reply::Choice(records, capture)) if self.pending_driver.is_some() => {
                if records.is_empty() {
                    self.phase = Phase::Stopped;
                    self.completed.try_send(())?;
                    return Ok(());
                }
                if !capture {
                    self.followup.take();
                }
                self.windows
                    .as_mut()
                    .ok_or("lost driver")?
                    .approve(records)?;
                self.window_access = Some(WindowAccess::Input);
                self.pending_driver.take().ok_or("missing driver")?
            }
            Ok(Reply::InputClosed) if self.pending_driver.is_none() => {
                self.window_access = None;
                self.desktop = Some(DesktopAccess::Capture);
                self.single_capture = true;
                self.followup.take().ok_or("missing capture agent")?
            }
            _ => return Err("client did not retire".into()),
        };
        require(
            !seat.needs_notice() && console_connected(&self.console),
            "unsafe handoff",
        )?;
        self.console.write_all(&next.agent.1)?;
        self.agent = Some(next.agent);
        self.enrolled = false;
        self.phase = Phase::Waiting;
        self.events.try_send(next.event)?;
        Ok(())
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

// This socket carries one bounded decision after inspection closes. The
// approval channel stays quiet and the owner keeps checking the window.
pub(super) fn choose(
    console: &UnixStream,
    tx: &SyncSender<Reply>,
    may_capture: bool,
) -> TrialResult<Option<bool>> {
    let (caller, mut choice) = UnixStream::pair()?;
    choice.set_read_timeout(Some(Duration::from_secs(8)))?;
    send_stream(console, b'Q', caller)?;
    let [count, capture] = read(&mut choice)?;
    require(
        count <= 16 && capture <= u8::from(may_capture && count != 0),
        "invalid input choice",
    )?;
    let mut records = vec![0; usize::from(count) * 16];
    choice.read_exact(&mut records)?;
    tx.send(Reply::Choice(records, capture == 1))?;
    Ok((count != 0).then_some(capture == 1))
}
