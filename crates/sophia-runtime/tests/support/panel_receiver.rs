//! Access to the byte receiver for the store-independent protocol tests.
#[cfg(test)]
use super::*;

#[cfg(test)]
impl<I: Input> PanelReceiver<I> {
    pub(crate) fn fixture_input(&mut self) -> &mut Receiver<I> {
        &mut self.input
    }

    pub(crate) fn into_fixture_input(self) -> Receiver<I> {
        self.input
    }
}

// Cross-crate software fixture. Only the completed copy is supplied.
#[cfg(all(
    feature = "test-support",
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
impl crate::ContentResourceStore {
    #[doc(hidden)]
    pub fn fixture_sheet_copy(
        &mut self,
        placement: &crate::ContentAllocationSnapshot,
        wake: sophia_wake::Notifier,
    ) -> crate::SheetKey {
        self.accept_sheet(
            sophia_protocol::TransactionId::from_raw(1),
            1,
            placement,
            Some(wake),
        )
        .unwrap()
    }
}
