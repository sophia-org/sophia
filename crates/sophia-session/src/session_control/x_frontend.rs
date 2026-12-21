//! The Session's handle on the X frontend's client control route.
use std::sync::mpsc::TrySendError;

use sophia_protocol::AuthorityClientControlCommand;
use sophia_x_authority::{XServerFrontendControlRouter, XServerFrontendRouteError};

use super::SessionControlSender;

pub struct FrontendControl {
    router: XServerFrontendControlRouter,
    #[cfg(feature = "operator-trial")]
    native: Option<(
        sophia_protocol::AuthorityClientId,
        std::sync::mpsc::SyncSender<AuthorityClientControlCommand>,
    )>,
}

impl FrontendControl {
    pub fn new(router: XServerFrontendControlRouter) -> Self {
        Self {
            router,
            #[cfg(feature = "operator-trial")]
            native: None,
        }
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn trial_client(
        &mut self,
        client: sophia_protocol::AuthorityClientId,
        sender: std::sync::mpsc::SyncSender<AuthorityClientControlCommand>,
    ) {
        self.native = Some((client, sender));
    }
}

impl SessionControlSender for FrontendControl {
    fn try_send_control(
        &self,
        command: AuthorityClientControlCommand,
    ) -> Result<(), TrySendError<AuthorityClientControlCommand>> {
        #[cfg(feature = "operator-trial")]
        if let Some((client, sender)) = &self.native
            && command.client == *client
        {
            return sender.try_send(command);
        }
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
