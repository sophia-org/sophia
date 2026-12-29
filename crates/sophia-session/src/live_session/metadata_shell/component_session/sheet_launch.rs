//! Choose the private bar before reserving a process. Ordinary recovery uses
//! the original component plan and its unchanged lean-frame options.
use super::*;
use sophia_engine::HeadlessOutput;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Only a release with an independently verified launch and image handoff
/// can be reviewed here. The previous transfer digest is unrelated. There
/// is no approved build, issuer or restart policy in the private stack.
struct Release {
    file: &'static str,
    digest: [u8; 32],
}
const APPROVED: Option<Release> = None;

// A failed reservation also spends this process's launch. The renderer has
// a separate claim that must precede its own memory reservation.
static CLAIMED: AtomicBool = AtomicBool::new(false);

enum Stage {
    Candidate(PathBuf),
    Launching(HeadlessOutput),
    Started(ComponentConnectionKey, HeadlessOutput),
}

struct Selection {
    slot: usize,
    // The trusted caller must already own this exclusive login channel.
    verifier: UnixStream,
    stage: Stage,
}

pub(super) struct Startup {
    selected: Option<Selection>,
    lean: bool,
    output: Option<HeadlessOutput>,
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
            None,
            crate::namespace_launch::reviewed_programs::ReviewedPrograms::panel,
        )
    }

    fn select(
        roles: &[ShellComponentConfig],
        policy: ShellContentAdmissionPolicy,
        release: Option<Release>,
        owner: Option<UnixStream>,
        check: impl FnOnce(&Path, [u8; 32]) -> bool,
    ) -> Self {
        let selected = release.zip(owner).and_then(|(release, verifier)| {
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
            Some(Selection {
                slot,
                verifier,
                stage: Stage::Candidate(program),
            })
        });
        Self {
            selected,
            lean: false,
            output: None,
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
        // An ordinary retry of this slot closes any earlier attempt.
        let mut selected = self.selected.take_if(|s| s.slot == slot)?;
        let Stage::Candidate(program) = selected.stage else {
            return None;
        };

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
        selected.stage = Stage::Launching(output);
        self.selected = Some(selected);
        record(slot, "selected");
        Some((program, output))
    }

    pub(super) fn started(
        &mut self,
        slot: usize,
        output: HeadlessOutput,
        key: Option<ComponentConnectionKey>,
    ) {
        let Some(selected) = self.selected.as_mut().filter(|s| s.slot == slot) else {
            return;
        };
        if let Some(key) = key
            && key.slot == slot
            && matches!(selected.stage, Stage::Launching(expected) if expected == output)
        {
            selected.stage = Stage::Started(key, output);
        } else {
            self.cancel();
            record(slot, "launch");
        }
    }

    pub(super) fn stop(&mut self, key: ComponentConnectionKey) {
        self.selected
            .take_if(|s| matches!(s.stage, Stage::Started(active, _) if active == key));
    }

    pub(super) fn cancel(&mut self) {
        self.selected = None;
    }

    pub(super) fn take_verifier(
        &mut self,
        key: ComponentConnectionKey,
        output: HeadlessOutput,
    ) -> Option<UnixStream> {
        self.check_output(key, output).ok()?;
        self.selected.take().map(|selected| selected.verifier)
    }

    pub(super) fn check_output(
        &self,
        key: ComponentConnectionKey,
        output: HeadlessOutput,
    ) -> Result<()> {
        if !matches!(self.selected.as_ref().map(|s| &s.stage),
            Some(Stage::Started(active, expected)) if *active == key && *expected == output)
        {
            return Err("sheet launch changed before join".into());
        }
        Ok(())
    }
}

impl ShellComponentSession {
    pub(in crate::live_session) fn sheet_start_outputs(&mut self, outputs: &[HeadlessOutput]) {
        if matches!(
            self.sheet_start.selected.as_ref().map(|s| &s.stage),
            Some(Stage::Candidate(_))
        ) {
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
