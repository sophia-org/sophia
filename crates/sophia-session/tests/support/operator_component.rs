//! Component tests without a compositor exercise proof and custody separately.
#![cfg(test)]
use super::*;
impl AuthenticatedSeat {
    pub(crate) fn test_button(&mut self) {
        self.enable_button();
    }

    pub(crate) fn idle_assistant_state(&self) -> (u64, Option<u64>) {
        assert!(self.pending.is_none() && self.holder.is_none() && self.grants.active.is_none());
        (
            self.last,
            self.record(self.assistant_principal.unwrap())
                .map(|r| r.generation),
        )
    }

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
