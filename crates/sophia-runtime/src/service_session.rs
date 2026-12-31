//! The `session` service, which Session supplies itself: what could be started
//! now, which action is outstanding and how it ends. Session takes each action,
//! asks its question and carries it out. The rules are those of
//! `docs/sophia-service-files.md#session-and-power-actions`.
use std::time::{Duration, Instant};

use sophia_9p::Errno;
use sophia_protocol::service_files::{ActionOutcome, ServiceState, SessionAction, SessionFacts};

/// How long a component must wait after its question was cancelled.
const COOLING: Duration = Duration::from_secs(10);

/// Who submitted an action.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Submitter {
    /// Its connection, and the submission there.
    pub connection: u64,
    pub submission: u64,
    /// The same for every connection of one component.
    pub component: u64,
}

#[derive(Debug)]
struct Outstanding {
    id: u64,
    action: SessionAction,
    component: u64,
    /// The connection and submission to tell, until that reader leaves.
    reader: Option<(u64, u64)>,
    taken: bool,
}

#[derive(Debug)]
pub struct SessionService {
    /// Nothing until Session has said.
    facts: Option<SessionFacts>,
    locked: bool,
    /// Also the target generation: whatever replaces the state changes it.
    revision: u64,
    last_id: u64,
    outstanding: Option<Outstanding>,
    /// The connection, submission and outcome of what ended, until told.
    ended: Vec<(u64, u64, ActionOutcome)>,
    /// The components that may not ask again yet, and until when.
    cooling: Vec<(u64, Instant)>,
}

impl SessionService {
    pub(crate) fn new(locked: bool) -> Self {
        Self {
            facts: None,
            locked,
            revision: 1,
            last_id: 0,
            outstanding: None,
            ended: Vec::new(),
            cooling: Vec::new(),
        }
    }

    /// What Session could start now. Call it as often as convenient: readers
    /// hear only of a change.
    pub fn offer(&mut self, facts: SessionFacts) {
        if self.facts != Some(facts) {
            self.facts = Some(facts);
            self.revision += 1;
        }
    }

    /// The next action for Session to carry out, once.
    pub fn take(&mut self) -> Option<(u64, SessionAction)> {
        let action = self.outstanding.as_mut().filter(|action| !action.taken)?;
        action.taken = true;
        Some((action.id, action.action))
    }

    /// Whether this action still waits for its outcome.
    pub fn outstanding(&self, id: u64) -> bool {
        self.outstanding
            .as_ref()
            .is_some_and(|action| action.id == id)
    }

    /// How a taken action ended. One that has already ended is left as it was.
    pub fn finish(&mut self, id: u64, outcome: ActionOutcome) {
        if self.outstanding(id) {
            self.end(outcome);
        }
    }

    /// The question was cancelled, so its component must wait to ask another.
    pub fn cancel(&mut self, id: u64, now: Instant) {
        if self.outstanding(id) {
            self.cool(now);
            self.end(ActionOutcome::Refused);
        }
    }

    pub(crate) fn current(&self) -> (u64, ServiceState<SessionFacts>) {
        let state = match self.facts {
            Some(facts) if !self.locked => ServiceState::Available(facts),
            _ => ServiceState::Waiting,
        };
        (self.revision, state)
    }

    pub(crate) fn published(&self) -> bool {
        !self.locked
    }

    /// A lock that starts is what `lock` asked for, and cancels a question.
    pub(crate) fn set_locked(&mut self, locked: bool, now: Instant) {
        if self.locked != locked {
            self.locked = locked;
            self.revision += 1;
        }
        if locked {
            match self.outstanding.as_ref().map(|action| action.action) {
                Some(SessionAction::Lock) => self.end(ActionOutcome::Done),
                Some(SessionAction::LogOut) => {
                    self.cool(now);
                    self.end(ActionOutcome::Refused);
                }
                None => {}
            }
        }
    }

    /// Accept one action from a granted reader, or change nothing.
    pub(crate) fn submit(
        &mut self,
        from: Submitter,
        target: u64,
        action: SessionAction,
        now: Instant,
    ) -> Result<(), Errno> {
        let untold = self.ended.iter().any(|ended| ended.0 == from.connection);
        let cooling = action == SessionAction::LogOut
            && self
                .cooling
                .iter()
                .any(|(component, until)| *component == from.component && now < *until);
        if self.outstanding.is_some() || untold || cooling {
            return Err(Errno::EAGAIN);
        }
        let facts = match self.current() {
            (revision, ServiceState::Available(facts)) if revision == target => facts,
            _ => return Err(Errno::ESTALE),
        };
        let offered = match action {
            SessionAction::Lock => facts.can_lock,
            SessionAction::LogOut => facts.can_log_out,
        };
        if !offered {
            return Err(Errno::EINVAL);
        }
        self.last_id += 1;
        self.outstanding = Some(Outstanding {
            id: self.last_id,
            action,
            component: from.component,
            reader: Some((from.connection, from.submission)),
            taken: false,
        });
        Ok(())
    }

    /// Its action is not withdrawn, but nobody is left to hear the result.
    pub(crate) fn reader_ended(&mut self, connection: u64) {
        self.told(connection);
        if let Some(action) = &mut self.outstanding
            && action.reader.is_some_and(|reader| reader.0 == connection)
        {
            action.reader = None;
        }
    }

    /// The submission that has ended and how, until `told`.
    pub(crate) fn result(&self, connection: u64) -> Option<(u64, ActionOutcome)> {
        self.ended
            .iter()
            .find(|ended| ended.0 == connection)
            .map(|ended| (ended.1, ended.2))
    }

    pub(crate) fn told(&mut self, connection: u64) {
        self.ended.retain(|ended| ended.0 != connection);
    }

    fn cool(&mut self, now: Instant) {
        self.cooling.retain(|(_, until)| now < *until);
        if let Some(action) = &self.outstanding {
            self.cooling.push((action.component, now + COOLING));
        }
    }

    fn end(&mut self, outcome: ActionOutcome) {
        if let Some((connection, submission)) = self.outstanding.take().and_then(|a| a.reader) {
            self.ended.push((connection, submission, outcome));
        }
    }
}
