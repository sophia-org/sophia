//! The login parent retains the receipt, owner console and signer control.
use super::*;
use std::{os::unix::process::CommandExt, path::Path, process::Command};

pub struct AssistantLogin {
    custodian: CheckpointCustodian,
    file: File,
    pub(super) console: UnixStream,
}

/// Keep this in the creating process, on a different thread from the
/// Session wait. Dropping it permanently withdraws the console.
pub struct AssistantOwner {
    pub(super) signer: SignerControl,
    presenter: OwnerPresenter,
    source: EnrollmentSource,
    approved: Option<(Policy, u64)>,
    launch: Option<NonZeroU64>,
}

impl CheckpointCustodian {
    /// Call after create or resume and any explicit new selection. The
    /// authenticated login manager supplies the seat and isolated signer.
    pub fn prepare_login(
        self,
        file: File,
        keyboard: File,
        registration: AssistantRegistration,
        signer: OwnedFd,
        deadline: Instant,
    ) -> io::Result<(AssistantLogin, AssistantOwner)> {
        let source = registration.source;
        if !matches!(source, EnrollmentSource::Launch { namespace: 2, .. })
            || !rustix::process::getuid().is_root()
            || !rustix::process::geteuid().is_root()
        {
            return Err(denied());
        }
        let mut custodian = self.with_owner_keyboard(keyboard)?;
        let principal = Principal::ConfinedAgent(registration.agent);
        let approved = match custodian.selected.as_deref() {
            Some([]) => Some(custodian.restored_policy(principal, source)?),
            Some([selection]) if selection.principal() == principal => None,
            _ => return Err(denied()),
        };
        let signer = custodian.attach_registered_assistant(registration, signer, deadline)?;
        let (presenter, console) = custodian.assistant_presenter()?;
        Ok((
            AssistantLogin {
                custodian,
                file,
                console,
            },
            AssistantOwner {
                signer,
                presenter,
                source,
                approved,
                launch: None,
            },
        ))
    }
}

impl AssistantLogin {
    /// The caller owns the PAM login and prepares the sandbox, account
    /// environment and fixed Session arguments. Never accept a user command.
    pub fn run(
        self,
        executable: &Path,
        uid: u32,
        gid: u32,
        user: &str,
        environment: &[(String, String)],
        args: &[String],
    ) -> io::Result<()> {
        self.run_prepared(Self::command(
            executable,
            uid,
            gid,
            user,
            environment,
            args,
        )?)
    }

    pub(super) fn command(
        executable: &Path,
        uid: u32,
        gid: u32,
        user: &str,
        environment: &[(String, String)],
        args: &[String],
    ) -> io::Result<Command> {
        if uid == 0
            || uid == u32::MAX
            || gid == 0
            || gid == u32::MAX
            || user.is_empty()
            || user.len() > 256
            || user.as_bytes().contains(&0)
        {
            return Err(denied());
        }
        program::protected_executable(executable)?;
        let mut command = Command::new(executable);
        command
            .current_dir("/")
            .env_clear()
            .envs(environment.iter().map(|(key, value)| (key, value)))
            .gid(gid)
            .uid(uid)
            .arg("_assistant-session")
            .args(args);
        crate::live_session::login::bind_child(&mut command, uid, user).map_err(|_| denied())?;
        Ok(command)
    }

    pub(crate) fn run_prepared(self, command: Command) -> io::Result<()> {
        self.custodian
            .run_session(self.file, &self.console, command)
    }
}

impl AssistantOwner {
    pub fn start(&mut self, deadline: Instant) -> io::Result<OwnerStartup> {
        let startup = self.presenter.startup(deadline)?;
        self.signer.start(startup, 0, deadline)?;
        Ok(startup)
    }

    /// One explicit enrollment or catalog review. A signer response alone
    /// cannot install policy. Require the matching local confirmation.
    pub fn enroll(
        &mut self,
        instruction: SignerInstruction,
        deadline: Instant,
    ) -> io::Result<Option<Statement>> {
        match (instruction, &self.approved) {
            (SignerInstruction::Enroll, None) | (SignerInstruction::ReapproveCatalog, Some(_)) => {}
            _ => return Err(denied()),
        }
        let deadline = deadline.min(Instant::now() + Duration::from_millis(CHALLENGE_MSEC));
        self.signer.arm(instruction, deadline)?;
        let Some(review) = self
            .presenter
            .review_until(deadline, self.signer.next_button())?
        else {
            return match self.signer.collect(deadline + control::RESULT_WAIT)? {
                SignerOutcome::Idle | SignerOutcome::Declined => Ok(None),
                _ => Err(denied()),
            };
        };
        let launch = review.launch_generation().ok_or_else(denied)?;
        if self.launch.is_some_and(|prior| prior != launch) {
            review.decline()?;
            return Err(denied());
        }
        let (candidate, selection) = match &self.approved {
            None => review.offer_assistant()?.unzip(),
            Some((current, _)) => (review.reapprove_catalog(current, self.source)?, None),
        };
        match self.signer.collect(deadline + control::RESULT_WAIT)? {
            SignerOutcome::Enrolled => {
                let s = candidate.ok_or_else(denied)?;
                self.approved = Some((s.policy.clone(), s.credential));
                self.launch = Some(launch);
                Ok(Some(s))
            }
            SignerOutcome::Declined => {
                // Only a settled refusal can return the original choice for a new gesture.
                self.presenter.selected.extend(selection);
                Ok(None)
            }
            _ => Err(denied()),
        }
    }

    /// Only an independent owner invocation may call this. A return value
    /// records the presenter's answer. Session alone issues streams.
    pub fn invoke(
        &mut self,
        lease_ms: u64,
        decision: Decision,
        deadline: Instant,
    ) -> io::Result<Option<Statement>> {
        let (policy, credential) = self.approved.as_mut().ok_or_else(denied)?;
        let standing_only = match decision {
            Decision::ApproveOnce => false,
            Decision::InvokeStandingAssistant
                if policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked =>
            {
                true
            }
            _ => return Err(denied()),
        };
        let deadline = deadline.min(Instant::now() + Duration::from_millis(CHALLENGE_MSEC));
        self.signer.arm_instruction(
            SignerInstruction::Admit { lease_ms },
            deadline,
            standing_only,
        )?;
        // Idle is only sent at expiry. Allow time for that status alone.
        match self.signer.collect(deadline + control::RESULT_WAIT)? {
            SignerOutcome::Idle => return Ok(None),
            SignerOutcome::Signed if Instant::now() < deadline => (),
            _ => return Err(denied()),
        }
        let button = self.signer.next_button();
        let Some(review) = self.presenter.review_until(deadline, button)? else {
            return if button.is_some() {
                Ok(None)
            } else {
                Err(denied())
            };
        };
        let launch = review.launch_generation().ok_or_else(denied)?;
        let EnrollmentSource::Launch {
            principal,
            namespace,
            audience,
        } = self.source
        else {
            return Err(denied());
        };
        if review.asks_each_time() {
            policy.consent = AssistantConsent::AskEveryTime;
        }
        let channel = Channel::Launch {
            principal,
            namespace,
            audience,
            launch: self.launch.unwrap_or(launch).get(),
        };
        let accepted =
            review.admit_assistant(policy.clone(), *credential, channel, lease_ms, decision)?;
        if accepted.is_some() {
            self.launch = Some(launch);
        }
        Ok(accepted)
    }
}
