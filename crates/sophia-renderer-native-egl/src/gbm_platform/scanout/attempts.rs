//! Every way one frame's drawing target was refused.
//!
//! A frame tries several targets and reports one detail, the first that says
//! more than a missing configuration. This keeps the others beside it. It is
//! only evidence: nothing decides by it. A renderer runs on one thread, so the
//! record lives there and needs no place in the signatures in between.

use std::cell::RefCell;

use super::{NativeGbmScanoutBufferExportDetail as Detail, RenderedScanoutCandidate};

/// More than one pass over the candidates and the direct write before it.
const CAPACITY: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeScanoutAttemptStage {
    /// A CPU frame written straight to a buffer, without drawing.
    CpuBuffer,
    /// The target that earlier frames were drawn on.
    KeptTarget,
    /// The display has no configuration for the candidate's format.
    Config,
    /// The surface, its context or its pipeline. The detail says which.
    Target,
    Draw,
    /// Scratch memory for an image from another device.
    ImageBridge,
    CaptureTarget,
}

/// What an allocation said about its layout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeScanoutModifierMode {
    /// No modifier was named. The usage flags may still ask for linear.
    Unstated,
    Linear,
    /// A list with something other than linear in it.
    Listed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeScanoutRequest {
    pub format: u32,
    pub modifiers: NativeScanoutModifierMode,
    /// GBM's usage flags.
    pub usage: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeScanoutAttempt {
    pub stage: NativeScanoutAttemptStage,
    pub detail: Detail,
    /// Only for a refused GBM allocation. GBM does not always set it, so an
    /// older error of this thread can stand here.
    pub errno: Option<u32>,
    pub request: Option<NativeScanoutRequest>,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct NativeScanoutAttempts {
    pub refused: Vec<NativeScanoutAttempt>,
    /// Refused after the record was full.
    pub dropped: u32,
}

#[derive(Default)]
struct Log {
    attempts: NativeScanoutAttempts,
    errno: Option<u32>,
}

thread_local! {
    static LOG: RefCell<Log> = RefCell::default();
}

/// What this thread's renderer refused since the last call.
pub fn take_native_scanout_attempts() -> NativeScanoutAttempts {
    LOG.with_borrow_mut(|log| std::mem::take(log).attempts)
}

/// Reduces a GBM refusal to its detail. The next attempt noted keeps the errno.
pub(super) fn refused_allocation(error: &std::io::Error) -> Detail {
    LOG.with_borrow_mut(|log| {
        log.errno = error
            .raw_os_error()
            .and_then(|errno| u32::try_from(errno).ok())
            .filter(|errno| *errno != 0);
    });
    Detail::GbmSurfaceUnavailable
}

pub(super) fn note_refusal(
    stage: NativeScanoutAttemptStage,
    detail: Detail,
    request: Option<NativeScanoutRequest>,
) {
    LOG.with_borrow_mut(|log| {
        let errno = log
            .errno
            .take()
            .filter(|_| detail == Detail::GbmSurfaceUnavailable);
        if log.attempts.refused.len() == CAPACITY {
            log.attempts.dropped = log.attempts.dropped.saturating_add(1);
            return;
        }
        log.attempts.refused.push(NativeScanoutAttempt {
            stage,
            detail,
            errno,
            request,
        });
    });
}

impl NativeScanoutRequest {
    pub(super) fn new(
        format: gbm::Format,
        modifiers: &[gbm::Modifier],
        usage: gbm::BufferObjectFlags,
    ) -> Self {
        Self {
            format: format as u32,
            modifiers: match modifiers {
                [] => NativeScanoutModifierMode::Unstated,
                [gbm::Modifier::Linear] => NativeScanoutModifierMode::Linear,
                _ => NativeScanoutModifierMode::Listed,
            },
            usage: usage.bits(),
        }
    }

    pub(super) fn of(candidate: &RenderedScanoutCandidate) -> Self {
        Self::new(candidate.format, &candidate.modifiers, candidate.usage)
    }
}

#[path = "../../../tests/support/scanout_attempts.rs"]
mod tests;
