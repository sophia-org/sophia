//! Component tests without a compositor exercise proof and custody separately.
#![cfg(test)]
use super::*;
impl AuthenticatedSeat {
    pub(crate) fn settle(
        &mut self,
        approved: &Statement,
        decision: Decision,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<Option<Indicator>> {
        self.finish_review(approved, decision, lock, catalog)
    }

    pub(crate) fn presented(
        &mut self,
        indicator: &Indicator,
        inspection: Option<OperatorInspectionSource>,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<OperatorStreams> {
        self.issue_streams(indicator, inspection, lock, catalog)
    }
}
