//! One confined application and one supervised driver in the disposable trial.
use super::*;
use sophia_9p_authority::driver::{Decision, DriverService, Grant, Outcome, Presented, Target};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_protocol::{AuthorityRoutedInputOrigin, ClientAuthenticationMethod};
use sophia_runtime::AdmissionLease;
use sophia_x_authority::XWindowIngress;

use crate::live_session::operator_clipboard_policy as policy;

#[path = "operator_desktop_hold.rs"]
pub(super) mod hold;

pub(super) fn capabilities(right: &str, app: bool) -> NamespaceCapabilities {
    let cap = sophia_protocol::PortalTransferKind::Clipboard.capability();
    match (right, app) {
        ("copy", true) | ("paste", false) => NamespaceCapabilities::NONE.with_publish(cap),
        ("copy", false) | ("paste", true) => NamespaceCapabilities::NONE.with_request(cap),
        _ => NamespaceCapabilities::NONE,
    }
}

pub(super) fn right_name(access: Option<WindowAccess>) -> &'static str {
    match access {
        Some(WindowAccess::CopyFromWindow) => "copy",
        Some(WindowAccess::PasteToWindow) => "paste",
        Some(WindowAccess::ReadToggle) => "read",
        Some(WindowAccess::ActivateToggle) => "activate",
        _ => "",
    }
}

pub(super) struct Windows {
    driver: AdmissionLease,
    pub(super) service: DriverService,
    ingress: Option<XWindowIngress>,
    bound: Option<(WindowInput, Target)>,
    grant: Option<Grant>,
    toggle: Option<Toggle>,
    pub(super) portal: Option<sophia_portal::execution_fence::PortalExecutionFence>,
    pending_clipboard: Option<WindowGrant>,
    clipboard: Option<Clipboard>,
    right: &'static str,
    frame: Option<LivePresentedInputProjection>,
    first: Option<Target>,
    pub(super) single: bool,
    stop_after: Option<usize>,
    held: bool,
    edit: bool,
    approved: Option<Vec<u8>>,
    journal_start: usize,
    pub(super) revoked: bool,
    pub(super) native: Option<native::Application>,
}

impl Windows {
    pub(super) fn new(
        registry: &Arc<Mutex<NamespaceRegistry>>,
        namespace: sophia_protocol::NamespaceId,
        authentication: ClientAuthenticationMethod,
        stop_during: &str,
        native_launch: Option<&mut LaunchCoordinator>,
        right: &'static str,
        edit: bool,
    ) -> TrialResult<Self> {
        let driver = registry
            .lock()
            .map_err(|_| "poisoned registry")?
            .prepare_admission(namespace, authentication)?
            .publish_lease();
        let service = DriverService::new(
            SeatId::from_raw(SESSION_SEAT_RAW),
            DeviceId::from_raw(SESSION_XTEST_DEVICE_RAW),
            driver.context().auth_provenance.session_generation,
            1,
            Duration::from_secs(2),
        )?;
        let input = std::env::var("SOPHIA_BRIDGE").as_deref() == Ok("input");
        let approved = if input && std::env::var("BRIDGE_INSPECT").as_deref() != Ok("1") {
            let mut input = Vec::new();
            std::fs::File::open("/build/intent")?
                .take(257)
                .read_to_end(&mut input)?;
            require(
                (16..=256).contains(&input.len()) && input.len().is_multiple_of(16),
                "invalid approved input",
            )?;
            Some(input)
        } else {
            None
        };
        let hold = hold::requested();
        Ok(Self {
            held: !hold.is_empty(),
            single: input
                && native_launch.is_none()
                && std::env::var("BRIDGE_APPLICATION").as_deref() == Ok("1"),
            approved,
            journal_start: 0,
            driver,
            service,
            ingress: None,
            bound: None,
            grant: None,
            toggle: None,
            portal: None,
            pending_clipboard: None,
            clipboard: None,
            right,
            edit,
            frame: None,
            first: None,
            stop_after: match [stop_during, hold.as_str()].concat().as_str() {
                "key" => Some(1),
                "drag" => Some(3),
                _ => None,
            },
            revoked: false,
            native: native_launch
                .map(|launches| {
                    native::Application::new(registry, launches, stop_during, right, edit)
                })
                .transpose()?,
        })
    }

    pub(super) fn approve(&mut self, records: Vec<u8>) -> TrialResult {
        require(
            self.single
                && self.bound.is_some()
                && self.grant.is_none()
                && self.approved.is_none()
                && (16..=256).contains(&records.len())
                && records.len().is_multiple_of(16),
            "unexpected input choice",
        )?;
        self.approved = Some(records);
        Ok(())
    }

    pub(super) fn attach(&mut self, ingress: XWindowIngress) {
        if self.native.is_none() {
            self.ingress = Some(ingress);
        }
    }

    pub(super) fn scope(&self) -> Option<WindowInput> {
        self.bound.map(|(scope, _)| scope)
    }

    pub(super) fn target(&self) -> Option<Target> {
        self.bound.map(|(_, target)| target)
    }

    pub(super) fn composed(&mut self, heads: &[LivePresentedInputProjection]) {
        self.frame = match heads {
            [head] => Some(head.clone()),
            _ => None,
        };
    }

    pub(super) fn turn(
        &mut self,
        scene: Option<DriverScene<'_>>,
        owner: &mut AuthenticatedSeat,
        draining: bool,
        display_change: Option<DisplayChange>,
        request: &ChangeRequest,
        events: &SyncSender<Event>,
    ) -> TrialResult {
        require(self.driver.is_live(), "driver admission ended")?;
        if let Some(app) = self.native.as_mut() {
            app.turn()?;
            if draining {
                app.frontend.drain(&mut self.service, true)?;
                return Ok(());
            }
        }
        // Only the matching CPU composition counts for this headless fixture.
        // The runtime's projection remains committed-only.
        let Some(scene) = scene.filter(|s| self.frame.as_ref() == Some(s.head)) else {
            self.frame = None;
            require(self.bound.is_none(), "lost window presentation")?;
            return Ok(());
        };
        let mut head = scene.head.clone();
        head.frame_completed = true;
        let scene = DriverScene {
            head: &head,
            ..scene
        };
        let seat = self.service.seat();
        let focus = scene.keyboard(seat);
        let native_ready = match (&mut self.native, focus) {
            (Some(app), Some(target)) => app.focused(&scene, target)?,
            (Some(_), None) => false,
            (None, _) => true,
        };
        if let Some((_, target)) = self.bound {
            require(
                focus == Some(target) && (!self.single || scene.committed.len() == 1),
                "window no longer focused or presented",
            )?;
            if let Some(grant) = self.pending_clipboard.take() {
                require(
                    native_ready && owner.needs_notice(),
                    "clipboard presentation lost",
                )?;
                let app = self
                    .native
                    .as_mut()
                    .and_then(|app| app.producer.take())
                    .ok_or("missing application stream")?;
                let driver = self.driver.context();
                let application = target.application.namespace;
                let pair = match self.right {
                    "copy" => policy::Direction(application, driver.namespace),
                    "paste" => policy::Direction(driver.namespace, application),
                    _ => return Err("unknown clipboard direction".into()),
                };
                let (clipboard, stream) = grant.open_clipboard(
                    &self.service,
                    driver,
                    &scene,
                    app,
                    Arc::new(pair),
                    self.portal.take().ok_or("missing portal lock fence")?,
                )?;
                self.clipboard = Some(clipboard);
                events.try_send(Event::Clipboard(stream))?;
            }
            if let Some(clipboard) = self.clipboard.as_mut() {
                if !self.revoked {
                    require(
                        native_ready && owner.needs_notice(),
                        "clipboard authority ended",
                    )?;
                    if !clipboard.turn(&self.service, Some(&scene))? {
                        // The receiving application closes only after checking the value.
                        // Its independent success marker is required at shutdown.
                        require(self.right == "paste", "copy closed early")?;
                        self.revoked = true;
                    }
                }
            } else if let Some(toggle) = self.toggle.as_mut() {
                require(
                    native_ready
                        && owner.needs_notice()
                        && toggle.turn(&self.service, Some(&scene))?,
                    "toggle authority ended",
                )?;
            } else if self.grant.is_some() {
                require(
                    owner.needs_notice() != self.revoked,
                    "unexpected grant state",
                )?;
                self.service.turn()?;
                // Keep at most one unacknowledged event in the native application.
                if native_ready && self.service.pending() {
                    // Stop after submission, before the queued release or drag can commit.
                    if !self.revoked
                        && self
                            .stop_after
                            .is_some_and(|n| self.service.journal().1.count() == n)
                    {
                        if self.held {
                            // The hold owner cuts. Never commit past this point.
                            return Ok(());
                        }
                        if let Some(change) = display_change {
                            // Leave the submitted write pending until the next display check.
                            request.set(Some(change));
                            self.revoked = true;
                            return Ok(());
                        }
                        use crate::live_session::{
                            operator_trial_display::pause, preempt_operator,
                        };
                        let mut held = Default::default();
                        let mut events = vec![pause(256, true)];
                        preempt_operator(Some(owner), &mut held, &mut events);
                        require(
                            events.is_empty() && held.len() == 1 && !owner.needs_notice(),
                            "Pause did not stop grant",
                        )?;
                        events.push(pause(256, false));
                        preempt_operator(None, &mut held, &mut events);
                        require(
                            events.is_empty() && held.is_empty(),
                            "Pause release escaped",
                        )?;
                        self.revoked = true;
                    }
                    if let Some(approved) = &self.approved {
                        let offset = self
                            .service
                            .journal()
                            .1
                            .count()
                            .checked_sub(self.journal_start)
                            .ok_or("window journal lost")?
                            * 16;
                        let record = approved.get(offset..offset + 16).ok_or("extra input")?;
                        require(
                            self.service.pending_matches(
                                self.grant.ok_or("missing grant")?,
                                self.scope().ok_or("no target")?.window,
                                record,
                            ),
                            "unexpected input",
                        )?;
                    }
                    let outcome = match self.native.as_mut() {
                        Some(app) => app.commit(&mut self.service, &scene)?,
                        None => self.service.commit_next(&scene),
                    };
                    if self.revoked {
                        require(
                            outcome == Some(Outcome::GrantEnded),
                            "queued input survived stop",
                        )?;
                    }
                }
                if let Some(app) = self.native.as_mut() {
                    app.frontend.drain(&mut self.service, false)?;
                }
            }
        } else if !self.single && scene.committed.len() == 1 && focus.is_some() {
            self.first = focus;
        } else if let Some(target) = focus
            && native_ready
            && (self.right.is_empty() || scene.semantic_target(seat) == Some(target))
            && (if self.single {
                scene.committed.len() == 1 && scene.committed[0].surface == target.surface
            } else {
                scene.committed.len() == 2
                    && self.first.is_some_and(|first| {
                        target.application == first.application && target.surface != first.surface
                    })
            })
            && scene
                .committed
                .iter()
                .all(|s| scene.routes.admission_for_surface(s.surface) == Some(target.application))
        {
            let namespace = target.application.namespace.id;
            self.service.set_active(true);
            if self.right.is_empty() {
                self.service
                    .allow(namespace, true)
                    .map_err(|_| "driver unavailable")?;
            }
            let window = if let Some(app) = self.native.as_mut() {
                app.frontend.bind(&mut self.service, &scene)?
            } else {
                register_x_window(
                    &mut self.service,
                    target,
                    self.ingress.take().ok_or("missing X ingress")?,
                )
                .map_err(|_| "X binding refused")?
            };
            let driver = self.driver.context();
            let scope = WindowInput {
                application_session: NonZeroU64::new(
                    target.application.auth_provenance.session_generation,
                )
                .ok_or("missing application session")?,
                seat,
                namespace,
                window,
                driver: driver.client_id,
                driver_namespace: driver.namespace.id,
            };
            self.bound = Some((scope, target));
        }
        Ok(())
    }

    pub(super) fn open(&mut self, streams: OperatorStreams) -> TrialResult<Option<Event>> {
        require(
            self.driver.is_live()
                && streams.commands.is_none()
                && streams.inspection.is_none()
                && streams.desktop.is_none(),
            "invalid window grant",
        )?;
        let window = streams.input.ok_or("missing window permission")?;
        if matches!(self.right, "copy" | "paste") {
            // Opening needs the current presented scene from the next owner turn.
            self.pending_clipboard = Some(window);
            return Ok(None);
        }
        if !self.right.is_empty() {
            let producer = self
                .native
                .as_mut()
                .and_then(|app| app.producer.take())
                .ok_or("missing producer")?;
            let target = self.bound.ok_or("missing target")?.1;
            let (toggle, stream) =
                window.open_toggle(&self.service, self.driver.context(), target, producer)?;
            self.toggle = Some(toggle);
            return Ok(Some(Event::Toggle(stream)));
        }
        let (grant, stream) = window.open(&mut self.service, self.driver.context())?;
        self.grant = Some(grant);
        let intent = if std::env::var("BRIDGE_INSPECT").as_deref() == Ok("1") {
            Some(self.approved.clone().ok_or("missing choice")?)
        } else {
            None
        };
        Ok(Some(Event::Window(stream, intent)))
    }

    pub(super) fn drained(&self) -> bool {
        self.native.as_ref().is_some_and(|app| app.retired)
    }

    pub(super) fn cancellation(&self) -> Option<Outcome> {
        let (lost, entries) = self.service.journal();
        if !self.single || lost != 0 {
            return None;
        }
        let last = entries.skip(self.journal_start).last()?;
        if last.grant != self.grant?
            || last.window != self.scope()?.window
            || last.origin != AuthorityRoutedInputOrigin::Synthetic
        {
            return None;
        }
        match last.decision {
            Decision::Finished { outcome, .. } if outcome != Outcome::Applied => Some(outcome),
            _ => None,
        }
    }

    pub(super) fn finish(&mut self, change: Option<DisplayChange>) -> TrialResult {
        let window = self.scope().ok_or("missing window")?.window;
        let (lost, entries) = self.service.journal();
        let mut entries = entries.skip(self.journal_start);
        require(
            lost == 0 && !self.service.pending(),
            "incomplete window delivery",
        )?;
        if let Some(mut clipboard) = self.clipboard.take() {
            require(
                self.grant.is_none()
                    && entries.next().is_none()
                    && self.revoked == (self.right == "paste")
                    && !clipboard.turn(&self.service, None)?,
                "unexpected clipboard delivery",
            )?;
            eprintln!(
                "operator_trial clipboard=pass grant={} target={} right={}",
                clipboard.lease(),
                window.name(),
                self.right
            );
            return Ok(());
        }
        require(self.revoked == self.stop_after.is_some(), "missing stop")?;
        if let Some(mut toggle) = self.toggle.take() {
            require(
                self.grant.is_none()
                    && entries.next().is_none()
                    && !toggle.turn(&self.service, None)?,
                "unexpected toggle delivery",
            )?;
            std::io::stderr().write_all(
                format!(
                    "\noperator_trial toggle=pass grant={} target={} right={}\n",
                    toggle.lease(),
                    window.name(),
                    self.right
                )
                .as_bytes(),
            )?;
            return Ok(());
        }
        let applied = if let Some(approved) = &self.approved {
            (approved.len() / 16) as u64
        } else {
            self.stop_after.unwrap_or(if self.edit { 11 } else { 5 }) as u64
        };
        drop(entries);
        self.delivered(applied)?;
        let revoked = self.stop_after.map_or_else(String::new, |n| {
            let held = if n == 1 { "key" } else { "drag" };
            let cause = match change {
                Some(DisplayChange::Rebind) => "display=supplied-rebind",
                Some(DisplayChange::Suspend) => "display=supplied-suspend",
                None => "takeover=supplied-pause",
            };
            format!(" revoked={held} {cause}")
        });
        eprintln!(
            "operator_trial window_input=pass applied={applied}{revoked} origin=synthetic grant={} target={}",
            self.grant.ok_or("missing grant")?.generation,
            window.name()
        );
        if self.single {
            self.approved.take();
            self.retire()?;
        }
        Ok(())
    }

    /// Exactly these results under this grant, then GrantEnded if it was cut.
    pub(super) fn delivered(&self, applied: u64) -> TrialResult {
        let window = self.scope().ok_or("missing window")?.window;
        let mut entries = self.service.journal().1.skip(self.journal_start);
        for sequence in 1..=applied + u64::from(self.revoked) {
            let entry = entries.next().ok_or("missing delivery")?;
            require(
                Some(entry.grant) == self.grant
                    && entry.window == window
                    && entry.origin == AuthorityRoutedInputOrigin::Synthetic
                    && entry.decision
                        == Decision::Finished {
                            sequence,
                            outcome: if sequence <= applied {
                                Outcome::Applied
                            } else {
                                Outcome::GrantEnded
                            },
                        },
                "unexpected delivery",
            )?;
        }
        require(entries.next().is_none(), "extra delivery")?;
        Ok(())
    }

    pub(super) fn retire(&mut self) -> TrialResult {
        self.journal_start = self.service.journal().1.count();
        self.service
            .close_grant(self.grant.take().ok_or("missing grant")?)?;
        self.service.turn()?;
        Ok(())
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        self.service.lock();
    }
}
