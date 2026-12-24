#![cfg(test)]

//! Moves a request's key press into the past, so expiry needs no real wait,
//! and shows whether a request is reserved for a picker but not yet sent.
use super::*;

impl ComponentCatalog {
    pub(in crate::live_session) fn age_open_request(&mut self, age: Duration) {
        let request = self.open_request.as_mut().expect("request pending");
        request.since -= age;
    }

    pub(in crate::live_session) fn open_request_deferred(&self) -> bool {
        self.open_request
            .as_ref()
            .is_some_and(|request| request.opening.is_some() && !request.sent)
    }

    pub(in crate::live_session) fn catalog_ready(&self, grant: ContentGrant) -> bool {
        self.publication(grant)
            .is_some_and(|publication| publication.published().is_some())
    }

    /// Opaque, because the request type is private to this module.
    pub(in crate::live_session) fn set_aside_open_request(&mut self) -> Box<dyn std::any::Any> {
        Box::new(self.open_request.take())
    }

    pub(in crate::live_session) fn restore_open_request(
        &mut self,
        request: Box<dyn std::any::Any>,
    ) {
        self.open_request = *request.downcast().expect("a request set aside");
    }
}
