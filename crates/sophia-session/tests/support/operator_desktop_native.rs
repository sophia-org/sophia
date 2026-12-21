//! Confined native application in the installed, device-hidden operator trial.
use super::*;
use sophia_9p_authority::{
    driver::{DriverService, Outcome, Target},
    surface::SurfaceService,
};
use sophia_protocol::{
    AuthorityClientId, AuthorityControlAck, AuthorityControlOutcome, AuthorityCpuBufferSnapshot,
    AuthorityCpuBufferUpdate, AuthorityKind, AuthorityLocalId,
    AuthoritySurfacePresentationObservation, AuthoritySurfaceRouteObservation,
    ClientAuthenticationMethod, LayoutNodeKind, SurfaceConstraints, SurfaceContentSet,
    SurfacePlacementPreference, SurfacePresentationIntent, SurfacePresentationIntentKind,
    SurfacePresentationRole, SurfaceTransactionReadiness,
};
use sophia_runtime::AdmissionLease;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

const CLIENT: AuthorityClientId = AuthorityClientId::from_raw(1 << 63);
// Range zero never belongs to an X socket client. Slots are never reused.
fn surface(slot: u8) -> SurfaceId {
    SurfaceId::new(0x001f_0000 + u32::from(slot), 1)
}

struct Channels {
    controls: Receiver<AuthorityClientControlCommand>,
    batches: SyncSender<AuthorityObservedTransactionBatch>,
    acks: SyncSender<AuthorityClientControlAck>,
}

struct Fill {
    color: u32,
    generation: u64,
    geometry: Rect,
}

/// Only this trial has two auto-sized solid-color windows and one CPU output.
pub(super) struct Application {
    admission: AdmissionLease,
    worker: WorkerAuthority,
    supervisor: ProcessSupervisor,
    service: SurfaceService,
    pub(super) producer: Option<UnixStream>,
    channels: Option<Channels>,
    fills: Vec<Fill>,
    serial: u64,
    focus: Option<SurfaceId>,
    shown: u8,
    pub(super) retired: bool,
}

impl Application {
    pub(super) fn new(
        registry: &Arc<Mutex<NamespaceRegistry>>,
        launches: &mut LaunchCoordinator,
        stop: &str,
        toggle: &str,
        edit: bool,
    ) -> TrialResult<Self> {
        let namespace = registry
            .lock()
            .map_err(|_| "poisoned registry")?
            .create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::NONE)
            .id;
        let policy = LaunchPolicy {
            principal: 43,
            namespace: namespace.raw(),
            audience: 43,
            role: ProtectionDomainRole::NamespaceClient,
        };
        let (registration, supervisor, worker, stream, producer) = launch(
            launches,
            policy,
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])?,
            ProcessLaunchSpec::new("/build/native-peer")
                .env("TRIAL_STOP", stop)
                .env("TRIAL_EDIT", if edit { "1" } else { "" })
                .env("TRIAL_TOGGLE", toggle),
            !toggle.is_empty(),
        )?;
        let admission = registry
            .lock()
            .map_err(|_| "poisoned registry")?
            .prepare_admission(
                namespace,
                ClientAuthenticationMethod::FactotumLaunch {
                    principal: 43,
                    launch_generation: registration.launch_generation(),
                },
            )?
            .publish_lease();
        Ok(Self {
            admission,
            worker,
            supervisor,
            service: SurfaceService::new(stream)?,
            producer,
            channels: None,
            fills: Vec::with_capacity(2),
            serial: 1 << 62,
            focus: None,
            shown: 0,
            retired: false,
        })
    }

    pub(super) fn attach(
        &mut self,
        control: &mut crate::session_control::FrontendControl,
        batches: SyncSender<AuthorityObservedTransactionBatch>,
        acks: SyncSender<AuthorityClientControlAck>,
    ) {
        let (sender, controls) = sync_channel(SESSION_CONTROL_CAPACITY);
        control.trial_client(CLIENT, sender);
        self.channels = Some(Channels {
            controls,
            batches,
            acks,
        });
    }

    fn batch(&mut self) -> TrialResult<AuthorityObservedTransactionBatch> {
        self.serial = self.serial.checked_add(1).ok_or("transaction exhaustion")?;
        let mut batch = wm_update_coordinator_batch(TransactionId::from_raw(self.serial));
        batch.client = Some(CLIENT);
        batch.admission = Some(self.admission.context());
        Ok(batch)
    }

    fn publish(&mut self, slot: u8, geometry: Rect, create: bool) -> TrialResult {
        let mut batch = self.batch()?;
        let index = usize::from(slot - 1);
        let window = self.fills.get_mut(index).ok_or("unknown slot")?;
        window.geometry = geometry;
        let surface = surface(slot);
        if create {
            batch.surface_routes.push(AuthoritySurfaceRouteObservation {
                surface,
                client: CLIENT,
                admission: batch.admission,
            });
            let role = SurfacePresentationRole::PolicyManaged;
            let kind = LayoutNodeKind::Toplevel;
            let placement_preference = SurfacePlacementPreference::Default;
            let constraints = SurfaceConstraints {
                min_size: None,
                max_size: None,
            };
            let stack_rank = u32::from(slot);
            batch
                .surface_presentations
                .push(AuthoritySurfacePresentationObservation {
                    surface,
                    role,
                    kind,
                    placement_preference,
                    owner: None,
                    stack_rank,
                    mapped: false,
                    geometry,
                    constraints,
                    generation: 1,
                });
            batch.presentation_intents.push(SurfacePresentationIntent {
                surface,
                kind: SurfacePresentationIntentKind::Request,
                role,
                surface_kind: kind,
                placement_preference,
                presentation_owner: None,
                stack_rank,
                geometry,
                constraints,
                generation: 1,
            });
        }
        let size = Size {
            width: geometry.width,
            height: geometry.height,
        };
        require(
            (1..=1280).contains(&size.width) && (1..=720).contains(&size.height),
            "native trial extent",
        )?;
        let handle = 1 << 63 | u64::from(slot);
        let previous = window.generation;
        window.generation = previous.checked_add(1).ok_or("generation exhaustion")?;
        batch
            .cpu_buffer_updates
            .push(AuthorityCpuBufferUpdate::Replace(
                AuthorityCpuBufferSnapshot {
                    handle,
                    drawable: AuthorityLocalId::new(u64::from(surface.index()), 1),
                    size,
                    stride: u32::try_from(size.width)? * 4,
                    format: u32::from_le_bytes(*b"XR24"),
                    generation: window.generation,
                    bytes: Arc::new(
                        window
                            .color
                            .to_le_bytes()
                            .repeat(usize::try_from(size.width * size.height)?),
                    ),
                },
            ));
        batch.transactions.push(SurfaceTransaction {
            transaction: batch.transaction,
            authority: AuthorityKind::SophiaNative,
            surface,
            namespace: Some(self.admission.context().namespace.id),
            target_geometry: geometry,
            input_region: None,
            content: SurfaceContentSet::singleton(BufferSource::CpuBuffer { handle }, size),
            presentation_extent: size,
            damage: Region::single(Rect {
                x: 0,
                y: 0,
                ..geometry
            }),
            readiness: SurfaceTransactionReadiness::Ready,
            timeout_msec: 250,
            previous_committed_generation: previous,
        });
        self.channels
            .as_ref()
            .ok_or("no route")?
            .batches
            .try_send(batch)?;
        Ok(())
    }

    fn control(&mut self, route: AuthorityClientControlCommand) -> TrialResult {
        use AuthorityControlCommand::*;
        let cmd = route.command;
        let target = cmd.surface();
        require(route.client == CLIENT, "wrong client")?;
        let slot = (1..=2)
            .find(|&s| surface(s) == target && usize::from(s) <= self.fills.len())
            .ok_or("unknown native surface")?;
        match cmd {
            AdmitSurface { geometry, .. } | ConfigureSurface { geometry, .. } => {
                self.publish(slot, geometry, false)?
            }
            FocusSurface { .. } => {
                // Configure can paint against the old layout. Repaint the losing
                // window once focus confirms the new placement committed.
                if let Some(old) = self.focus.replace(target)
                    && old != target
                {
                    let previous = (1..=2)
                        .find(|&s| surface(s) == old)
                        .ok_or("unknown old focus")?;
                    self.publish(
                        previous,
                        self.fills[usize::from(previous - 1)].geometry,
                        false,
                    )?;
                }
            }
            ClearFocus { .. } => self.focus = None,
            PublishMetadataRule { .. } => {} // No metadata in this role.
            SetPresentationState { state, .. } | RestorePresentationState { state, .. }
                if !state.minimized => {}
            _ => return Err("unsupported native control".into()),
        }
        self.channels
            .as_ref()
            .ok_or("no route")?
            .acks
            .try_send(AuthorityClientControlAck {
                client: CLIENT,
                acknowledgement: AuthorityControlAck {
                    kind: cmd.kind(),
                    transaction: cmd.transaction(),
                    surface: target,
                    outcome: AuthorityControlOutcome::Delivered,
                },
            })?;
        Ok(())
    }

    pub(super) fn turn(&mut self) -> TrialResult {
        if self.service.finished() {
            self.supervisor.poll()?;
            if let Some(status) = self.supervisor.exit_status() {
                require(status.success(), "native client failed")?;
                let mut batch = self.batch()?;
                batch.removed_surfaces.extend([surface(2), surface(1)]);
                self.channels
                    .as_ref()
                    .ok_or("no route")?
                    .batches
                    .try_send(batch)?;
                self.retired = true;
                eprintln!("operator_trial native_peer=exited");
            }
            return Ok(());
        }
        require(
            self.admission.is_live() && self.worker.live().unwrap_or(false),
            "native custody lost",
        )?;
        self.service.turn()?;
        if let Some((slot, color)) = self.service.take_create() {
            require(
                usize::from(slot) == self.fills.len() + 1 && slot <= 2,
                "unexpected native window",
            )?;
            let geometry = Rect {
                x: 0,
                y: 0,
                width: 240,
                height: 120,
            };
            self.fills.push(Fill {
                color,
                generation: 0,
                geometry,
            });
            self.publish(slot, geometry, true)?;
        }
        for _ in 0..SESSION_CONTROL_CAPACITY {
            let Ok(route) = self
                .channels
                .as_ref()
                .ok_or("no route")?
                .controls
                .try_recv()
            else {
                break;
            };
            self.control(route)?;
        }
        Ok(())
    }

    pub(super) fn focused(
        &mut self,
        scene: &DriverScene<'_>,
        target: Target,
        bound: bool,
    ) -> TrialResult<bool> {
        require(
            target.application == self.admission.context(),
            "wrong application",
        )?;
        if self.focus != Some(target.surface) {
            require(!bound, "native frontend lost focus")?;
            return Ok(false);
        }
        if self.shown < 2 && target.surface == surface(self.shown + 1) {
            let r = scene
                .head
                .layers
                .iter()
                .find(|l| l.surface == target.surface)
                .ok_or("no visible layer")?
                .geometry;
            self.shown += 1;
            self.service.focused(
                self.shown,
                u32::try_from(r.width)?,
                u32::try_from(r.height)?,
            )?;
        }
        Ok(self.shown == 2 && target.surface == surface(2) && self.service.ready())
    }

    pub(super) fn commit(
        &mut self,
        driver: &mut DriverService,
        scope: WindowInput,
        scene: &DriverScene<'_>,
    ) -> TrialResult<Option<Outcome>> {
        require(
            self.admission.is_live()
                && self.worker.live().unwrap_or(false)
                && self.focus == Some(surface(2)),
            "native frontend unavailable",
        )?;
        let target = Target {
            application: self.admission.context(),
            surface: surface(2),
        };
        Ok(driver.commit_native(scene, scope.window, target, |event| {
            self.service.input(event)
        }))
    }

    pub(super) fn deliver(
        &mut self,
        driver: &mut DriverService,
        scope: WindowInput,
        draining: bool,
    ) -> TrialResult {
        if self.service.ready() {
            if let Some(event) = driver.next_event(scope.window) {
                self.service.input(event)?;
            } else if draining {
                self.service.end()?;
            }
        }
        Ok(())
    }
}
