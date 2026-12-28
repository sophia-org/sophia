#![cfg(test)]
//! Access to the byte receiver for the store-independent protocol tests.
use super::*;

impl<I: Input> PanelReceiver<I> {
    pub(crate) fn fixture_input(&mut self) -> &mut Receiver<I> {
        &mut self.input
    }

    pub(crate) fn into_fixture_input(self) -> Receiver<I> {
        self.input
    }
}
