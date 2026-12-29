//! Choose the private bar before reserving a process. Ordinary recovery uses
//! the original component plan and its unchanged lean-frame options.
use super::*;
use sophia_engine::HeadlessOutput;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Only a release with an independently verified launch and image handoff
/// can be reviewed here. The previous transfer digest is unrelated. There
/// is no approved build, issuer or restart policy in the private stack.
type LoginOwner = fn(ComponentConnectionKey) -> Option<std::os::unix::net::UnixStream>;

struct Release {
    // Takes an already authenticated, exclusively owned channel without
    // blocking. There is no production provider in this private build.
    login_owner: LoginOwner,
    file: &'static str,
    digest: [u8; 32],
}
const APPROVED: Option<Release> = None;

// A failed reservation also spends this process's launch. The renderer has
// a separate claim that must precede its own memory reservation.
static CLAIMED: AtomicBool = AtomicBool::new(false);

pub(super) struct Startup {
    login_owner: Option<LoginOwner>,
    candidate: Option<(usize, PathBuf)>,
    lean: bool,
    output: Option<HeadlessOutput>,
    started: Option<(ComponentConnectionKey, HeadlessOutput)>,
}

fn record(slot: usize, cause: &'static str) {
    crate::session_println!("sophia_panel_sheet schema=1 status=launch slot={slot} cause={cause}");
}

impl Startup {
    pub(super) fn configured(
        roles: &[ShellComponentConfig],
        policy: ShellContentAdmissionPolicy,
    ) -> Self {
        Self::select(
            roles,
            policy,
            APPROVED,
            crate::namespace_launch::reviewed_programs::ReviewedPrograms::panel,
        )
    }

    fn select(
        roles: &[ShellComponentConfig],
        policy: ShellContentAdmissionPolicy,
        release: Option<Release>,
        check: impl FnOnce(&Path, [u8; 32]) -> bool,
    ) -> Self {
        let login_owner = release.as_ref().map(|r| r.login_owner);
        let candidate = release.and_then(|release| {
            let mut bars = roles
                .iter()
                .enumerate()
                .filter(|(_, role)| role.role == ShellComponentRole::Bar);
            let (slot, bar) = bars.next()?;
            if bars.next().is_some()
                || bar.gpu != ShellGpuMode::Direct
                || !matches!(
                    policy,
                    ShellContentAdmissionPolicy::Granted {
                        discrete_input: true
                    }
                )
            {
                record(slot, "profile");
                return None;
            }
            let path = &bar.executable;
            let file = Path::new(release.file);
            if !path.is_absolute()
                || path.file_name().is_none()
                || file.file_name() != Some(file.as_os_str())
                || path.file_name() == file.file_name()
            {
                record(slot, "program");
                return None;
            }
            let program = path.with_file_name(file);
            if !check(&program, release.digest) {
                record(slot, "program");
                return None;
            }
            Some((slot, program))
        });
        Self {
            login_owner: candidate.as_ref().and(login_owner),
            candidate,
            lean: false,
            output: None,
            started: None,
        }
    }

    #[cfg(feature = "experimental-native-frame-transaction")]
    pub(super) fn frames_enabled(&mut self) {
        self.lean = true;
    }

    pub(super) fn take(&mut self, slot: usize) -> Option<(PathBuf, HeadlessOutput)> {
        self.claim(slot, &CLAIMED)
    }

    fn claim(&mut self, slot: usize, claimed: &AtomicBool) -> Option<(PathBuf, HeadlessOutput)> {
        let (_, program) = self.candidate.take_if(|(selected, _)| *selected == slot)?;
        if !self.lean {
            record(slot, "recovery");
            return None;
        }
        let Some(output) = self.output else {
            record(slot, "outputs");
            return None;
        };
        if claimed.swap(true, Ordering::AcqRel) {
            record(slot, "spent");
            return None;
        }
        record(slot, "selected");
        Some((program, output))
    }

    pub(super) fn started(
        &mut self,
        slot: usize,
        output: HeadlessOutput,
        key: Option<ComponentConnectionKey>,
    ) {
        if let Some(key) = key {
            self.started = Some((key, output));
        } else {
            record(slot, "launch");
        }
    }

    pub(super) fn take_verifier(
        &mut self,
        key: ComponentConnectionKey,
        output: HeadlessOutput,
    ) -> Option<std::os::unix::net::UnixStream> {
        self.check_output(key, output).ok()?;
        self.login_owner.take()?(key)
    }

    pub(super) fn check_output(
        &self,
        key: ComponentConnectionKey,
        output: HeadlessOutput,
    ) -> Result<()> {
        if self.started != Some((key, output)) {
            return Err("sheet launch changed before join".into());
        }
        Ok(())
    }
}

impl ShellComponentSession {
    pub(in crate::live_session) fn sheet_start_outputs(&mut self, outputs: &[HeadlessOutput]) {
        if self.sheet_start.candidate.is_some() {
            self.sheet_start.output = match outputs {
                [one] => Some(*one),
                _ => None,
            };
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/support/panel_sheet_launch.rs"]
mod tests;
