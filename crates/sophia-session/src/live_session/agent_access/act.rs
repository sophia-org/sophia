//! What an agent with the whole desktop does beside input and launches: the
//! window manager's named actions, and closing one of the windows it sees.
use super::*;
use sophia_protocol::ControlOutcome;
use sophia_runtime::ControlTicket;

/// How long an action may wait for the window manager.
const ACT_LIMIT: Duration = Duration::from_secs(2);

/// An action that the window manager has not answered yet.
pub(super) struct Acting {
    grant: Grant,
    ticket: ControlTicket,
}

impl Acting {
    /// It never happens, unless the window manager has it already.
    pub(super) fn cancel(&self) {
        if !self.ticket.dispatched() {
            self.ticket.finish(ControlOutcome::Denied);
        }
    }
}

/// What the owner is to do now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::live_session) enum Act<'a> {
    Policy(&'a str),
    Close(SurfaceId),
}

/// What it did with that.
pub(in crate::live_session) enum Handed {
    /// The window manager answers on this ticket.
    Waits(ControlTicket),
    Done,
    /// The window manager has no such action.
    Unknown,
}

impl AgentAccess {
    /// Right after `turn`, which ends access for a lock, the seat and the time.
    /// `focused` is the seat's focus now, whether a scene shows it or not.
    pub(in crate::live_session) fn act(
        &mut self,
        focused: Option<SurfaceId>,
        windows: &NativeWindows,
        hand_on: impl FnOnce(Act<'_>) -> Result<Handed, String>,
    ) {
        let never = &self.settings.never;
        let mut targets = windows.targets();
        let kept = targets.any(|(recipe, target)| {
            focused == Some(target.surface) && never.contains(recipe)
        });
        let Some(on) = &mut self.on else { return };
        on.kept = kept;
        self.settle();
        let over = self.interrupted || self.over();
        let Some(on) = self.on.as_mut().filter(|on| !over && on.acting.is_none()) else {
            return;
        };
        if on.paced.is_some_and(|at| at.elapsed() < PACE) {
            return;
        }
        let Some((grant, asked)) = on.service.take_act() else {
            return;
        };
        on.paced = Some(Instant::now());
        // Only of windows that it sees. A name of any other gives one answer.
        let window = |name: &str| {
            let mut windows = on.windows.iter();
            let (surface, _) = windows.find(|(_, (_, shared))| shared.window.name() == name)?;
            Some(*surface)
        };
        let act = match asked.split_once(' ') {
            Some(("policy", name)) => Some(Act::Policy(name)),
            Some(("close", name)) => window(name).map(Act::Close),
            _ => None,
        };
        let line = match act {
            Some(Act::Policy(name)) => format!("action name={name}"),
            Some(Act::Close(_)) => format!("close window={}", &asked["close ".len()..]),
            // The agent's own text stays out of the log.
            None => "action".into(),
        };
        let quiet = self.touched.is_none_or(|at| at.elapsed() >= QUIET);
        let busy = !quiet || (kept && matches!(act, Some(Act::Policy(_))));
        let (result, line) = match act {
            None => (
                Launched::NotListed,
                "action refused reason=not-listed".into(),
            ),
            // Why is not said. A window that is kept from the agent looks the
            // same to it as a person who types.
            Some(_) if busy => (Launched::Busy, "action refused reason=busy".into()),
            Some(_) if !on.service.may_launch(grant) => {
                (Launched::Failed, "action refused reason=ended".into())
            }
            Some(act) => match hand_on(act) {
                Ok(Handed::Waits(ticket)) => {
                    on.acting = Some(Acting { grant, ticket });
                    return self.log(&line);
                }
                Ok(Handed::Done) => (Launched::Done, line),
                Ok(Handed::Unknown) => {
                    let line = "action refused reason=not-listed".into();
                    (Launched::NotListed, line)
                }
                Err(error) => (Launched::Failed, format!("action failed error={error}")),
            },
        };
        on.service.acted(grant, result);
        if result == Launched::Done {
            self.log(&line);
        } else {
            self.refused(&line);
        }
    }

    /// The window manager's answer, or the end of waiting for it.
    fn settle(&mut self) {
        let Some(on) = &mut self.on else { return };
        let Some(Acting { grant, ticket }) = on.acting.take() else {
            return;
        };
        let late = ticket.received.elapsed() >= ACT_LIMIT;
        let acting = Acting { grant, ticket };
        // The focus may have come to a kept window since.
        if late || on.kept {
            acting.cancel();
        }
        let result = match acting.ticket.outcome() {
            Some(
                ControlOutcome::Committed | ControlOutcome::Completed | ControlOutcome::Unchanged,
            ) => Launched::Done,
            // Cancelled here or by the person's input, or the queue was full.
            Some(ControlOutcome::Denied | ControlOutcome::Overloaded) => Launched::Busy,
            Some(_) => Launched::Failed,
            // It has it, and may still do it.
            None if late => Launched::Failed,
            None => {
                on.acting = Some(acting);
                return;
            }
        };
        on.service.acted(grant, result);
        match result {
            Launched::Done => self.log("action done"),
            Launched::Busy => self.refused("action refused reason=busy"),
            _ => self.refused("action failed"),
        }
    }
}
