//! One refused way of preparing a frame's buffer, and its diagnostic record.
//! Every value is a fixed word or a bounded integer.

use crate::LiveRendererScanoutBufferExportDetail as Detail;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveScanoutAttemptStage {
    CpuBuffer,
    KeptTarget,
    Config,
    Target,
    Draw,
    ImageBridge,
    CaptureTarget,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveScanoutModifierMode {
    Unstated,
    Linear,
    Listed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveScanoutRequest {
    pub format: u32,
    pub modifiers: LiveScanoutModifierMode,
    pub usage: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveScanoutAttempt {
    pub stage: LiveScanoutAttemptStage,
    pub detail: Detail,
    pub errno: Option<u32>,
    pub request: Option<LiveScanoutRequest>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LiveScanoutAttempts {
    pub refused: Vec<LiveScanoutAttempt>,
    pub dropped: u32,
}

impl LiveScanoutAttempts {
    /// `attempts` counts the dropped ones too, so a missing record shows.
    pub fn records(&self, output: u64, request: u64, frame: &str) -> Vec<String> {
        let attempts = self.refused.len() + self.dropped as usize;
        self.refused
            .iter()
            .enumerate()
            .map(|(index, attempt)| {
                let mut record = format!(
                    "sophia_renderer_worker schema=3 status=attempt_refused output={output} request={request} frame={frame} attempt={} attempts={attempts} stage={:?} detail={:?}",
                    index + 1,
                    attempt.stage,
                    attempt.detail,
                );
                if let Some(errno) = attempt.errno {
                    record.push_str(&format!(" errno={errno}"));
                }
                if let Some(asked) = attempt.request {
                    record.push_str(&format!(
                        " format={} modifiers={:?} usage={}",
                        asked.format, asked.modifiers, asked.usage
                    ));
                }
                record
            })
            .collect()
    }
}
