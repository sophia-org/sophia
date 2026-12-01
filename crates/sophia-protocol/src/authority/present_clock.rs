//! Present clock sources, samples and the demand an authority raises for one.
use crate::{Rect, SurfaceId, TransactionId};

/// The incarnation must change when a hardware counter can restart. Logical
/// output identity alone is insufficient across modesets, resume or rebind.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum AuthorityPresentClockSource {
    Fake,
    Hardware {
        domain: u64,
        incarnation: u64,
    },
    /// An active sampling head without a usable vblank counter. The mode
    /// period bounds NotifyMSC waits only; it never advances MSC.
    Unclocked {
        domain: u64,
        incarnation: u64,
        minimum_period_usec: u64,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityPresentClockSample {
    pub source: AuthorityPresentClockSource,
    pub ust: u64,
    pub msc: u64,
}

impl AuthorityPresentClockSample {
    /// One monotonically progressing field per second while no visible head
    /// samples this window. UST stays in CLOCK_MONOTONIC microseconds.
    pub const fn background(monotonic_usec: u64) -> Self {
        Self {
            source: AuthorityPresentClockSource::Fake,
            ust: monotonic_usec,
            msc: monotonic_usec / 1_000_000,
        }
    }
}

/// Request-scoped demand for Session's source selection. No X resource names
/// cross this boundary; requests cancelled before binding simply disappear.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityPresentClockAdmission {
    pub request: TransactionId,
    /// None is an explicit fake-clock demand, not a missing admission. A
    /// valid window need not have a viewable compositor-facing ancestor.
    pub target: Option<(SurfaceId, Rect)>,
}

/// Exact retirement evidence. Historical samples must never advance a clock,
/// even when the frontend has not seen the native query that superseded them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityPresentRetirementClock {
    pub sample: AuthorityPresentClockSample,
    pub historical: bool,
}

impl From<AuthorityPresentClockSample> for AuthorityPresentRetirementClock {
    fn from(sample: AuthorityPresentClockSample) -> Self {
        Self {
            sample,
            historical: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum AuthorityPresentCompletionMode {
    Copy = 0,
    Flip = 1,
    Skip = 2,
    SuboptimalCopy = 3,
}

/// What the frontend did with one retired presentation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityPresentCompleteRouteOutcome {
    pub routed: bool,
    /// Effective completion mode after current frontend validation.
    pub mode: AuthorityPresentCompletionMode,
    pub layout_comparison: Option<crate::AuthorityLayoutComparisonResult>,
}
