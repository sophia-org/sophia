//! A private single-output Session for synthetic, CPU-backed surfaces.
use super::*;
use policy_transport_worker::ninep::checkpoint::{Receipt, Store};
const WIDTH: usize = 640;
const HEIGHT: usize = 360;
const OFFER: u64 = CAPS
    | SOPHIA_WM_CAPABILITY_BINDINGS
    | SOPHIA_WM_CAPABILITY_ACTIONS
    | SOPHIA_WM_CAPABILITY_MULTI_OUTPUT
    | SOPHIA_WM_CAPABILITY_POINTER_INTERACTIONS
    | SOPHIA_WM_CAPABILITY_POLICY_DIRTY
    | SOPHIA_WM_CAPABILITY_SESSION_OPERATIONS
    | SOPHIA_WM_CAPABILITY_INDICATORS
    | SOPHIA_WM_CAPABILITY_LAUNCH_PLACEMENT
    | SOPHIA_WM_CAPABILITY_POINTER_FOCUS
    | SOPHIA_WM_CAPABILITY_OUTPUT_ACTIONS
    | SOPHIA_WM_CAPABILITY_OUTPUT_POLICY_KEYS;

pub struct Scene(Desktop, Store);
impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}
impl Scene {
    pub fn new() -> Self {
        let output = OutputId::from_raw(1);
        let bounds = Rect {
            x: 0,
            y: 0,
            width: WIDTH as i32,
            height: HEIGHT as i32,
        };
        let surfaces = [1, 2].map(|id| PolicySurfaceSnapshot {
            surface: SurfaceId::new(id, 1),
            generation: 1,
            current_output: Some(output),
            kind: PolicySurfaceKind::Toplevel,
            capabilities: LayoutNodeCapabilities::STANDARD_TOPLEVEL,
            constraints: SurfaceConstraints {
                min_size: None,
                max_size: None,
            },
            exact_size: None,
            requested_state: Default::default(),
            current_state: Default::default(),
            transient_owner: None,
            geometry: bounds,
        });
        Self(
            Desktop::new(PolicySceneSnapshot {
                generation: 1,
                active_output: output,
                outputs: vec![PolicyOutputSnapshot {
                    output,
                    generation: 1,
                    policy_key: Some(1),
                    focus: Some(surfaces[0].surface),
                    bounds,
                    work_area: bounds,
                }],
                surfaces: surfaces.into(),
                session_operations: vec![],
            }),
            Store::default(),
        )
    }
    pub fn start(
        &mut self,
        stream: UnixStream,
        epoch: u64,
        digest: [u8; 32],
        auth: Box<dyn FileAuthenticationFactory>,
        policy: Option<std::sync::Arc<[u8]>>,
        checkpoint_principal: Option<u64>,
    ) -> Session<'_> {
        self.0.reducer.connect(epoch).unwrap();
        let (checkpoint, receipt) = checkpoint_principal
            .map(|principal| self.1.begin(principal, digest))
            .unzip();
        let worker = PolicyTransportWorker::new_private_files(
            stream,
            wm_files::WmFileLimits {
                capability_ceiling: OFFER,
                profile_required: true,
            },
            self.0.qids.clone(),
            PolicyProfileIdentity::new(epoch, 1, digest).unwrap(),
            auth,
            policy,
            checkpoint,
        )
        .unwrap();
        Session {
            worker,
            epoch,
            reducer: &mut self.0.reducer,
            phase: Phase::Admission,
            actions: vec![],
            serial: 0,
            receipt,
            saving: None,
        }
    }
}

pub struct Session<'a> {
    worker: PolicyTransportWorker,
    epoch: u64,
    reducer: &'a mut PolicyProjectionReducer,
    phase: Phase,
    actions: Vec<PolicyActionRegistration>,
    serial: u64,
    receipt: Option<Receipt<'a>>,
    saving: Option<u64>,
}
impl Drop for Session<'_> {
    fn drop(&mut self) {
        self.reducer.disconnect(self.epoch);
    }
}

impl Session<'_> {
    pub fn ready(&mut self) -> bool {
        if self.phase == Phase::Saving {
            let transaction = self.saving.unwrap();
            if !self.receipt.as_mut().unwrap().collect(transaction).unwrap() {
                return false;
            }
            eprintln!(
                "WM checkpoint {} {} {}",
                self.epoch, self.serial, transaction
            );
            self.saving = None;
            self.phase = Phase::Done;
            return true;
        }
        let Some(event) = self.worker.try_event().expect("WM disconnected") else {
            return false;
        };
        let cmd = match event {
            Event::Negotiated => {
                assert_eq!(self.phase, Phase::Admission);
                self.phase = Phase::Configuration;
                return false;
            }
            Event::Configuration {
                transaction,
                configuration,
            } => {
                assert_eq!(self.phase, Phase::Configuration);
                assert_eq!(self.epoch, configuration.connection_epoch);
                // This profile stays at its initial configuration across
                // restarts. Only a validated dirty request advances policy.
                assert_eq!(configuration.generation, 1);
                self.actions = configuration
                    .actions
                    .into_iter()
                    .filter(|action| action.session_operation_slot.is_none())
                    .collect();
                self.phase = Phase::Ready;
                Command::ConfigurationOutcome {
                    transaction,
                    generation: configuration.generation,
                    outcome: PolicyProjectionOutcome::Committed,
                }
            }
            Event::ReadyForCycle { capabilities } => {
                assert!(matches!(self.phase, Phase::Ready | Phase::Outcome));
                assert_eq!(capabilities, OFFER);
                // The private bridge waits for this commit's checkpoint
                // before it can issue another command or replace the WM.
                if self.saving.is_some() {
                    self.phase = Phase::Saving;
                    return false;
                }
                self.phase = Phase::Done;
                return true;
            }
            Event::Projection(proposal) => {
                assert_eq!(self.phase, Phase::Proposal);
                // The CPU fixture has no asynchronous frontend settlement.
                // Apply consumes the request even on a rejected proposal.
                let serial = self.reducer.commit_serial();
                let outcome = self.reducer.apply_proposal(&proposal);
                match outcome {
                    PolicyProjectionOutcome::Committed => {
                        assert_eq!(self.reducer.commit_serial(), serial + 1);
                        if self.receipt.is_some() {
                            self.saving = Some(proposal.transaction.raw());
                        }
                    }
                    PolicyProjectionOutcome::RejectedInvalid => {
                        assert_eq!(self.reducer.commit_serial(), serial);
                    }
                    other => panic!("unexpected projection outcome: {other:?}"),
                }
                eprintln!("WM outcome {} {} {outcome:?}", self.epoch, self.serial);
                self.phase = Phase::Outcome;
                Command::ProjectionOutcome {
                    transaction: proposal.transaction,
                    request_id: proposal.request_id,
                    scene_generation: proposal.base_generation,
                    outcome,
                    expect_session_operation: false,
                }
            }
            Event::Failed(e) => panic!("WM worker failed: {e}"),
            _ => panic!("unexpected WM event"),
        };
        assert!(self.worker.try_command(cmd).is_ok());
        false
    }
    // A restored policy requests a second snapshot after reconciling its
    // checkpoint. Validate the scope and generation before accepting input.
    pub fn refreshed(&mut self) -> bool {
        assert_eq!(self.phase, Phase::Done);
        let Some(event) = self.worker.try_event().expect("WM disconnected") else {
            return false;
        };
        let Event::Dirty(request) = event else {
            panic!("expected checkpoint refresh")
        };
        assert_eq!(request.connection_epoch, self.epoch);
        assert_eq!(
            request.affected_outputs,
            [self.reducer.scene().active_output]
        );
        self.reducer
            .admit_policy_generation(request.policy_generation)
            .unwrap();
        self.submit("reset");
        true
    }
    pub fn submit(&mut self, input: &str) {
        assert_eq!(self.phase, Phase::Done);
        if input == "add" && self.reducer.scene().surfaces.len() == 2 {
            let mut updated = self.reducer.scene().clone();
            updated.generation += 1;
            updated.surfaces.push(PolicySurfaceSnapshot {
                surface: SurfaceId::new(3, 1),
                geometry: updated.outputs[0].bounds,
                ..updated.surfaces[0]
            });
            self.reducer.observe_scene(updated).unwrap();
        }
        let scene = self.reducer.scene().clone();
        self.serial += 1;
        let cause = if matches!(input, "reset" | "add") {
            PolicyRequestCause::SceneChanged
        } else if let Some((x, y)) = input.split_once(' ')
            && let (Ok(x), Ok(y)) = (x.parse::<i64>(), y.parse::<i64>())
        {
            // Registered actions can also contain spaces.
            self.reducer.committed()[0]
                .placements
                .iter()
                .rev()
                .find(|p| {
                    let r = p.geometry;
                    (0..i64::from(r.width)).contains(&(x - i64::from(r.x)))
                        && (0..i64::from(r.height)).contains(&(y - i64::from(r.y)))
                })
                .map_or(PolicyRequestCause::SceneChanged, |p| {
                    PolicyRequestCause::Focus { target: p.surface }
                })
        } else {
            let action = self
                .actions
                .iter()
                .find(|a| a.name == input && a.session_operation_slot.is_none())
                .expect("unregistered WM action");
            PolicyRequestCause::Action {
                activation_serial: self.serial,
                action: action.action,
            }
        };
        let request = self
            .reducer
            .issue_request_with_cause(vec![scene.active_output], cause)
            .unwrap();
        self.phase = Phase::Proposal;
        assert!(
            self.worker
                .try_command(Command::Cycle {
                    snapshot_transaction: TransactionId::from_raw(2 * self.serial),
                    request_transaction: TransactionId::from_raw(2 * self.serial + 1),
                    scene: Box::new(scene),
                    actions: self.actions.clone(),
                    classifications: vec![],
                    launch_origins: vec![],
                    request
                })
                .is_ok()
        );
    }
    pub fn frame(&self) -> Vec<u8> {
        let output = &self.reducer.committed()[0];
        // A workspace can hide some or all of the scene's surfaces.
        for indicator in self.reducer.indicator_publication().indicators {
            eprintln!(
                "WM indicator {} {} {} {}",
                self.epoch, self.serial, indicator.slot, indicator.state_bits
            );
        }
        let mut frame = [34, 26, 22, 255].repeat(WIDTH * HEIGHT);
        for placement in &output.placements {
            let index = self
                .reducer
                .scene()
                .surfaces
                .iter()
                .position(|s| s.surface == placement.surface)
                .unwrap();
            let active = output.focus == Some(placement.surface);
            let r = placement.geometry;
            eprintln!(
                "WM rect {} {} {index} {} {} {} {} {}",
                self.epoch,
                self.serial,
                r.x,
                r.y,
                r.width,
                r.height,
                u8::from(active)
            );
            let clamp = |n: i64, max: usize| n.clamp(0, max as i64) as usize;
            let left = clamp(r.x.into(), WIDTH);
            let top = clamp(r.y.into(), HEIGHT);
            let right = clamp(i64::from(r.x) + i64::from(r.width), WIDTH);
            let bottom = clamp(i64::from(r.y) + i64::from(r.height), HEIGHT);
            for y in top..bottom {
                for x in left..right {
                    // Clip the pixels without moving the title bar or border.
                    let dx = x as i64 - i64::from(r.x);
                    let dy = y as i64 - i64::from(r.y);
                    let edge = dx < 4
                        || i64::from(r.width) - dx <= 4
                        || dy < 4
                        || i64::from(r.height) - dy <= 4;
                    let color = if edge && active {
                        [178, 236, 255, 255]
                    } else if dy < 26 {
                        [65, 50, 43, 255]
                    } else {
                        [
                            [160, 136, 49, 255],
                            [95, 108, 206, 255],
                            [113, 168, 77, 255],
                        ][index]
                    };
                    let i = 4 * (y * WIDTH + x);
                    frame[i..i + 4].copy_from_slice(&color);
                }
            }
        }
        // An empty projection has no rectangle lines to signal completion.
        eprintln!("WM frame {} {} done", self.epoch, self.serial);
        frame
    }
}
