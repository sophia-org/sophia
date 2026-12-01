//! The run loop's side of the explicit pointer grab exchange.
//!
//! The bridge, its request gate and its deadlines belong to the X authority.
//! The owner half is wrapped here so the run loop reads requests and answers
//! them in protocol records.
use std::num::NonZeroUsize;
use std::sync::mpsc::TryRecvError;

use sophia_protocol::{
    AuthorityExplicitPointerGrabRequest, AuthorityExplicitPointerGrabRequestId,
    AuthorityExplicitPointerGrabResponse,
};
use sophia_x_authority::{
    XAuthorityExplicitPointerGrabClient, XAuthorityExplicitPointerGrabOwner,
    XAuthorityExplicitPointerGrabResponseDisposition, x_authority_explicit_pointer_grab_bridge,
};

type GrabError = Box<dyn std::error::Error>;

/// Whether an answer reached the client that asked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::live_session) enum PointerGrabAnswer {
    Delivered,
    /// The caller gave up, the bridge closed or the deadline passed; whatever
    /// the answer granted must be undone.
    Cancelled,
}

pub(in crate::live_session) struct FrontendPointerGrabs {
    owner: XAuthorityExplicitPointerGrabOwner,
}

impl FrontendPointerGrabs {
    /// Builds the bridge. The client half goes to the frontend configuration;
    /// a queued request rings `owner_wake`.
    pub(in crate::live_session) fn bridge(
        capacity: NonZeroUsize,
        owner_wake: sophia_wake::Notifier,
    ) -> (XAuthorityExplicitPointerGrabClient, Self) {
        let (client, owner) = x_authority_explicit_pointer_grab_bridge(capacity);
        client.set_owner_wake(owner_wake);
        (client, Self::new(owner))
    }

    pub(in crate::live_session) fn new(owner: XAuthorityExplicitPointerGrabOwner) -> Self {
        Self { owner }
    }

    pub(in crate::live_session) fn try_recv(
        &self,
    ) -> Result<AuthorityExplicitPointerGrabRequest, TryRecvError> {
        self.owner.try_recv()
    }

    pub(in crate::live_session) fn respond(
        &self,
        id: AuthorityExplicitPointerGrabRequestId,
        response: AuthorityExplicitPointerGrabResponse,
    ) -> Result<PointerGrabAnswer, GrabError> {
        Ok(match self.owner.respond(id, response)? {
            XAuthorityExplicitPointerGrabResponseDisposition::Delivered => {
                PointerGrabAnswer::Delivered
            }
            XAuthorityExplicitPointerGrabResponseDisposition::Cancelled => {
                PointerGrabAnswer::Cancelled
            }
        })
    }

    pub(in crate::live_session) fn is_cancelled(
        &self,
        id: AuthorityExplicitPointerGrabRequestId,
    ) -> Result<bool, GrabError> {
        Ok(self.owner.is_cancelled(id)?)
    }

    pub(in crate::live_session) fn pending(&self) -> usize {
        self.owner.pending()
    }
}
