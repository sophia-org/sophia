//! The Session's handle on the X frontend's client control route.
use std::sync::mpsc::TrySendError;

use sophia_protocol::AuthorityClientControlCommand;
use sophia_x_authority::{XServerFrontendControlRouter, XServerFrontendRouteError};

use super::SessionControlSender;

pub struct FrontendControl {
    router: XServerFrontendControlRouter,
}

impl FrontendControl {
    pub fn new(router: XServerFrontendControlRouter) -> Self {
        Self { router }
    }
}

impl SessionControlSender for FrontendControl {
    fn try_send_control(
        &self,
        command: AuthorityClientControlCommand,
    ) -> Result<(), TrySendError<AuthorityClientControlCommand>> {
        match self.router.route_control(command) {
            Ok(()) => Ok(()),
            // Only a full client queue is retried; every other refusal ends
            // the command as a disconnected route.
            Err(XServerFrontendRouteError::ClientQueueFull { .. }) => {
                Err(TrySendError::Full(command))
            }
            Err(_) => Err(TrySendError::Disconnected(command)),
        }
    }
}
