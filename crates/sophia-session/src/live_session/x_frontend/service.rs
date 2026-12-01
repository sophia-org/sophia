//! The run loop's handle on the X frontend's service queue.
//!
//! The queue, its wake and its FIFO order belong to the X frontend and are
//! used as they are. This adapter only names what travels: the run loop hands
//! over protocol records, and an update is bound here to the reply channel
//! its caller made. A refused send returns exactly what was offered.
use std::sync::mpsc::{SendError, SyncSender, TrySendError};

use sophia_protocol::{
    AuthorityAllocationPreferences, AuthorityAllocationUpdate, AuthorityOutputUpdateOutcome,
    AuthorityServiceCommand, OutputTopologySnapshot,
};
use sophia_x_authority::XServerFrontendServiceCommand as XCommand;

use crate::live_session::SessionSender;

/// An output topology update with the channel its outcome is reported on.
pub(in crate::live_session) type OutputTopologyRequest = (
    OutputTopologySnapshot,
    SyncSender<AuthorityOutputUpdateOutcome>,
);

/// An allocation preference update with the channel its outcome is reported on.
pub(in crate::live_session) type AllocationPreferencesRequest = (
    AuthorityAllocationPreferences,
    SyncSender<AuthorityAllocationUpdate>,
);

#[derive(Clone, Copy)]
pub(in crate::live_session) struct FrontendService<'a> {
    sender: &'a dyn SessionSender<XCommand>,
}

impl<'a> FrontendService<'a> {
    pub(in crate::live_session) fn new(sender: &'a dyn SessionSender<XCommand>) -> Self {
        Self { sender }
    }

    /// The queue itself, for the render-device adapter: installing a device
    /// bundle and marking a generation lost are X operations and stay there.
    pub(in crate::live_session) fn device_commands(&self) -> &'a dyn SessionSender<XCommand> {
        self.sender
    }

    pub(in crate::live_session) fn notify_capacity(&self) {
        self.sender.notify_capacity();
    }

    pub(in crate::live_session) fn send(
        &self,
        command: AuthorityServiceCommand,
    ) -> Result<(), SendError<AuthorityServiceCommand>> {
        self.sender
            .send(x_command(command))
            .map_err(|_| SendError(command))
    }

    pub(in crate::live_session) fn try_send(
        &self,
        command: AuthorityServiceCommand,
    ) -> Result<(), TrySendError<AuthorityServiceCommand>> {
        self.sender
            .try_send(x_command(command))
            .map_err(|error| match error {
                TrySendError::Full(_) => TrySendError::Full(command),
                TrySendError::Disconnected(_) => TrySendError::Disconnected(command),
            })
    }

    pub(in crate::live_session) fn update_output_topology(
        &self,
        snapshot: OutputTopologySnapshot,
        acknowledgement: SyncSender<AuthorityOutputUpdateOutcome>,
    ) -> Result<(), SendError<OutputTopologyRequest>> {
        self.sender
            .send(XCommand::UpdateOutputTopology {
                snapshot,
                acknowledgement,
            })
            .map_err(|SendError(command)| SendError(output_topology_request(command)))
    }

    pub(in crate::live_session) fn try_update_allocation_preferences(
        &self,
        snapshot: AuthorityAllocationPreferences,
        acknowledgement: SyncSender<AuthorityAllocationUpdate>,
    ) -> Result<(), TrySendError<AllocationPreferencesRequest>> {
        self.sender
            .try_send(XCommand::UpdateWindowAllocationPreferences {
                snapshot,
                acknowledgement,
            })
            .map_err(|error| match error {
                TrySendError::Full(command) => {
                    TrySendError::Full(allocation_preferences_request(command))
                }
                TrySendError::Disconnected(command) => {
                    TrySendError::Disconnected(allocation_preferences_request(command))
                }
            })
    }
}

fn x_command(command: AuthorityServiceCommand) -> XCommand {
    match command {
        AuthorityServiceCommand::StopAccepting => XCommand::StopAccepting,
        AuthorityServiceCommand::DrainAndDisconnect => XCommand::DrainAndDisconnect,
        AuthorityServiceCommand::StopAndDisconnect => XCommand::StopAndDisconnect,
        AuthorityServiceCommand::RevokeAdmission { admission } => {
            XCommand::RevokeAdmission { admission }
        }
    }
}

// A channel returns the value it refused, so the other arms cannot be reached.
fn output_topology_request(command: XCommand) -> OutputTopologyRequest {
    match command {
        XCommand::UpdateOutputTopology {
            snapshot,
            acknowledgement,
        } => (snapshot, acknowledgement),
        _ => unreachable!("the service queue returned a command it was not given"),
    }
}

fn allocation_preferences_request(command: XCommand) -> AllocationPreferencesRequest {
    match command {
        XCommand::UpdateWindowAllocationPreferences {
            snapshot,
            acknowledgement,
        } => (snapshot, acknowledgement),
        _ => unreachable!("the service queue returned a command it was not given"),
    }
}
