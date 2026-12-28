//! The run loop's handle for reporting retired presentations to the X
//! frontend, and for the frontend's own Present evidence window.
use sophia_protocol::{
    AuthorityLayoutComparison, AuthorityPresentCompleteRouteOutcome,
    AuthorityPresentCompletionMode, AuthorityPresentRetirementClock, TransactionId,
};
use sophia_x_authority::XServerFrontendProtocolRouter;

pub(in crate::live_session) struct FrontendPresentation {
    router: XServerFrontendProtocolRouter,
}

impl FrontendPresentation {
    pub(in crate::live_session) fn new(router: XServerFrontendProtocolRouter) -> Self {
        Self { router }
    }

    /// Returns the route outcome and, when the frontend reported a different
    /// retirement than the one offered, the `(ust, msc)` it reported.
    pub(in crate::live_session) fn complete(
        &self,
        transaction: TransactionId,
        retirement: (u64, u64),
        samples: impl Iterator<Item = AuthorityPresentRetirementClock> + Clone,
        mode: AuthorityPresentCompletionMode,
        comparison: Option<AuthorityLayoutComparison>,
    ) -> Result<(AuthorityPresentCompleteRouteOutcome, Option<(u64, u64)>), impl core::fmt::Display>
    {
        self.router.route_present_complete_with_evidence(
            transaction,
            retirement,
            samples,
            mode,
            comparison,
        )
    }

    pub(in crate::live_session) fn idle(
        &self,
        transaction: TransactionId,
    ) -> Result<bool, impl core::fmt::Display> {
        self.router.route_present_idle(transaction)
    }
}

/// Selects aggregate or full frontend Present evidence until the guard drops.
pub(in crate::live_session) fn aggregate_evidence(enabled: bool) -> impl Drop {
    sophia_x_authority::aggregate_present_evidence(enabled)
}

/// The groups that are kept from agents: their Presents leave no record.
pub(in crate::live_session) fn leave_out_evidence(
    namespaces: std::collections::BTreeSet<sophia_protocol::NamespaceId>,
) {
    sophia_x_authority::leave_out_present_evidence(namespaces);
}

pub(in crate::live_session) fn flush_evidence() {
    sophia_x_authority::flush_present_evidence();
}
