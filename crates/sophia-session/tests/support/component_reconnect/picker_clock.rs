#![cfg(test)]

//! Moves a request's key press and sending or the start of the catalog scan
//! into the past, so expiry needs no real wait, and shows whether a request
//! is reserved for a picker but not yet sent.
use super::*;

impl ComponentCatalog {
    pub(in crate::live_session) fn age_open_request(&mut self, age: Duration) {
        let request = self.open_request.as_mut().expect("request pending");
        request.since -= age;
        if let Some(sent) = &mut request.sent {
            *sent -= age;
            self.age_first_focus(age);
        }
    }

    pub(in crate::live_session) fn age_first_focus(&mut self, age: Duration) {
        if let Some(focus) = self.first_focus.as_mut() {
            focus.deadline -= age;
        }
    }

    pub(in crate::live_session) fn accepted_at(&self) -> Instant {
        self.open_request.as_ref().unwrap().since
    }

    /// Stop before the service would ask the absent native display for a
    /// removal frame. The transport and its close obligations are real.
    pub(in crate::live_session) fn check_first_focus_at(
        &mut self,
        content: &mut NativeLauncherContentService,
        transport: &mut ShellTransportConnection<'_>,
        now: Instant,
    ) -> bool {
        self.expire_first_focus(content, transport, now).unwrap()
    }

    pub(in crate::live_session) fn age_scan(&mut self, age: Duration) {
        *self.started.as_mut().expect("scan started") -= age;
    }

    pub(in crate::live_session) fn scan_failed(&self) -> bool {
        self.scan_failed
    }

    pub(in crate::live_session) fn open_request_deferred(&self) -> bool {
        self.open_request
            .as_ref()
            .is_some_and(|request| request.opening.is_some() && request.sent.is_none())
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
