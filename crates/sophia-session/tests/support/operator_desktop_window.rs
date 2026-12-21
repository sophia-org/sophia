//! One confined application and one supervised driver in the disposable trial.
use super::*;
use sophia_9p_authority::driver::{Decision, DriverService, Grant, Outcome, Presented, Target};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_protocol::{AuthorityRoutedInputOrigin, ClientAuthenticationMethod};
use sophia_runtime::AdmissionLease;
use sophia_x_authority::XWindowIngress;

pub(super) struct Windows {
    driver: AdmissionLease,
    service: DriverService,
    ingress: Option<XWindowIngress>,
    bound: Option<(WindowInput, Target)>,
    grant: Option<Grant>,
    frame: Option<LivePresentedInputProjection>,
    first: Option<Target>,
    stop_after: Option<usize>,
    pub(super) revoked: bool,
    pub(super) native: Option<native::Application>,
}

impl Windows {
    pub(super) fn new(
        registry: &Arc<Mutex<NamespaceRegistry>>,
        namespace: sophia_protocol::NamespaceId,
        launch_generation: u64,
        stop_during: &str,
        native_launch: Option<&mut LaunchCoordinator>,
    ) -> TrialResult<Self> {
        let driver = registry
            .lock()
            .map_err(|_| "poisoned registry")?
            .prepare_admission(
                namespace,
                ClientAuthenticationMethod::FactotumLaunch {
                    principal: 42,
                    launch_generation,
                },
            )?
            .publish_lease();
        let service = DriverService::new(
            SeatId::from_raw(SESSION_SEAT_RAW),
            DeviceId::from_raw(SESSION_XTEST_DEVICE_RAW),
            driver.context().auth_provenance.session_generation,
            1,
            Duration::from_secs(2),
        )?;
        Ok(Self {
            driver,
            service,
            ingress: None,
            bound: None,
            grant: None,
            frame: None,
            first: None,
            stop_after: match stop_during {
                "key" => Some(1),
                "drag" => Some(3),
                _ => None,
            },
            revoked: false,
            native: native_launch
                .map(|launches| native::Application::new(registry, launches, stop_during))
                .transpose()?,
        })
    }

    pub(super) fn attach(&mut self, ingress: XWindowIngress) {
        if self.native.is_none() {
            self.ingress = Some(ingress);
        }
    }

    pub(super) fn scope(&self) -> Option<WindowInput> {
        self.bound.map(|(scope, _)| scope)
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
    ) -> TrialResult {
        require(self.driver.is_live(), "driver admission ended")?;
        if let Some(app) = self.native.as_mut() {
            app.turn()?;
            if draining {
                return app.deliver(
                    &mut self.service,
                    self.bound.ok_or("unbound drain")?.0,
                    true,
                );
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
            (Some(app), Some(target)) => app.focused(&scene, target, self.bound.is_some())?,
            (Some(_), None) => false,
            (None, _) => true,
        };
        if let Some((scope, target)) = self.bound {
            require(
                focus == Some(target),
                "window no longer focused or presented",
            )?;
            if self.grant.is_some() {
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
                        require(owner.stop_current(), "stop did not retire grant")?;
                        self.revoked = true;
                    }
                    let outcome = self.service.commit_next(&scene);
                    if self.revoked {
                        require(
                            outcome == Some(Outcome::GrantEnded),
                            "queued input survived stop",
                        )?;
                    }
                }
                if let Some(app) = self.native.as_mut() {
                    app.deliver(&mut self.service, scope, false)?;
                }
            }
        } else if scene.committed.len() == 1 && focus.is_some() {
            self.first = focus;
        } else if let (Some(target), Some(first)) = (focus, self.first)
            && native_ready
            && target.application == first.application
            && target.surface != first.surface
            && scene.committed.len() == 2
            && scene
                .committed
                .iter()
                .all(|s| scene.routes.admission_for_surface(s.surface) == Some(target.application))
        {
            let namespace = target.application.namespace.id;
            self.service.set_active(true);
            self.service
                .allow(namespace, true)
                .map_err(|_| "driver unavailable")?;
            let window = if self.native.is_some() {
                self.service
                    .register(target)
                    .map_err(|_| "native binding refused")?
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

    pub(super) fn open(&mut self, streams: OperatorStreams) -> TrialResult<Event> {
        require(
            self.driver.is_live() && streams.commands.is_none() && streams.inspection.is_none(),
            "invalid window grant",
        )?;
        let (grant, stream) = streams
            .input
            .ok_or("missing input")?
            .open(&mut self.service, self.driver.context())?;
        self.grant = Some(grant);
        Ok(Event::Window(stream))
    }

    pub(super) fn drained(&self) -> bool {
        self.native.as_ref().is_some_and(|app| app.retired)
    }

    pub(super) fn finish(&self) -> TrialResult {
        let window = self.scope().ok_or("missing window")?.window;
        let (lost, mut entries) = self.service.journal();
        require(
            lost == 0 && !self.service.pending(),
            "incomplete window delivery",
        )?;
        require(self.revoked == self.stop_after.is_some(), "missing stop")?;
        let applied = self.stop_after.unwrap_or(5) as u64;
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
        let revoked = match self.stop_after {
            Some(1) => " revoked=key",
            Some(_) => " revoked=drag",
            None => "",
        };
        eprintln!(
            "operator_trial window_input=pass applied={applied}{revoked} origin=synthetic grant={} target={}",
            self.grant.ok_or("missing grant")?.generation,
            window.name()
        );
        Ok(())
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        self.service.lock();
    }
}
