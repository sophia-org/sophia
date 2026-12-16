//! The two fixed native panel records contain only host counters and flags.
//! Arbitrary tracing messages still go through the Session text reducer.
use std::{fmt, sync::OnceLock};

pub enum NativePanelEvidence {
    Binding {
        connection_epoch: u64,
        content_grant_epoch: u64,
        output: u64,
        candidate_generation: u64,
        native_owner: u64,
        native_frame: u64,
        head: u64,
        target_generation: u64,
        heads: usize,
        mode_refresh_millihz: u32,
    },
    Completion {
        output: u64,
        native_owner: u64,
        native_frame: u64,
        heads: usize,
        monotonic_usec: u64,
        kernel_timestamp: bool,
        missing_kernel_timestamp: bool,
        drm_timestamp_monotonic: bool,
    },
}

type Capture = Box<dyn Fn(&NativePanelEvidence) -> bool + Send + Sync>;
// Unset preserves the tracing path for library users. An explicit None
// disables evidence at its source, even without a diagnostic sink.
static CAPTURE: OnceLock<Option<Capture>> = OnceLock::new();

pub fn install_native_panel_capture(
    capture: impl Fn(&NativePanelEvidence) -> bool + Send + Sync + 'static,
) -> Result<(), &'static str> {
    CAPTURE
        .set(Some(Box::new(capture)))
        .map_err(|_| "native panel capture already installed")
}

impl NativePanelEvidence {
    /// Select once at startup, before any native output is serviced.
    pub fn disable() -> Result<(), &'static str> {
        CAPTURE
            .set(None)
            .map_err(|_| "native panel capture already installed")
    }

    #[inline]
    pub fn enabled() -> bool {
        !matches!(CAPTURE.get(), Some(None))
    }

    pub fn captured(&self) -> bool {
        match CAPTURE.get() {
            Some(Some(capture)) => capture(self),
            Some(None) => true,
            None => false,
        }
    }
}

impl fmt::Display for NativePanelEvidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Binding {
                connection_epoch,
                content_grant_epoch,
                output,
                candidate_generation,
                native_owner,
                native_frame,
                head,
                target_generation,
                heads,
                mode_refresh_millihz,
            } => write!(
                f,
                "sophia_shell_native_binding schema=1 connection_epoch={connection_epoch} content_grant_epoch={content_grant_epoch} output={output} candidate_generation={candidate_generation} native_owner={native_owner} native_frame={native_frame} head={head} target_generation={target_generation} heads={heads} mode_refresh_millihz={mode_refresh_millihz}"
            ),
            Self::Completion {
                output,
                native_owner,
                native_frame,
                heads,
                monotonic_usec,
                kernel_timestamp,
                missing_kernel_timestamp,
                drm_timestamp_monotonic,
            } => {
                let source = if *kernel_timestamp {
                    "kernel"
                } else {
                    "observation_fallback"
                };
                write!(
                    f,
                    "sophia_shell_native_completion schema=1 output={output} native_owner={native_owner} native_frame={native_frame} heads={heads} monotonic_usec={monotonic_usec} timestamp_source={source} missing_kernel_timestamp={} drm_timestamp_monotonic={}",
                    u8::from(*missing_kernel_timestamp),
                    u8::from(*drm_timestamp_monotonic)
                )
            }
        }
    }
}
