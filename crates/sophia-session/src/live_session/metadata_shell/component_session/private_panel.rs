//! Private, default-off. An optional single attempt and a fresh ordinary
//! launch through the same authenticated role owner.

use super::*;
use sophia_protocol::ContentOutputId;
use std::time::{Duration, Instant};

const FIRST_PICTURE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Fault {
    BeforeService,
    AfterChange,
    Observe,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    Trial,
    Rollback,
    Ordinary,
    Disabled,
}

struct Running {
    key: ComponentConnectionKey,
    since: Instant,
    first: Option<(ContentOutputId, u64, u64)>,
    topology: Option<u64>,
    expected: Vec<ContentOutputId>,
    seen: Vec<Option<(ContentOutputId, u64, u64)>>,
}

pub(super) struct Pilot {
    slot: usize,
    fault: Fault,
    rollback: bool,
    stage: Stage,
    active: Option<Running>,
    // Set before reservation, even if the launch itself fails.
    spent: bool,
    #[cfg(feature = "experimental-panel-default")]
    program: Option<std::path::PathBuf>,
}

#[cfg(feature = "experimental-panel-default")]
mod selection;

fn trial_sibling(ordinary: &Path) -> Option<std::path::PathBuf> {
    let mut name = ordinary.file_name()?.to_owned();
    name.push("-panel-trial");
    Some(ordinary.with_file_name(name))
}

impl Pilot {
    #[cfg(feature = "experimental-panel-default")]
    pub(super) fn configured(
        selections: &[ShellComponentConfig],
        policy: ShellContentAdmissionPolicy,
    ) -> Option<Self> {
        // Never interpret the old build digest or rehearsal variables as
        // permission for a byte transfer in a GPU loan build.
        if cfg!(any(
            feature = "experimental-panel-loan",
            feature = "native-pixel-pull"
        )) {
            return None;
        }
        match selection::choose(
            selections,
            policy,
            option_env!("SOPHIA_T533_PANEL_SHA256"),
            crate::namespace_launch::reviewed_programs::ReviewedPrograms::panel,
        ) {
            Ok((slot, program)) => {
                let mut pilot = Self::select(slot, "observe")?;
                pilot.program = Some(program);
                Some(pilot)
            }
            Err(reason) => {
                crate::session_eprintln!(
                    "sophia_panel_trial schema=1 status=refused cause={reason}"
                );
                None
            }
        }
    }

    #[cfg(not(feature = "experimental-panel-default"))]
    pub(super) fn configured(
        selections: &[ShellComponentConfig],
        policy: ShellContentAdmissionPolicy,
    ) -> Option<Self> {
        // Never interpret the old build digest or rehearsal variables as
        // permission for a byte transfer in a GPU loan build.
        if cfg!(any(
            feature = "experimental-panel-loan",
            feature = "native-pixel-pull"
        )) {
            return None;
        }
        if !cfg!(target_os = "linux")
            || option_env!("SOPHIA_T533_DISPOSABLE") != Some("1")
            || !matches!(
                policy,
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true
                }
            )
        {
            return None;
        }
        let mode = std::env::var("SOPHIA_T533_REHEARSAL").ok()?;
        let name = std::env::var("SOPHIA_T533_COMPONENT").ok()?;
        let mut slots = selections.iter().enumerate().filter(|(_, selection)| {
            selection.id == name && selection.role == ShellComponentRole::Bar
        });
        let (slot, _) = slots.next()?;
        if slots.next().is_some() {
            return None;
        }
        Self::select(slot, &mode)
    }

    pub(super) fn select(slot: usize, mode: &str) -> Option<Self> {
        let (fault, rollback) = match mode {
            "before" => (Fault::BeforeService, true),
            "before-control" => (Fault::BeforeService, false),
            "after" => (Fault::AfterChange, true),
            "after-control" => (Fault::AfterChange, false),
            "observe" => (Fault::Observe, true),
            #[cfg(feature = "experimental-resident-transfer")]
            "short" => (Fault::Observe, true),
            _ => return None,
        };
        Some(Self {
            slot,
            fault,
            rollback,
            stage: Stage::Trial,
            active: None,
            spent: false,
            #[cfg(feature = "experimental-panel-default")]
            program: None,
        })
    }

    pub(super) fn selects(&self, slot: usize) -> bool {
        self.slot == slot && self.stage == Stage::Trial && self.active.is_none() && !self.spent
    }

    pub(super) fn take_program(
        &mut self,
        slot: usize,
        _ordinary: &Path,
    ) -> Option<std::path::PathBuf> {
        if !self.selects(slot) {
            return None;
        }
        self.spent = true;
        #[cfg(feature = "experimental-panel-default")]
        {
            self.program.take()
        }
        #[cfg(not(feature = "experimental-panel-default"))]
        {
            trial_sibling(_ordinary)
        }
    }

    pub(super) fn limit_wait(&self, now: Instant, wait: Duration) -> Duration {
        let Some(running) = &self.active else {
            return wait;
        };
        // The trial promises a panel on every bound output. Activity on
        // one must never postpone or cancel the other one's first picture.
        // The ordinary replacement has its own profile and retry policy.
        if self.stage == Stage::Trial
            && running.topology.is_some()
            && running.seen.iter().all(Option::is_some)
        {
            return wait;
        }
        wait.min(FIRST_PICTURE.saturating_sub(now.saturating_duration_since(running.since)))
    }

    /// Check after collecting this turn's presentations. A late ordinary
    /// panel keeps running under ordinary supervision.
    fn expire_start(&mut self, now: Instant) -> bool {
        if !self.limit_wait(now, FIRST_PICTURE).is_zero() {
            return false;
        }
        let stop_trial = self.stage == Stage::Trial;
        self.fail("first_picture_timeout");
        stop_trial
    }

    pub(super) fn started(
        &mut self,
        slot: usize,
        key: Option<ComponentConnectionKey>,
        now: Instant,
    ) {
        if self.slot != slot || !matches!(self.stage, Stage::Trial | Stage::Rollback) {
            return;
        }
        let Some(key) = key else {
            self.fail("launch");
            return;
        };
        let action = if self.stage == Stage::Trial {
            "start"
        } else {
            "rollback"
        };
        self.active = Some(Running {
            key,
            since: now,
            first: None,
            topology: None,
            expected: Vec::new(),
            seen: Vec::new(),
        });
        let transport = if self.stage == Stage::Trial {
            "session_owned"
        } else {
            "ordinary"
        };
        crate::session_eprintln!(
            "sophia_panel_trial schema=1 status={action} transport={transport} slot={slot} connection_epoch={} content_grant_epoch={}",
            key.grant.connection_epoch,
            key.grant.content_grant_epoch
        );
    }

    fn key(&self) -> Option<ComponentConnectionKey> {
        self.active.as_ref().map(|attempt| attempt.key)
    }

    // Retire the exact attempt before the normal supervisor signals or reaps it.
    // A duplicate exit, timeout or late feedback cannot start another rollback.
    pub(super) fn fail(&mut self, cause: &'static str) {
        // Spending the trial never spends a retry of the ordinary component.
        // A known panel which dies before its first picture gets the same
        // retry policy as one which dies after it.
        let next = match (self.stage, self.rollback) {
            (Stage::Trial, true) => Stage::Rollback,
            (Stage::Trial, false) => Stage::Disabled,
            _ => Stage::Ordinary,
        };
        crate::session_eprintln!(
            "sophia_panel_trial schema=1 status=cause slot={} stage={:?} cause={cause} next={next:?} connection_epoch={}",
            self.slot,
            self.stage,
            self.key().map_or(0, |k| k.grant.connection_epoch)
        );
        self.stage = next;
        self.active = None;
    }

    fn before(&mut self, key: ComponentConnectionKey) -> bool {
        if self.stage == Stage::Trial
            && self.fault == Fault::BeforeService
            && self.key() == Some(key)
        {
            self.fail("before_service");
            return true;
        }
        false
    }

    // Tie the start clock to the actual grant, before considering reports.
    // A hotplug, a scale change or an output replacement spends the trial.
    fn bind_outputs(
        &mut self,
        generation: u64,
        mut ids: impl ExactSizeIterator<Item = ContentOutputId>,
    ) -> bool {
        let Some(running) = self.active.as_mut() else {
            return false;
        };
        if let Some(old) = running.topology {
            return old == generation && ids.eq(running.expected.iter().copied());
        }
        if generation == 0 || !matches!(ids.len(), 1 | 2) {
            return false;
        }
        let expected: Vec<_> = ids.by_ref().collect();
        if expected.iter().any(|id| id.id == 0 || id.generation == 0)
            || matches!(expected.as_slice(), [a,b] if a.id == b.id)
        {
            return false;
        }
        running.topology = Some(generation);
        running.seen = vec![None; expected.len()];
        running.expected = expected;
        true
    }

    // Match both the process grant and output incarnation. A second monitor's
    // first picture, or a second report of the same frame, is not a change.
    fn shown(&mut self, key: ComponentConnectionKey, picture: (ContentOutputId, u64, u64)) -> bool {
        let Some(running) = self.active.as_mut().filter(|active| active.key == key) else {
            return false;
        };
        let (output, candidate, epoch) = picture;
        let mut completed = false;
        if self.stage == Stage::Trial {
            let Some(index) = running.expected.iter().position(|id| *id == output) else {
                return false;
            };
            let old = running.seen[index].replace(picture);
            completed = old.is_none() && running.seen.iter().all(Option::is_some);
            if old != Some(picture) && self.fault == Fault::Observe {
                crate::session_eprintln!(
                    "sophia_panel_trial schema=1 status=visible connection_epoch={} output={} output_generation={} candidate={candidate} presentation_epoch={epoch}",
                    key.grant.connection_epoch,
                    output.id,
                    output.generation
                );
            }
        }
        let status = match running.first {
            None => {
                running.first = Some(picture);
                Some("shown")
            }
            Some((first, generation, previous))
                if self.fault == Fault::AfterChange
                    && first == output
                    && candidate != generation
                    && epoch > previous =>
            {
                Some("changed")
            }
            Some(_) => None,
        };
        if let Some(status) = status {
            crate::session_eprintln!(
                "sophia_panel_trial schema=1 status={status} slot={} stage={:?} connection_epoch={} content_grant_epoch={} output={} output_generation={} candidate={candidate} presentation_epoch={epoch}",
                self.slot,
                self.stage,
                key.grant.connection_epoch,
                key.grant.content_grant_epoch,
                output.id,
                output.generation
            );
        }
        // Only the last missing incarnation completes this set. The first
        // picture remains a separate record even for a single output.
        if cfg!(feature = "experimental-panel-default") && completed {
            crate::session_eprintln!(
                "sophia_panel_trial schema=1 status=all_shown slot={} connection_epoch={} content_grant_epoch={} outputs={} topology={}",
                self.slot,
                key.grant.connection_epoch,
                key.grant.content_grant_epoch,
                running.seen.len(),
                running.topology.unwrap_or_default()
            );
        }
        if self.stage == Stage::Rollback {
            self.stage = Stage::Ordinary;
            self.active = None;
        } else if status == Some("changed") {
            self.fail("after_change");
            return true;
        }
        false
    }
}

impl ShellComponentSession {
    pub(super) fn pilot_blocked(&self, slot: usize) -> bool {
        self.pilot
            .as_ref()
            .is_some_and(|pilot| pilot.slot == slot && pilot.stage == Stage::Disabled)
    }

    pub(super) fn fail_before_service(&mut self, key: ComponentConnectionKey) -> Result<bool> {
        if self.pilot.as_mut().is_some_and(|pilot| pilot.before(key)) {
            self.stop(key)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// The presentation owner can stop every component before its new
    /// output facts reach the wire. Save context only, without any IO.
    pub(in crate::live_session) fn note_panel_pause(&mut self, reason: &'static str) {
        if let Some(pilot) = &self.pilot
            && pilot.stage == Stage::Trial
            && let Some(key) = pilot.key()
        {
            self.processes.note_trial_pause(key, reason);
        }
    }

    pub(super) fn service_pilot(&mut self, now: Instant) -> Result<()> {
        let Some(pilot) = &mut self.pilot else {
            return Ok(());
        };
        let Some(key) = pilot.key() else {
            return Ok(());
        };
        if self.processes.attempt(key.slot) != Some(key)
            || self.processes.phase(key)? == ComponentConnectionPhase::Revoked
        {
            pilot.fail(
                self.processes
                    .connections()
                    .trial_cause(key)
                    .unwrap_or("attempt_ended"),
            );
            return Ok(());
        }
        if pilot.stage == Stage::Trial
            && let Some((generation, facts)) = self.processes.connections().trial_facts(key)
            && generation != 0
            && !pilot.bind_outputs(generation, facts.iter().map(|f| f.output))
        {
            pilot.fail("outputs_changed");
            return self.stop(key);
        }
        if let Some(Ready {
            key: active,
            service: ShellComponentService::Bar(bar),
        }) = &self.ready[key.slot]
            && *active == key
            && bar
                .content
                .shown_pictures(key.grant)
                .any(|picture| pilot.shown(key, picture))
        {
            return self.stop(key);
        }
        if pilot.expire_start(now) {
            self.stop(key)?;
        }
        Ok(())
    }
}

#[path = "../../../../tests/support/private_panel.rs"]
mod tests;
