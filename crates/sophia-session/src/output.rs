//! Host-owned presentation boundary for production session evidence.

use std::fmt::Arguments;
use std::sync::OnceLock;

#[cfg(feature = "native-session")]
pub(crate) mod content_frame;

/// Host callbacks for exact line-oriented session evidence.
#[derive(Clone, Copy)]
pub struct SessionOutput {
    // Written only by the live session's printer, which a default build does
    // not compile.
    #[cfg_attr(not(feature = "native-session"), allow(dead_code))]
    stdout: fn(&str),
    stderr: fn(&str),
    capture_content_frames: bool,
}

impl SessionOutput {
    pub const fn new(stdout: fn(&str), stderr: fn(&str)) -> Self {
        Self {
            stdout,
            stderr,
            capture_content_frames: false,
        }
    }

    /// Route fixed content-frame records through the active diagnostic capture.
    /// Without a capture the stdout callback receives the same line.
    pub const fn with_content_frame_capture(mut self) -> Self {
        self.capture_content_frames = true;
        self
    }
}

static OUTPUT: OnceLock<SessionOutput> = OnceLock::new();

/// Installs the process-wide output owner before starting a session.
pub fn install(output: SessionOutput) -> Result<(), &'static str> {
    OUTPUT
        .set(output)
        .map_err(|_| "Sophia session output is already installed")
}

#[cfg_attr(not(feature = "native-session"), allow(dead_code))]
pub(crate) fn stdout(arguments: Arguments<'_>) {
    if let Some(output) = OUTPUT.get() {
        let line = arguments.to_string();
        (output.stdout)(&line);
    }
}

pub(crate) fn stderr(arguments: Arguments<'_>) {
    if let Some(output) = OUTPUT.get() {
        let line = arguments.to_string();
        (output.stderr)(&line);
    }
}
