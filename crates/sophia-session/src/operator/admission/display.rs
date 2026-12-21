//! Native presentation never supplies an owner decision. It qualifies the
//! exact pending review or indicator that Session prepared for that decision.
use super::*;
use sophia_backend_live::{LiveSessionNotice, PresentedSessionNotice};

impl AuthenticatedSeat {
    /// Install this notice on the trusted compositor. Repeated polls for one
    /// stage must keep the same request until it is presented or cancelled.
    pub fn pending_notice(&mut self) -> io::Result<LiveSessionNotice> {
        let p = self.pending.as_mut().ok_or_else(denied)?;
        if let Some(notice) = &p.notice {
            return Ok(notice.clone());
        }
        let s = &p.statement;
        let policy = &s.policy;
        let principal = match policy.principal {
            Principal::HumanDevice(id) => format!("Human device {id}"),
            Principal::ConfinedAgent(id) => format!("Agent {id}"),
        };
        let lines = match p.state {
            State::Verified => {
                let purpose = match s.purpose {
                    Purpose::Enroll => "Review enrollment",
                    Purpose::Admit => "Review control",
                };
                let consent = match policy.consent {
                    AssistantConsent::AskEveryTime => "Ask every time",
                    AssistantConsent::AlwaysAllowWhileUnlocked => "Always allow while unlocked",
                };
                let mut lines = vec![
                    format!(
                        "{purpose}  |  {principal}  |  {:?}  |  {:?}",
                        s.desktop, policy.profile
                    ),
                    sophia_factotum::operator::fingerprint(policy.key),
                    format!(
                        "Credential {}  |  Expires at Unix time {}",
                        s.credential, policy.expires_unix
                    ),
                    format!("Consent  |  {consent}"),
                ];
                match s.channel.source() {
                    EnrollmentSource::Launch {
                        principal,
                        namespace,
                        audience,
                    } => {
                        lines.push(format!("Local launch {principal}  |  Namespace {namespace}  |  Audience {audience}"));
                    }
                    EnrollmentSource::Ssh(host) => {
                        use std::fmt::Write;
                        let mut line = String::from("SSH host SHA256 (hex)  |  ");
                        for byte in host {
                            write!(line, "{byte:02x}").expect("format into String");
                        }
                        lines.push(line);
                    }
                }
                if s.purpose == Purpose::Admit {
                    lines.push(format!("This invocation  |  Up to {} ms", s.lease_ms));
                }
                lines.push(match policy.inspection {
                    Some(generation) => format!("Read window layout  |  Generation {generation}"),
                    None => "No window inspection".into(),
                });
                lines.push(format!(
                    "Allowed commands: {}  |  Catalog {}",
                    policy.commands.commands.len(),
                    policy.commands.generation
                ));
                for command in &policy.commands.commands {
                    lines.push(format!("  > {}", command.name));
                }
                lines
            }
            State::AwaitingIndicator => vec![format!(
                "Delegated control  |  {principal}  |  {:?}  |  Pause to stop",
                policy.profile
            )],
            _ => return Err(denied()),
        };
        let notice = LiveSessionNotice::new(lines).ok_or_else(denied)?;
        p.notice = Some(notice.clone());
        Ok(notice)
    }

    /// Start accepting an owner reply only after every head shows the notice.
    /// A lost presentation spends this attempt, even if the same text returns.
    pub fn track_notice(&mut self, shown: PresentedSessionNotice<'_>) -> io::Result<()> {
        let p = self.pending.as_mut().ok_or_else(denied)?;
        if p.coverage.is_some() || !shown.confirms(p.notice.as_ref().ok_or_else(denied)?) {
            return Err(denied());
        }
        p.coverage = Some(shown.track());
        Ok(())
    }

    fn confirm_notice(&self, shown: &PresentedSessionNotice<'_>) -> io::Result<()> {
        let coverage = self
            .pending
            .as_ref()
            .and_then(|p| p.coverage.as_ref())
            .ok_or_else(denied)?;
        shown.continues(coverage).then_some(()).ok_or_else(denied)
    }

    pub fn settle_visible(
        &mut self,
        shown: PresentedSessionNotice<'_>,
        approved: &Statement,
        decision: Decision,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<Option<Indicator>> {
        self.confirm_notice(&shown)?;
        self.settle(approved, decision, lock, catalog)
    }

    pub fn presented_visible(
        &mut self,
        shown: PresentedSessionNotice<'_>,
        indicator: &Indicator,
        inspection: Option<OperatorInspectionSource>,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<OperatorStreams> {
        self.confirm_notice(&shown)?;
        let streams = self.presented(indicator, inspection, lock, catalog)?;
        if let Err(error) = shown.watch().and_then(|watch| indicator.watch(watch)) {
            self.interrupt();
            return Err(error);
        }
        Ok(streams)
    }
}
