//! Native presentation never supplies an owner decision. It qualifies the
//! exact pending review or indicator that Session prepared for that decision.
use super::*;
use sophia_backend_live::{LiveSessionNotice, PresentedSessionNotice};

pub(crate) trait OperatorDisplay {
    fn set_notice(&mut self, notice: Option<LiveSessionNotice>) -> io::Result<()>;
    fn presented(&mut self) -> Option<PresentedSessionNotice<'_>>;
}

const COMMAND_PREFIX: &str = "  > ";

pub(super) fn reviewable_commands(names: &[String]) -> bool {
    // Personal admission uses nine lines before counting individual commands.
    names.len() + 9 <= LiveSessionNotice::MAX_LINES
        && names
            .iter()
            .all(|name| COMMAND_PREFIX.len() + name.len() <= sophia_protocol::MAX_CHROME_LABEL_LEN)
}

impl AuthenticatedSeat {
    pub(crate) fn needs_notice(&self) -> bool {
        self.unavailable_notice()
            || self
                .button
                .as_ref()
                .is_some_and(owner::Button::release_cue_due)
            || self.holder.is_some()
            || self
                .pending
                .as_ref()
                .is_some_and(|p| matches!(p.state, State::Verified | State::AwaitingIndicator))
    }

    /// Queue each stage once. Wait for initial coverage, then require it on
    /// every turn, including turns with no messages from the trusted owner.
    pub(crate) fn present_on<'a>(
        &mut self,
        screen: &'a mut dyn OperatorDisplay,
    ) -> io::Result<Option<PresentedSessionNotice<'a>>> {
        if self.unavailable_notice() {
            self.show_unavailable(screen)?;
            return Ok(None);
        }
        if self.holder.is_some() {
            screen.presented().ok_or_else(denied)?;
            return Ok(None);
        }
        if self.pending.is_none()
            && self
                .button
                .as_mut()
                .is_some_and(|button| button.show_release_cue(screen))
        {
            return Ok(None);
        }
        let p = self.pending.as_ref().ok_or_else(denied)?;
        let install = p.notice.is_none();
        let track = p.coverage.is_none();
        let indicator = matches!(p.state, State::AwaitingIndicator);
        if install {
            screen.set_notice(Some(self.pending_notice()?))?;
            self.report_assistant(if indicator {
                AssistantStage::IndicatorQueued
            } else {
                AssistantStage::ReviewQueued
            });
        }
        if track {
            let Some(shown) = screen.presented() else {
                return Ok(None);
            };
            let heads = shown.head_count();
            self.track_notice(shown)?;
            self.report_assistant(if indicator {
                AssistantStage::IndicatorPresented(heads)
            } else {
                AssistantStage::ReviewPresented(heads)
            });
        }
        let shown = screen.presented().ok_or_else(denied)?;
        self.confirm_notice(&shown)?;
        Ok(Some(shown))
    }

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
                let lifetime = remaining(policy.expires_unix)?
                    .min(p.expires.saturating_duration_since(Instant::now()));
                let minutes = lifetime.as_secs() / 60 + 1;
                let mut lines = vec![
                    format!(
                        "{purpose}  |  {principal}  |  {:?}  |  {:?}",
                        s.desktop, policy.profile
                    ),
                    format!(
                        "Key fingerprint  |  {}",
                        sophia_factotum::operator::fingerprint(policy.key)
                    ),
                    format!(
                        "Credential {}  |  Expires at Unix time {}  |  Up to {minutes} min left at review",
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
                if let Some(w) = s.window {
                    lines.push(format!("Application session {}", w.application_session));
                    let window = w.window.name();
                    match policy.window_access {
                        Some(WindowAccess::ReadToggle) => {
                            lines.push(format!("Read one toggle state  |  Window {window}"));
                            lines.push("No keys or pointer  |  No action".into());
                        }
                        Some(WindowAccess::ActivateToggle) => {
                            lines.push(format!("Read and activate one toggle  |  Window {window}"));
                            lines.push("No keys or pointer".into());
                        }
                        Some(WindowAccess::CopyFromWindow) => {
                            lines.push(format!("Copy text once from window {window} to operator"));
                            lines.push("Operator can save up to 4096 bytes  |  No input".into());
                        }
                        Some(WindowAccess::PasteToWindow) => {
                            lines.push(format!("Send text once from operator to window {window}"));
                            lines
                                .push("App can use up to 4096 bytes  |  No keys or pointer".into());
                        }
                        Some(WindowAccess::Demo(steps)) => {
                            let application = w.demo.ok_or_else(denied)?;
                            lines.push(format!("Launched as {}", steps.recipe.as_str()));
                            lines.push(format!(
                                "Once: Space, Backspace, left click at {},{}  |  Window {window}",
                                steps.click.0, steps.click.1
                            ));
                            lines.push(format!(
                                "Application {}  |  Window size {} x {}  |  Nothing else",
                                application.raw(),
                                steps.size.0,
                                steps.size.1
                            ));
                        }
                        _ => lines.push(format!("Keys, buttons and motion  |  Window {window}")),
                    }
                    lines.push(format!(
                        "Target namespace {}  |  Seat {}",
                        w.namespace.raw(),
                        w.seat.raw()
                    ));
                    lines.push(format!(
                        "Driver {}  |  Namespace {}",
                        w.driver.raw(),
                        w.driver_namespace.raw()
                    ));
                } else if policy.desktop_access == Some(DesktopAccess::LaunchWitness) {
                    lines.push("Launch launchproof once  |  Confined X group 2".into());
                    lines.push("No arguments, input, frames, clipboard or commands".into());
                } else if policy.desktop_access == Some(DesktopAccess::Capture) {
                    lines.push("One screenshot  |  Can save ordinary app pixels".into());
                    lines.push("No streaming, input, clipboard, launch or commands".into());
                } else if let Some(access) = policy.desktop_access {
                    // State the withheld permission as plainly as the granted one.
                    lines.push(
                        if access.input() {
                            "Desktop input  |  Keys, buttons, motion and scrolling in ordinary apps"
                        } else {
                            "No desktop input  |  No keys, buttons, motion or scroll"
                        }
                        .into(),
                    );
                    lines.push(
                        if access.frames() {
                            "Desktop frames  |  Can view and save ordinary app pixels"
                        } else {
                            "No desktop frames  |  Sees nothing shown on this desktop"
                        }
                        .into(),
                    );
                    if access.input() {
                        lines
                            .push("Warning  |  Input can act with this account's authority".into());
                    }
                    lines.push("No clipboard, launch or command files".into());
                } else {
                    match policy.window_access {
                        Some(WindowAccess::CopyFromWindow) => {
                            lines.push(
                                "Copy text once from window to operator  |  Review each target"
                                    .into(),
                            );
                        }
                        Some(WindowAccess::PasteToWindow) => {
                            lines.push(
                                "Send text once from operator to window  |  Review each target"
                                    .into(),
                            );
                        }
                        Some(WindowAccess::Demo(steps)) => {
                            lines.push(format!(
                                "Only an application launched as {}",
                                steps.recipe.as_str()
                            ));
                            lines.push(format!(
                                "Space, Backspace, left click at {},{} in {} x {}  |  Review each use",
                                steps.click.0, steps.click.1, steps.size.0, steps.size.1
                            ));
                        }
                        Some(WindowAccess::Input) => {
                            lines.push("Window input  |  Review each target before access".into())
                        }
                        Some(WindowAccess::ReadToggle) => {
                            lines.push(
                                "Toggle state read  |  Review each target before access".into(),
                            );
                            lines.push("No keys or pointer  |  No action".into());
                        }
                        Some(WindowAccess::ActivateToggle) => {
                            lines.push(
                                "Read and activate toggle  |  Review each target before access"
                                    .into(),
                            );
                            lines.push("No keys or pointer".into());
                        }
                        None => (),
                    }
                }
                lines.push(match policy.inspection {
                    Some(generation) => format!("Read window layout, focus and changes  |  Generation {generation}  |  No titles or pixels"),
                    None => "No window inspection".into(),
                });
                lines.push(format!(
                    "Allowed commands: {}  |  Catalog {}",
                    policy.commands.commands.len(),
                    policy.commands.generation
                ));
                for command in &policy.commands.commands {
                    lines.push(format!("{COMMAND_PREFIX}{}", command.name));
                }
                if self.local_review && self.console.is_some() {
                    let instruction = match (s.purpose, policy.consent) {
                        (Purpose::Admit, AssistantConsent::AlwaysAllowWhileUnlocked) => {
                            "Standing access can start without F12. For one use hold F12 1-5 s and release. Pause stops."
                        }
                        _ => "Hold F12 for 1-5 seconds and release to confirm. Pause stops.",
                    };
                    lines.push(instruction.into());
                }
                #[cfg(feature = "remote-login")]
                if s.desktop == Desktop::RemoteOnly {
                    lines.push("Hold F12 for 2 seconds to enroll only  |  Pause cancels".into());
                }
                lines
            }
            State::AwaitingIndicator if s.window.is_some_and(|w| w.demo.is_some()) => {
                vec![format!(
                    "Demo steps  |  {principal}  |  {}  |  Up to {} s  |  Pause to stop",
                    s.window.ok_or_else(denied)?.window.name(),
                    s.lease_ms.div_ceil(1000)
                )]
            }
            State::AwaitingIndicator if s.window.is_some() => vec![format!(
                "{}  |  {principal}  |  {}  |  Pause to stop",
                match policy.window_access {
                    Some(WindowAccess::CopyFromWindow) => "Copy text from window",
                    Some(WindowAccess::PasteToWindow) => "Send text to window",
                    Some(WindowAccess::ReadToggle) => "Toggle state read",
                    Some(WindowAccess::ActivateToggle) => "Read and activate toggle",
                    _ => "Window input",
                },
                s.window.ok_or_else(denied)?.window.name()
            )],
            State::AwaitingIndicator if policy.desktop_access.is_some() => vec![format!(
                "{}  |  {principal}  |  Pause to stop",
                match policy.desktop_access.ok_or_else(denied)? {
                    DesktopAccess::Capture => "One screenshot  |  No streaming or input",
                    DesktopAccess::LaunchWitness => "One confined launch  |  launchproof",
                    DesktopAccess::Input => "Desktop input with account authority  |  No frames",
                    DesktopAccess::Frames => "Desktop frames  |  No input",
                    DesktopAccess::InputAndFrames => {
                        "Desktop input with account authority  |  Desktop frames"
                    }
                }
            )],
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

    pub(super) fn confirm_notice(&self, shown: &PresentedSessionNotice<'_>) -> io::Result<()> {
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
        if self.console.is_some() {
            return Err(denied());
        }
        self.confirm_notice(&shown)?;
        self.finish_review(approved, decision, lock, catalog)
    }

    pub fn presented_visible(
        &mut self,
        shown: PresentedSessionNotice<'_>,
        indicator: &Indicator,
        inspection: Option<OperatorInspectionSource>,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<OperatorStreams> {
        if self.console.is_some() {
            return Err(denied());
        }
        self.issue_visible(shown, indicator, inspection, lock, catalog)
    }

    pub(super) fn issue_visible(
        &mut self,
        shown: PresentedSessionNotice<'_>,
        indicator: &Indicator,
        inspection: Option<OperatorInspectionSource>,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<OperatorStreams> {
        self.confirm_notice(&shown)?;
        let streams = self.issue_streams(indicator, inspection, lock, catalog)?;
        let bind = || {
            indicator.watch(shown.watch()?)?;
            if let Some(owner) = &self.console {
                indicator.watch(owner.channel.try_clone()?)?;
            }
            Ok(())
        };
        if let Err(error) = bind() {
            self.interrupt();
            return Err(error);
        }
        Ok(streams)
    }
}
