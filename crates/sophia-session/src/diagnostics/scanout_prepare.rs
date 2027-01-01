//! Why a screen got no prepared picture (t552), reduced before any other rule.
//!
//! Only a refusal with a known reason is kept. Its stage must be the one the
//! reason belongs to. Every other value is a bounded integer or a fixed word.
use sophia_renderer_live::LiveScanoutRefusalReason as Reason;

const PREPARE: &str = "sophia_live_scanout_prepare";
/// More fields than the producer prints; the rest are not read.
const FIELD_LIMIT: usize = 16;

pub(super) fn record(name: &str) -> bool {
    name == PREPARE
}

pub(super) fn reduce<'a>(fields: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut pairs: Vec<(&str, &str)> = Vec::with_capacity(FIELD_LIMIT);
    for field in fields.take(FIELD_LIMIT) {
        if let Some((key, value)) = field.split_once('=')
            && pairs.iter().all(|(seen, _)| *seen != key)
        {
            pairs.push((key, value));
        }
    }
    let value = |wanted: &str| {
        pairs
            .iter()
            .find(|(key, _)| *key == wanted)
            .map(|(_, value)| *value)
    };
    if value("schema") != Some("1") || value("status") != Some("refused") {
        return None;
    }
    let name = value("reason")?;
    let reason = REASONS
        .iter()
        .find(|reason| format!("{reason:?}") == name)?;
    let mut result = format!("{PREPARE} schema=1 status=refused");
    for key in ["output", "head"] {
        if let Some(value) = value(key).and_then(|value| value.parse::<u64>().ok()) {
            result.push_str(&format!(" {key}={value}"));
        }
    }
    result.push_str(&format!(" stage={:?} reason={reason:?}", reason.stage()));
    if let Some(detail) = value("detail").filter(|detail| {
        *reason == Reason::RendererExportFailed && super::renderer_worker::detail_name(detail)
    }) {
        result.push_str(&format!(" detail={detail}"));
    }
    if let Some(errno) = value("errno").and_then(|errno| errno.parse::<u32>().ok()) {
        result.push_str(&format!(" errno={errno}"));
    }
    Some(result)
}

/// Lists every reason once. The exhaustive match fails to compile when the
/// renderer adds one that this list does not name.
macro_rules! reasons {
    ($($variant:ident),* $(,)?) => {
        const REASONS: &[Reason] = &[$(Reason::$variant),*];

        #[allow(dead_code)]
        fn listed(reason: Reason) {
            match reason {
                $(Reason::$variant)|* => {}
            }
        }
    };
}

reasons!(
    TargetNotReady,
    TargetMissing,
    RendererStartFailed,
    RendererExportFailed,
    DonorLinearUnsupported,
    DonorLayoutUnknown,
    DonorInvalidFrame,
    DonorSizeMismatch,
    DonorFormatMismatch,
    DonorNotLinear,
    DonorNotRendered,
    BufferExportFailed,
    PropertyReadFailed,
    ConnectorPropertyMissing,
    CrtcPropertyMissing,
    PlanePropertyMissing,
    InvalidSize,
    BufferSizeMismatch,
    InvalidBuffer,
    BufferImportFailed,
    ModeRefused,
    ModeBlobCreateFailed,
    FramebufferCreateFailed,
    AtomicRequestBuildFailed,
);
