//! One owner-selected local Assistant. The launcher provides the stable
//! registration and rights. Session supplies the live generations.
use super::*;
use serde::Deserialize;
use sophia_protocol::{ControlCommand, control_session_operation, validate_control_name};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    version: u8,
    owner: NonZeroU64,
    authority: NonZeroU64,
    agent: NonZeroU64,
    key: String,
    expires_unix: u64,
    principal: NonZeroU64,
    namespace: NonZeroU64,
    audience: NonZeroU64,
    commands: Vec<String>,
    #[serde(default)]
    inspection: bool,
    #[serde(default = "ask")]
    consent: String,
    demo: Option<Demo>,
}

/// Instead of commands and inspection, these steps in this application.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Demo {
    recipe: String,
    size: (i32, i32),
    click: (i32, i32),
}

fn ask() -> String {
    "AskEveryTime".into()
}

/// The launcher consumes this selection once, after an independent local
/// choice. It carries no admission rights and is never sent to the agent.
pub(crate) struct AssistantSelection {
    selection: Selection,
    key: [u8; 32],
    consent: AssistantConsent,
    demo: Option<DemoSteps>,
}

impl CheckpointCustodian {
    /// Before handoff, read a protected selection for a new principal. The
    /// launcher chooses the descriptor outside the Session sandbox.
    pub fn select_assistant(&mut self, file: File) -> io::Result<()> {
        let intent = self.scope.read_assistant(file)?;
        let principal = intent.principal();
        let source = intent.source();
        let selected = self.selected.as_ref().ok_or_else(denied)?;
        let count = selected.len();
        if count >= MAX_ENROLLED
            || selected.iter().any(|prior| {
                prior.principal() == principal
                    || prior.key == intent.key
                    || prior.source() == source
            })
        {
            return Err(denied());
        }
        if self.expected.is_some() {
            let snapshot = self.restored_snapshot()?;
            if snapshot.records.len() + count >= MAX_ENROLLED
                || !source.available_to(principal, &snapshot.records)
                || snapshot
                    .records
                    .iter()
                    .any(|r| r.policy.principal == principal || r.policy.key == intent.key)
                || snapshot
                    .retired
                    .iter()
                    .any(|(key, id)| *key == intent.key || *id == principal)
            {
                return Err(denied());
            }
        }
        self.selected.as_mut().ok_or_else(denied)?.push(intent);
        Ok(())
    }

    /// Transfer all selected enrollments to a single private console.
    /// Pass its Session endpoint only to this custodian's run_session.
    pub fn assistant_presenter(&mut self) -> io::Result<(OwnerPresenter, UnixStream)> {
        if self.scope.desktop != Desktop::Personal {
            return Err(denied());
        }
        let (mut presenter, session) = OwnerPresenter::pair()?;
        presenter.selected = self.selected.take().ok_or_else(denied)?;
        Ok((presenter, session))
    }
}

impl CheckpointScope {
    pub(crate) fn read_assistant(self, file: File) -> io::Result<AssistantSelection> {
        if self.desktop != Desktop::Personal {
            return Err(denied());
        }
        let s: Selection = protected_object(file, 4096)?;
        if s.version != 1
            || s.owner != self.owner
            || s.authority != self.authority
            || (s.commands.is_empty() && !s.inspection) != s.demo.is_some()
            || !display::reviewable_commands(&s.commands)
            || s.commands.windows(2).any(|pair| pair[0] >= pair[1])
            || s.commands
                .iter()
                .any(|name| validate_control_name(name).is_err() || control_session_operation(name))
        {
            return Err(denied());
        }
        let consent = match s.consent.as_str() {
            "AskEveryTime" => AssistantConsent::AskEveryTime,
            "AlwaysAllowWhileUnlocked" => AssistantConsent::AlwaysAllowWhileUnlocked,
            _ => return Err(denied()),
        };
        let demo = match &s.demo {
            Some(demo) => Some(DemoSteps {
                recipe: RecipeName::new(&demo.recipe).ok_or_else(denied)?,
                size: demo.size,
                click: demo.click,
            }),
            None => None,
        };
        Instant::now()
            .checked_add(remaining(s.expires_unix)?)
            .ok_or_else(denied)?;
        let key = sophia_factotum::operator::enrollment_key(&s.key).ok_or_else(denied)?;
        Ok(AssistantSelection {
            selection: s,
            key,
            consent,
            demo,
        })
    }
}

impl AssistantSelection {
    pub(super) fn signer_policy(&self) -> io::Result<(Policy, EnrollmentSource)> {
        // New enrollment binds only the permission. Session assigns both generations.
        self.resolve(1, self.selection.inspection.then_some(NonZeroU64::MIN))
    }

    pub(crate) fn principal(&self) -> Principal {
        Principal::ConfinedAgent(self.selection.agent)
    }

    fn source(&self) -> EnrollmentSource {
        EnrollmentSource::Launch {
            principal: self.selection.principal.get(),
            namespace: self.selection.namespace.get(),
            audience: self.selection.audience.get(),
        }
    }

    pub(crate) fn resolve(
        &self,
        catalog: u64,
        inspection: Option<NonZeroU64>,
    ) -> io::Result<(Policy, EnrollmentSource)> {
        let source = self.source();
        let s = &self.selection;
        if s.inspection != inspection.is_some() {
            return Err(denied());
        }
        let policy = Policy {
            principal: self.principal(),
            key: self.key,
            expires_unix: s.expires_unix,
            profile: if self.demo.is_some() {
                OperatorProfile::Isolated
            } else {
                OperatorProfile::Assistant
            },
            consent: self.consent,
            commands: ControlCatalog {
                generation: catalog,
                commands: s
                    .commands
                    .iter()
                    .cloned()
                    .map(|name| ControlCommand {
                        owner: ControlOwner::Policy,
                        name,
                    })
                    .collect(),
            },
            inspection,
            window_access: self.demo.map(WindowAccess::Demo),
            desktop_access: None,
        };
        if !policy.eligible(Desktop::Personal) {
            return Err(denied());
        }
        Ok((policy, source))
    }
}
