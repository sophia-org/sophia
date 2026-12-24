#![cfg(test)]

//! Moves a request's key press into the past, so expiry needs no real wait.
use super::*;

impl ComponentCatalog {
    pub(in crate::live_session) fn age_open_request(&mut self, age: Duration) {
        let request = self.open_request.as_mut().expect("request pending");
        request.since -= age;
    }
}
