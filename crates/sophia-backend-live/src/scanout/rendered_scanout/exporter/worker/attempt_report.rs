//! Reports how a failed frame was refused, attempt by attempt.

use super::WorkerOutcome;
use sophia_renderer_live::LiveScanoutAttempts;

/// A renderer that fails every frame would repeat the same lines. The failure
/// itself is still recorded each time.
const REPORTED_FAILURES: u8 = 2;

/// One output's reports. An exported frame allows new ones.
#[derive(Debug, Default)]
pub(super) struct AttemptReports {
    failures: u8,
}

impl AttemptReports {
    /// Empty unless the frame failed: a refused attempt that another one made
    /// good is ordinary.
    pub(super) fn records(
        &mut self,
        outcome: &WorkerOutcome,
        attempts: &LiveScanoutAttempts,
        output: u64,
        request: u64,
        frame: &str,
    ) -> Vec<String> {
        match outcome {
            WorkerOutcome::Exported { .. } => self.failures = 0,
            WorkerOutcome::Deferred(_) => {}
            WorkerOutcome::Failed(_) if self.failures < REPORTED_FAILURES => {
                self.failures += 1;
                return attempts.records(output, request, frame);
            }
            WorkerOutcome::Failed(_) => {}
        }
        Vec::new()
    }
}

#[path = "../../../../../tests/support/attempt_report.rs"]
mod tests;
