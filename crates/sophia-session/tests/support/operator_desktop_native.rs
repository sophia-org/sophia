//! Confined native application in the installed, device-hidden operator trial.
use super::*;
use sophia_9p_authority::{
    driver::{DriverService, Outcome, Target},
    surface::SurfaceFrontend,
};
use sophia_protocol::{AuthorityClientId, ClientAuthenticationMethod};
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

/// Only this trial has two auto-sized solid-color windows and one CPU output.
pub(super) struct Application {
    admission: AdmissionLease,
    worker: WorkerAuthority,
    supervisor: ProcessSupervisor,
    pub(super) frontend: SurfaceFrontend,
    pub(super) producer: Option<UnixStream>,
    channels: Option<Channels>,
    serial: u64,
    pub(super) retired: bool,
}

impl Application {
    pub(super) fn new(
        registry: &Arc<Mutex<NamespaceRegistry>>,
        launches: &mut LaunchCoordinator,
        stop: &str,
        right: &str,
        edit: bool,
    ) -> TrialResult<Self> {
        let namespace = registry
            .lock()
            .map_err(|_| "poisoned registry")?
            .create_namespace(
                NamespaceProfile::Confined,
                window::capabilities(right, true),
            )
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
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])?,
            ProcessLaunchSpec::new("/build/native-peer")
                .env("TRIAL_STOP", stop)
                .env(
                    "BRIDGE_COUNT",
                    std::env::var("BRIDGE_COUNT").unwrap_or_default(),
                )
                .env(
                    "BRIDGE_EXPECT",
                    std::env::var("BRIDGE_EXPECT").unwrap_or_default(),
                )
                .env("TRIAL_EDIT", if edit { "1" } else { "" })
                .env("TRIAL_WINDOW_RIGHT", right),
            !right.is_empty(),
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
            frontend: SurfaceFrontend::new(stream, CLIENT, admission.context())?,
            admission,
            worker,
            supervisor,
            producer,
            channels: None,
            serial: 1 << 62,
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

    pub(super) fn turn(&mut self) -> TrialResult {
        if self.frontend.finished() {
            self.supervisor.poll()?;
            if let Some(status) = self.supervisor.exit_status() {
                require(status.success(), "native client failed")?;
                let mut batch = self.batch()?;
                batch
                    .removed_surfaces
                    .extend(self.frontend.surfaces().rev());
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
        if let Some(slot) = self.frontend.turn()? {
            let mut batch = self.batch()?;
            let geometry = Rect {
                x: 0,
                y: 0,
                width: 240,
                height: 120,
            };
            self.frontend.create(
                &mut batch,
                surface(slot),
                1 << 63 | u64::from(slot),
                geometry,
            )?;
            self.channels
                .as_ref()
                .ok_or("no route")?
                .batches
                .try_send(batch)?;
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
            let mut batch = self.batch()?;
            let ack = self.frontend.control(&mut batch, route)?;
            let channels = self.channels.as_ref().ok_or("no route")?;
            if !batch.transactions.is_empty() {
                channels.batches.try_send(batch)?;
            }
            channels.acks.try_send(ack)?;
        }
        Ok(())
    }

    pub(super) fn focused(&mut self, scene: &DriverScene<'_>, target: Target) -> TrialResult<bool> {
        let layer = scene
            .head
            .layers
            .iter()
            .find(|l| l.surface == target.surface)
            .ok_or("no visible layer")?;
        Ok(self.frontend.presented(target, layer.geometry)?)
    }

    pub(super) fn commit(
        &mut self,
        driver: &mut DriverService,
        scene: &DriverScene<'_>,
    ) -> TrialResult<Option<Outcome>> {
        require(
            self.admission.is_live() && self.worker.live().unwrap_or(false),
            "native frontend unavailable",
        )?;
        Ok(self.frontend.commit(driver, scene)?)
    }
}
