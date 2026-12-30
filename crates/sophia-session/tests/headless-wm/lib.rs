//! Exercise Session's WM worker without a seat, X server or renderer.
//! Only the scene and the decision to accept a configuration are supplied.
// The worker's own unit tests run in Session, which owns its native fixtures.
#![cfg(all(target_os = "macos", feature = "private-wm", not(test)))]

use sha2::{Digest, Sha256};
use sophia_protocol::*;

// Compile Session's own modules here so its native dependencies stay out of
// the launch tests. The private worker also serves commands outside this trial.
#[path = "../../src/live_session"]
mod live_session {
    #[expect(dead_code, reason = "only the worker's event sender is needed here")]
    mod session_sender;
    use session_sender::SessionSender;
    #[expect(
        dead_code,
        reason = "the full worker also serves native wake and presentation commands"
    )]
    mod policy_transport_worker;

    use super::*;
    use policy_transport_worker::{
        PolicyFilesystemQids, PolicyTransportCommand as Command, PolicyTransportEvent as Event,
        PolicyTransportWorker,
    };
    use sophia_engine::PolicyProjectionReducer;
    use sophia_runtime::authenticated_files::FileAuthenticationFactory;
    use std::os::unix::net::UnixStream;

    #[path = "../../tests/headless-wm/interactive.rs"]
    pub mod interactive;

    pub struct Desktop {
        qids: PolicyFilesystemQids,
        reducer: PolicyProjectionReducer,
    }

    impl Desktop {
        pub fn new(scene: PolicySceneSnapshot) -> Self {
            Self {
                qids: PolicyFilesystemQids::new(),
                reducer: PolicyProjectionReducer::new(scene).unwrap(),
            }
        }

        // Retain the same owner and qid allocator across supervised restarts.
        pub fn start(
            &mut self,
            stream: UnixStream,
            epoch: u64,
            policy: &[u8],
            authentication: Box<dyn FileAuthenticationFactory>,
        ) -> Run<'_> {
            self.reducer.connect(epoch).unwrap();
            let worker = PolicyTransportWorker::new_private_files(
                stream,
                wm_files::WmFileLimits {
                    capability_ceiling: CAPS,
                    profile_required: true,
                },
                self.qids.clone(),
                identity(epoch, policy),
                authentication,
                Some(policy.into()),
                None,
            )
            .unwrap();
            Run {
                desktop: self,
                worker,
                epoch,
                phase: Phase::Admission,
            }
        }
    }

    #[derive(PartialEq, Debug)]
    enum Phase {
        Admission,
        Configuration,
        Ready,
        Proposal,
        Outcome,
        Saving,
        Done,
    }

    pub struct Run<'a> {
        desktop: &'a mut Desktop,
        worker: PolicyTransportWorker,
        epoch: u64,
        phase: Phase,
    }

    impl Run<'_> {
        // Yield between turns so the same thread can drive Factotum.
        pub fn poll(&mut self) -> bool {
            let Some(event) = self.worker.try_event().expect("WM worker disconnected") else {
                return self.phase == Phase::Done;
            };
            let reducer = &mut self.desktop.reducer;
            let command = match event {
                Event::Failed(error) => panic!("WM worker: {error}"),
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
                    assert_eq!(configuration.connection_epoch, self.epoch);
                    reducer
                        .admit_policy_generation(configuration.generation)
                        .unwrap();
                    self.phase = Phase::Ready;
                    Command::ConfigurationOutcome {
                        transaction,
                        generation: configuration.generation,
                        outcome: PolicyProjectionOutcome::Committed,
                    }
                }
                Event::ReadyForCycle { capabilities } => {
                    assert_eq!(capabilities, CAPS);
                    if self.phase == Phase::Outcome {
                        self.phase = Phase::Done;
                        return true;
                    }
                    assert_eq!(self.phase, Phase::Ready);
                    let scene = reducer.scene().clone();
                    let request = reducer.issue_request(vec![scene.active_output]).unwrap();
                    self.phase = Phase::Proposal;
                    Command::Cycle {
                        snapshot_transaction: TransactionId::from_raw(100),
                        request_transaction: TransactionId::from_raw(101),
                        scene: Box::new(scene),
                        actions: vec![],
                        classifications: vec![],
                        launch_origins: vec![],
                        request,
                    }
                }
                Event::Projection(proposal) => {
                    assert_eq!(self.phase, Phase::Proposal);
                    let serial = reducer.commit_serial();
                    let before = reducer.scene().surfaces[0].geometry;
                    let staged = reducer.stage_proposal(&proposal).unwrap();
                    assert_eq!(serial, reducer.commit_serial());
                    let outcome = reducer.commit_staged(staged);
                    assert_eq!(outcome, PolicyProjectionOutcome::Committed);
                    assert_eq!(reducer.commit_serial(), serial + 1);
                    let outputs = reducer.committed();
                    assert_eq!(outputs.len(), 1);
                    let surface = &reducer.scene().surfaces[0];
                    assert_eq!(outputs[0].focus, Some(surface.surface));
                    assert_eq!(outputs[0].placements.len(), 1);
                    let placement = &outputs[0].placements[0];
                    assert_eq!(placement.surface, surface.surface);
                    assert_eq!(placement.geometry, surface.geometry);
                    assert_eq!(placement.geometry.width, before.width / 2);
                    assert_eq!(
                        reducer.stage_proposal(&proposal),
                        Err(PolicyProjectionOutcome::RejectedStale)
                    );
                    assert_eq!(reducer.commit_serial(), serial + 1);
                    self.phase = Phase::Outcome;
                    Command::ProjectionOutcome {
                        transaction: proposal.transaction,
                        request_id: proposal.request_id,
                        scene_generation: proposal.base_generation,
                        outcome,
                        expect_session_operation: false,
                    }
                }
                Event::Dirty(_) | Event::SessionOperation { .. } => panic!("unexpected WM request"),
            };
            assert!(self.worker.try_command(command).is_ok());
            false
        }
    }

    impl Drop for Run<'_> {
        fn drop(&mut self) {
            self.desktop.reducer.disconnect(self.epoch);
        }
    }
}

pub use live_session::{Desktop, Run, interactive};
pub const CAPS: u64 = SOPHIA_WM_CAPABILITY_CONFIGURATION
    | SOPHIA_WM_CAPABILITY_CHROME
    | SOPHIA_WM_CAPABILITY_PROFILE_ACTIVATION;

pub fn identity(epoch: u64, policy: &[u8]) -> PolicyProfileIdentity {
    PolicyProfileIdentity::new(epoch, 1, Sha256::digest(policy).into()).unwrap()
}
