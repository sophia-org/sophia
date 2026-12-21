//! Single-use launch in the disposable installation. Session owns the
//! process after startup, even if the peer never reads its result.
use super::*;
use crate::namespace_launch::ApplicationProcessEvent;
use sophia_9p_authority::desktop::LaunchOutcome;

pub(super) struct Launch {
    control: LaunchControl,
    generation: NonZeroU64,
    preparing: Option<ManagedSessionChild>,
    started: bool,
}

impl Launch {
    pub(super) fn open(streams: OperatorStreams) -> TrialResult<(Self, Event)> {
        require(
            streams.commands.is_none() && streams.inspection.is_none() && streams.input.is_none(),
            "unexpected launch authority",
        )?;
        let grant = streams.desktop.ok_or("missing launch grant")?;
        let generation = grant.generation();
        let (control, stream) = grant.open_launch()?;
        Ok((
            Self {
                control,
                generation,
                preparing: None,
                started: false,
            },
            Event::Application(stream),
        ))
    }

    pub(super) fn turn(
        &mut self,
        config: &PersistentXtermSessionConfig,
        turn: &mut ApplicationLaunchTurn<'_>,
        children: &mut Vec<ManagedSessionChild>,
    ) -> TrialResult {
        self.control.turn(|| {
            if children.len() >= crate::session_actions::SESSION_ACTION_APPLICATION_CAPACITY
                || children.try_reserve(1).is_err()
            {
                self.preparing.take();
                return Some(LaunchOutcome::Failed);
            }
            if let Err(error) = turn.advance_launch_witness(config, &mut self.preparing) {
                self.preparing.take();
                return Some(if error.kind() == std::io::ErrorKind::PermissionDenied {
                    LaunchOutcome::Denied
                } else {
                    LaunchOutcome::Failed
                });
            }
            // Poll only inside this lease. A revoked preparation cannot reach exec.
            let child = self.preparing.as_mut().expect("prepared launch");
            let event = child.poll(turn.authentication, turn.wake.clone(), Instant::now())?;
            let child = self.preparing.take().expect("polled launch");
            if matches!(event, ApplicationProcessEvent::Started { .. }) {
                children.push(child);
                self.started = true;
                eprintln!(
                    "operator_trial launch=started grant={} application=launchproof",
                    self.generation
                );
                Some(LaunchOutcome::Started)
            } else {
                Some(LaunchOutcome::Failed)
            }
        })?;
        Ok(())
    }

    pub(super) fn finish(self) -> TrialResult {
        require(self.started, "launch never started")?;
        Ok(())
    }
}
