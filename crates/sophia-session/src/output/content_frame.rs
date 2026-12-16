use std::fmt;

use sophia_protocol::ContentGrant;
use sophia_runtime::ContentMemoryUsage;

pub(crate) enum Phase {
    Prepared,
    Presented { epoch: u64, grant: ContentGrant },
}

pub(crate) struct ContentFrame {
    pub output: u64,
    pub generation: u64,
    pub usage: ContentMemoryUsage,
    pub phase: Phase,
}

impl fmt::Display for ContentFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = match self.phase {
            Phase::Prepared => "prepared",
            Phase::Presented { .. } => "presented",
        };
        write!(
            f,
            "sophia_live_shell_content schema=1 status={status} output={} candidate_generation={}",
            self.output, self.generation
        )?;
        if let Phase::Presented { epoch, .. } = self.phase {
            write!(f, " presentation_epoch={epoch}")?;
        }
        write!(
            f,
            " staging_bytes={} resident_bytes={} retiring_bytes={} backing_bytes={}",
            self.usage.staging, self.usage.resident, self.usage.retiring, self.usage.backing
        )?;
        if let Phase::Presented { grant, .. } = self.phase {
            write!(
                f,
                " connection_epoch={} content_grant_epoch={}",
                grant.connection_epoch, grant.content_grant_epoch
            )?;
        }
        Ok(())
    }
}

pub(crate) fn emit(build: impl FnOnce() -> ContentFrame) {
    if !sophia_backend_live::NativePanelEvidence::enabled() {
        return;
    }
    if let Some(output) = super::OUTPUT.get() {
        let record = build();
        if output.capture_content_frames && crate::diagnostics::capture_content_frame(&record) {
            return;
        }
        (output.stdout)(&record.to_string());
    }
}
