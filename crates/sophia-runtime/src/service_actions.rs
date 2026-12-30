//! The actions of `volume`: which one is outstanding, what it may name and how
//! it ends. Connections and the clock belong to its callers. The rules are
//! those of `docs/sophia-service-files.md#actions`.
use std::time::{Duration, Instant};

use sophia_9p::Errno;
use sophia_protocol::service_files::{
    ActionOutcome, ServiceState, VolumeAction, VolumeChange, VolumeDirection, VolumeEndpoint,
    VolumeFacts,
};

/// How long a provider has to answer.
const ANSWER: Duration = Duration::from_secs(2);

/// What an action's target generation stands for. A level, mute or name is no
/// part of it. A provider's end shows as the loss of every device.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Shape {
    linked: bool,
    endpoints: [(
        Option<u32>,
        [Option<u32>; sophia_protocol::service_files::VOLUME_DEVICES],
    ); 2],
}

impl Shape {
    fn of(facts: &VolumeFacts) -> Self {
        Self {
            linked: facts.linked,
            endpoints: [facts.output, facts.input].map(|endpoint| {
                let ids = endpoint
                    .devices
                    .map(|device| device.map(|device| device.id));
                (endpoint.default_device, ids)
            }),
        }
    }
}

#[derive(Debug)]
struct Outstanding {
    id: u64,
    /// The reader's connection and its submission, until that reader leaves.
    reader: Option<(u64, u64)>,
    action: VolumeAction,
    asked: Instant,
    /// The provider has read it, so the change may happen.
    performed: bool,
}

/// How one submission ended, until its reader has been told.
#[derive(Debug)]
struct Ended {
    reader: u64,
    submission: u64,
    outcome: ActionOutcome,
}

#[derive(Debug)]
pub(crate) struct VolumeActions {
    target: u64,
    shape: Option<Shape>,
    last_id: u64,
    outstanding: Option<Outstanding>,
    /// At most one for each reader, which cannot act again before it is told.
    ended: Vec<Ended>,
}

impl VolumeActions {
    pub(crate) fn new() -> Self {
        Self {
            target: 1,
            shape: None,
            last_id: 0,
            outstanding: None,
            ended: Vec::new(),
        }
    }

    pub(crate) fn target(&self) -> u64 {
        self.target
    }

    /// The state was replaced. Call this for every replacement, so that a device
    /// that left and came back is not mistaken for one that stayed.
    pub(crate) fn track(&mut self, state: &ServiceState<VolumeFacts>) {
        let shape = match state {
            ServiceState::Available(facts) => Some(Shape::of(facts)),
            _ => None,
        };
        if shape != self.shape {
            self.shape = shape;
            self.target += 1;
        }
    }

    /// Accept one action from a granted reader, or change nothing.
    pub(crate) fn submit(
        &mut self,
        reader: (u64, u64),
        target: u64,
        action: VolumeAction,
        state: &ServiceState<VolumeFacts>,
        now: Instant,
    ) -> Result<(), Errno> {
        if self.outstanding.is_some() || self.ended.iter().any(|ended| ended.reader == reader.0) {
            return Err(Errno::EAGAIN);
        }
        let facts = match state {
            ServiceState::Available(facts) if target == self.target => facts,
            _ => return Err(Errno::ESTALE),
        };
        let endpoint = match action.direction {
            VolumeDirection::Output => &facts.output,
            VolumeDirection::Input => &facts.input,
        };
        if !accepts(endpoint, action) {
            return Err(Errno::EINVAL);
        }
        self.last_id += 1;
        self.outstanding = Some(Outstanding {
            id: self.last_id,
            reader: Some(reader),
            action,
            asked: now,
            performed: false,
        });
        Ok(())
    }

    /// The action that the provider has yet to read.
    pub(crate) fn waiting(&self) -> Option<(u64, VolumeAction)> {
        self.outstanding
            .as_ref()
            .filter(|action| !action.performed)
            .map(|action| (action.id, action.action))
    }

    /// The provider is reading it now. From here on it may happen.
    pub(crate) fn performed(&mut self) {
        if let Some(action) = &mut self.outstanding {
            action.performed = true;
        }
    }

    /// The provider's answer. A late or repeated one names nothing outstanding.
    pub(crate) fn answer(&mut self, id: u64, outcome: ActionOutcome) -> Result<(), Errno> {
        if self
            .outstanding
            .as_ref()
            .is_none_or(|action| action.id != id || !action.performed)
        {
            return Err(Errno::ESTALE);
        }
        self.end(outcome);
        Ok(())
    }

    /// A lock withdraws an action that the provider has not read.
    pub(crate) fn locked(&mut self) {
        if self.waiting().is_some() {
            self.end(ActionOutcome::Refused);
        }
    }

    pub(crate) fn provider_ended(&mut self) {
        self.end(ActionOutcome::Unknown);
    }

    pub(crate) fn expire(&mut self, now: Instant) {
        if self.deadline().is_some_and(|at| now >= at) {
            self.end(ActionOutcome::Unknown);
        }
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.outstanding
            .as_ref()
            .map(|action| action.asked + ANSWER)
    }

    /// Its action is not withdrawn, but nobody is left to hear the result.
    pub(crate) fn reader_ended(&mut self, reader: u64) {
        self.ended.retain(|ended| ended.reader != reader);
        if let Some(action) = &mut self.outstanding
            && action.reader.is_some_and(|(epoch, _)| epoch == reader)
        {
            action.reader = None;
        }
    }

    /// The submission that has ended and how, until `told`.
    pub(crate) fn result(&self, reader: u64) -> Option<(u64, ActionOutcome)> {
        self.ended
            .iter()
            .find(|ended| ended.reader == reader)
            .map(|ended| (ended.submission, ended.outcome))
    }

    pub(crate) fn told(&mut self, reader: u64) {
        self.ended.retain(|ended| ended.reader != reader);
    }

    fn end(&mut self, outcome: ActionOutcome) {
        if let Some((reader, submission)) = self.outstanding.take().and_then(|ended| ended.reader) {
            self.ended.push(Ended {
                reader,
                submission,
                outcome,
            });
        }
    }
}

/// Whether the listed device accepts this change. A level or mute is that of the
/// default device.
fn accepts(endpoint: &VolumeEndpoint, action: VolumeAction) -> bool {
    let listed = endpoint
        .devices
        .iter()
        .flatten()
        .any(|device| device.id == action.device);
    let default = endpoint.default_device == Some(action.device);
    listed
        && match action.change {
            VolumeChange::Level(_) => default && endpoint.can_set_level,
            VolumeChange::Muted(_) => default && endpoint.can_set_muted,
            VolumeChange::Default => endpoint.can_set_default,
        }
}
