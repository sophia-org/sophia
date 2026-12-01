//! The run loop's handle on the X frontend's Present clock registry.
use sophia_protocol::{
    AuthorityPresentClockAdmission, AuthorityPresentClockSample, AuthorityPresentClockSource,
    TransactionId,
};
use sophia_x_authority::{
    X11SetupSocketError, XPresentTimingStatistics, XServerFrontendPresentClockRouter,
};

use crate::live_session::present_clock::{ClockResult, FrontendClocks, PresentClockError};

pub(in crate::live_session) struct FrontendPresentClock {
    router: XServerFrontendPresentClockRouter,
}

fn clock_error(error: X11SetupSocketError) -> PresentClockError {
    PresentClockError::new(error.to_string())
}

impl FrontendPresentClock {
    pub(in crate::live_session) fn new(router: XServerFrontendPresentClockRouter) -> Self {
        Self { router }
    }

    pub(in crate::live_session) fn completed_count(&self) -> u64 {
        self.router.completed_count()
    }

    pub(in crate::live_session) fn observation_counts(&self) -> (u64, u64) {
        self.router.observation_counts()
    }

    pub(in crate::live_session) fn completion_observation_counts(&self) -> (u64, u64) {
        self.router.completion_observation_counts()
    }

    /// Present wire counters for the service log row. They describe the X
    /// wire and are reported as the frontend keeps them.
    pub(in crate::live_session) fn wire_timing_statistics(
        &self,
    ) -> ClockResult<XPresentTimingStatistics> {
        self.router.wire_timing_statistics().map_err(clock_error)
    }
}

impl FrontendClocks for FrontendPresentClock {
    fn admissions(&self) -> ClockResult<Vec<AuthorityPresentClockAdmission>> {
        self.router.admissions().map_err(clock_error)
    }
    fn bind_admission(
        &self,
        request: TransactionId,
        sample: AuthorityPresentClockSample,
    ) -> ClockResult<()> {
        // A source switch uses the window's last accepted old-source sample.
        // Runtime contains timing/fence refusals; only transport invariants
        // (missing authority or poisoned locks) can escape this call.
        self.router
            .bind_admission(request, sample, None)
            .map(|_| ())
            .map_err(clock_error)
    }
    fn query_demands(&self) -> ClockResult<Vec<(AuthorityPresentClockSource, u64)>> {
        self.router.query_demands().map_err(clock_error)
    }
    fn bound_sources(&self) -> ClockResult<Vec<AuthorityPresentClockSource>> {
        self.router.bound_sources().map_err(clock_error)
    }
    fn lose_source(&self, source: AuthorityPresentClockSource) -> ClockResult<()> {
        self.router.lose_source(source).map_err(clock_error)
    }
    fn observe_source(&self, sample: AuthorityPresentClockSample) -> ClockResult<()> {
        self.router.observe_source(sample).map_err(clock_error)
    }
}
