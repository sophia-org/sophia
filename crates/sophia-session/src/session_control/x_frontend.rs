//! The Session's handle on the client control routes: the X frontend's, and
//! that of the native windows, which the owner loop itself serves.
use std::sync::mpsc::{Sender, TrySendError};

use sophia_protocol::{AuthorityClientControlCommand, AuthorityControlCommand};
use sophia_x_authority::{XServerFrontendControlRouter, XServerFrontendRouteError};

use super::SessionControlSender;
#[cfg(all(target_os = "linux", feature = "native-session"))]
use crate::namespace_launch::native_windows::NativeWindows;

pub struct FrontendControl {
    router: XServerFrontendControlRouter,
    native_windows: Option<(Sender<AuthorityClientControlCommand>, sophia_wake::Notifier)>,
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
            native_windows: None,
            #[cfg(feature = "operator-trial")]
            native: None,
        }
    }

    /// `wake` rings the owner loop, which reads `commands` on its next pass.
    pub fn serve_native_windows(
        &mut self,
        commands: Sender<AuthorityClientControlCommand>,
        wake: sophia_wake::Notifier,
    ) {
        self.native_windows = Some((commands, wake));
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
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        if let Some((commands, wake)) = &self.native_windows
            && NativeWindows::is_native(command.client)
        {
            commands
                .send(command)
                .map_err(|_| TrySendError::Disconnected(command))?;
            wake.notify();
            return Ok(());
        }
        match self.router.route_control(command) {
            Ok(()) => {
                // A focus that goes to an X window leaves the native one.
                if let Some((commands, _)) = &self.native_windows
                    && matches!(
                        command.command,
                        AuthorityControlCommand::FocusSurface { .. }
                    )
                {
                    let _ = commands.send(command);
                }
                Ok(())
            }
            // Only a full client queue is retried; every other refusal ends
            // the command as a disconnected route.
            Err(XServerFrontendRouteError::ClientQueueFull { .. }) => {
                Err(TrySendError::Full(command))
            }
            Err(_) => Err(TrySendError::Disconnected(command)),
        }
    }
}
