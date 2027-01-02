use super::reduced_native_owned_scanout_buffer_export_detail;

/// What this thread's renderer refused since the last call.
pub fn take_live_scanout_attempts() -> crate::LiveScanoutAttempts {
    use crate::{
        LiveScanoutAttempt, LiveScanoutAttemptStage as Stage, LiveScanoutModifierMode as Mode,
        LiveScanoutRequest,
    };
    use sophia_renderer_native_egl::{
        NativeScanoutAttemptStage as NativeStage, NativeScanoutModifierMode as NativeMode,
    };
    let native = sophia_renderer_native_egl::take_native_scanout_attempts();
    crate::LiveScanoutAttempts {
        refused: native
            .refused
            .into_iter()
            .map(|attempt| LiveScanoutAttempt {
                stage: match attempt.stage {
                    NativeStage::CpuBuffer => Stage::CpuBuffer,
                    NativeStage::KeptTarget => Stage::KeptTarget,
                    NativeStage::Config => Stage::Config,
                    NativeStage::Target => Stage::Target,
                    NativeStage::Draw => Stage::Draw,
                    NativeStage::ImageBridge => Stage::ImageBridge,
                    NativeStage::CaptureTarget => Stage::CaptureTarget,
                },
                detail: reduced_native_owned_scanout_buffer_export_detail(attempt.detail),
                errno: attempt.errno,
                request: attempt.request.map(|request| LiveScanoutRequest {
                    format: request.format,
                    modifiers: match request.modifiers {
                        NativeMode::Unstated => Mode::Unstated,
                        NativeMode::Linear => Mode::Linear,
                        NativeMode::Listed => Mode::Listed,
                    },
                    usage: request.usage,
                }),
            })
            .collect(),
        dropped: native.dropped,
    }
}
