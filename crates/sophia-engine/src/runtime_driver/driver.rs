use crate::prelude::*;
use crate::{EngineError, HeadlessEngine, LastCommittedLayout, SessionTickReport};

use super::adapter::{HeadlessRuntimeAdapter, RuntimeDriverAdapter};
use super::observation::runtime_observation_from_session_tick_report;
use super::types::{HeadlessSessionDriverReport, HeadlessSessionDriverTick};

#[derive(Clone, Debug, Default)]
pub struct HeadlessSessionDriver {
    engine: HeadlessEngine,
    runtime: SessionRuntimeLoop,
    last_committed: LastCommittedLayout,
}

impl HeadlessSessionDriver {
    pub fn new(engine: HeadlessEngine) -> Self {
        Self {
            engine,
            runtime: SessionRuntimeLoop::default(),
            last_committed: LastCommittedLayout::default(),
        }
    }

    pub fn runtime_state(&self) -> &SessionRuntimeState {
        self.runtime.state()
    }

    pub fn last_committed(&self) -> &LastCommittedLayout {
        &self.last_committed
    }

    pub fn run_tick(
        &mut self,
        request: HeadlessSessionDriverTick,
    ) -> Result<HeadlessSessionDriverReport, EngineError> {
        let output = request.output;
        let frame_serial = request.frame_serial;
        let mut adapter = HeadlessRuntimeAdapter::new(request);
        self.run_with_adapter(output, frame_serial, &mut adapter)
    }

    pub fn run_with_adapter(
        &mut self,
        output: OutputId,
        frame_serial: u64,
        adapter: &mut impl RuntimeDriverAdapter,
    ) -> Result<HeadlessSessionDriverReport, EngineError> {
        let executor = HeadlessSessionCommandExecutor {
            engine: &self.engine,
            runtime: &mut self.runtime,
            last_committed: &mut self.last_committed,
            output,
            frame_serial,
            adapter,
            events: Vec::new(),
            runtime_commands: Vec::new(),
            pending_commands: Vec::new(),
            session_tick: None,
        };
        executor.run()
    }
}

struct HeadlessSessionCommandExecutor<'a> {
    engine: &'a HeadlessEngine,
    runtime: &'a mut SessionRuntimeLoop,
    last_committed: &'a mut LastCommittedLayout,
    output: OutputId,
    frame_serial: u64,
    adapter: &'a mut dyn RuntimeDriverAdapter,
    events: Vec<sophia_runtime::SessionRuntimeEvent>,
    runtime_commands: Vec<SessionRuntimeCommand>,
    pending_commands: Vec<SessionRuntimeCommand>,
    session_tick: Option<SessionTickReport>,
}

impl HeadlessSessionCommandExecutor<'_> {
    fn run(mut self) -> Result<HeadlessSessionDriverReport, EngineError> {
        self.observe([SessionRuntimeObservation::TickStarted])?;

        while let Some(command) = self.pending_commands.pop() {
            match command {
                SessionRuntimeCommand::None => {}
                SessionRuntimeCommand::PollXEvents => {
                    let observations = self.adapter.poll_x_observations()?;
                    self.observe(observations)?;
                }
                SessionRuntimeCommand::RequestWmLayout => {
                    let observation = self.adapter.request_wm_layout()?;
                    self.observe([observation])?;
                }
                SessionRuntimeCommand::ScheduleFrame => {
                    let observation = self.adapter.schedule_frame(self.frame_serial)?;
                    self.observe([observation])?;
                }
                SessionRuntimeCommand::RenderFrame { frame_serial } => {
                    let report = self.adapter.render_frame(
                        self.engine,
                        self.output,
                        frame_serial,
                        self.last_committed,
                    )?;
                    let observation = runtime_observation_from_session_tick_report(&report);
                    self.session_tick = Some(report);
                    self.observe([observation])?;
                }
                SessionRuntimeCommand::SubmitScanout { frame_serial } => {
                    let observation = self.adapter.submit_scanout(frame_serial)?;
                    self.observe([observation])?;
                }
                SessionRuntimeCommand::DrainPortalCommands => {
                    let observation = self.adapter.drain_portal_commands()?;
                    self.observe([observation])?;
                }
                SessionRuntimeCommand::PresentChrome => {
                    let observation = self.adapter.present_chrome()?;
                    self.observe([observation])?;
                }
                SessionRuntimeCommand::RestartWindowManager => break,
            }
        }

        Ok(HeadlessSessionDriverReport {
            runtime_state: self.runtime.state().clone(),
            runtime_commands: self.runtime_commands,
            session_tick: self.session_tick,
            cached_layers: self.last_committed.layers().len(),
        })
    }

    fn observe(
        &mut self,
        observations: impl IntoIterator<Item = SessionRuntimeObservation>,
    ) -> Result<(), EngineError> {
        // Validate the entire intake before changing runtime state, including bursts
        // that span multiple authority batches.
        for observation in observations {
            self.events.push(
                sophia_runtime::session_runtime_event_from_observation(observation)
                    .map_err(EngineError::RuntimeObservation)?,
            );
        }
        let first_command = self.runtime_commands.len();
        self.runtime
            .step_into(self.events.drain(..), &mut self.runtime_commands);
        self.pending_commands
            .extend(self.runtime_commands[first_command..].iter().rev().copied());
        Ok(())
    }
}
