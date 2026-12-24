//! Simulated coverage for the isolated trial and admission tests.
use crate::operator::OperatorDisplay;
use sophia_backend_live::{
    LiveProductionCpuScene, LiveProductionVisualRuntime,
    session_policy_presentation_fixture::SessionPolicyPresentationFixture,
};
use sophia_engine::HeadlessOutput;
use sophia_protocol::{DeviceId, InputEventKind, InputEventPacket, OutputId, SeatId, Size};
use std::io;

// Supplied local batch for the test owner only. Never derived from a driver record.
pub(super) fn pause(device: u64, pressed: bool) -> InputEventPacket {
    InputEventPacket {
        serial: 1,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(device),
        time_msec: 1,
        kind: InputEventKind::Key {
            keycode: 119,
            pressed,
        },
        global_position: None,
        target_surface: None,
        local_position: None,
    }
}

#[derive(Clone, Copy)]
pub(super) enum DisplayChange {
    Rebind,
    Suspend,
}

pub(super) type ChangeRequest = std::rc::Rc<std::cell::Cell<Option<DisplayChange>>>;

pub(in crate::live_session) struct TrialDisplay {
    runtime: LiveProductionVisualRuntime,
    scene: LiveProductionCpuScene,
    screen: SessionPolicyPresentationFixture,
    outputs: [HeadlessOutput; 2],
    topology: std::num::NonZeroU64,
    pub(super) request: ChangeRequest,
    pub(super) delay: Option<OutputId>,
}

impl OperatorDisplay for TrialDisplay {
    fn set_notice(
        &mut self,
        notice: Option<sophia_backend_live::LiveSessionNotice>,
    ) -> io::Result<()> {
        let showing = notice.is_some();
        self.screen
            .notice(&mut self.runtime, &self.scene, notice)
            .map_err(|e| io::Error::other(e.to_string()))?;
        if showing {
            for out in self.outputs {
                self.screen.simulate_submit(out.id);
                self.screen
                    .simulate_head_completion(&mut self.runtime, out.id, 0);
                if self.screen.presented_notice(&mut self.runtime).is_some() {
                    return Err(io::Error::other("notice presented before completion"));
                }
                if Some(out.id) != self.delay {
                    self.complete_mirror(out.id);
                }
            }
        }
        Ok(())
    }

    fn presented(&mut self) -> Option<sophia_backend_live::PresentedSessionNotice<'_>> {
        if let Some(change) = self.request.get() {
            let mut outputs = self.outputs;
            if matches!(change, DisplayChange::Rebind) {
                outputs[1].id = OutputId::from_raw(3);
            }
            if let Err(error) = self.screen.replace_notice_outputs(
                &mut self.runtime,
                &mut self.scene,
                &outputs,
                matches!(change, DisplayChange::Suspend),
            ) {
                eprintln!("operator_trial display_change=failed reason={error}");
                return None;
            }
            self.topology = self.topology.checked_add(1)?;
            self.outputs = outputs;
            self.request.set(None);
        }
        self.screen.presented_notice(&mut self.runtime)
    }
}

impl TrialDisplay {
    #[cfg(all(test, feature = "operator-trial"))]
    pub(super) fn lock(
        &mut self,
        epoch: sophia_engine::SessionLockEpoch,
    ) -> crate::operator::remote::Cover {
        self.retire_cover(Some(epoch));
        self.coverage()
    }

    #[cfg(test)]
    pub(super) fn retire_cover(&mut self, epoch: Option<sophia_engine::SessionLockEpoch>) {
        let fill = sophia_engine::CompositorRgb8 {
            red: 16,
            green: 32,
            blue: 48,
        };
        let cover = epoch.map(|e| sophia_engine::SessionLockCover::fill(e, fill));
        assert!(
            self.screen
                .lock(&mut self.runtime, &self.scene, cover)
                .unwrap()
        );
        for out in self.outputs {
            self.screen.simulate_submit(out.id);
            self.screen
                .simulate_head_completion(&mut self.runtime, out.id, 0);
            assert!(self.screen.lock_coverage(&self.runtime).is_none());
            self.complete_mirror(out.id);
        }
        assert_eq!(
            self.screen
                .lock_coverage(&self.runtime)
                .map(|(_, c)| c.epoch),
            epoch
        );
    }

    #[cfg(all(test, feature = "operator-trial"))]
    pub(super) fn coverage(&self) -> crate::operator::remote::Cover {
        self.current_cover()
            .expect("fixture did not retire the lock")
    }

    #[cfg(all(test, feature = "operator-trial"))]
    fn current_cover(&self) -> Option<crate::operator::remote::Cover> {
        let (owner, presented) = self.screen.lock_coverage(&self.runtime)?;
        Some(crate::operator::remote::Cover {
            owner: owner.try_into().ok()?,
            topology: self.topology,
            presented,
        })
    }

    pub(super) fn complete_mirror(&mut self, output: OutputId) {
        self.screen
            .simulate_head_completion(&mut self.runtime, output, 1);
    }

    pub(super) fn outputs() -> [HeadlessOutput; 2] {
        [1, 2].map(|id| HeadlessOutput {
            id: OutputId::from_raw(id),
            size: Size {
                width: 1024,
                height: 640,
            },
            scale: 1,
        })
    }

    pub(super) fn try_new() -> Result<Self, Box<dyn std::error::Error>> {
        let outputs = Self::outputs();
        Ok(Self {
            runtime: LiveProductionVisualRuntime::new(&outputs, None)?,
            scene: LiveProductionCpuScene::new(outputs[0].size),
            screen: SessionPolicyPresentationFixture::new(&outputs),
            outputs,
            topology: std::num::NonZeroU64::MIN,
            request: Default::default(),
            delay: None,
        })
    }
}
