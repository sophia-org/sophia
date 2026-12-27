//! The Session's handle on routed input: the X frontend's queue with its
//! delivery recovery ledger, and before it the native windows.
use std::sync::mpsc::TrySendError;
use std::time::Instant;
#[cfg(all(target_os = "linux", feature = "native-session"))]
use std::{cell::RefCell, rc::Rc, sync::mpsc::Sender};

#[cfg(all(target_os = "linux", feature = "native-session"))]
use sophia_9p_authority::windows::WindowInputs;
use sophia_protocol::{
    AuthorityClientId, AuthorityClientInputDelivery, AuthorityInputDeliveryId,
    AuthorityInputDeliveryTicket, AuthorityRoutedInput,
};
use sophia_x_authority::XAuthorityRoutedInputSender;

/// Route failures keep the frontend's own error inside the box, so
/// diagnostics that classify it by downcast still see it.
type RouteResult<T> = Result<T, Box<dyn std::error::Error>>;

pub struct FrontendInput {
    sender: XAuthorityRoutedInputSender,
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    native: Option<super::native::NativeInput>,
}

impl FrontendInput {
    pub fn new(sender: XAuthorityRoutedInputSender) -> Self {
        Self {
            sender,
            #[cfg(all(target_os = "linux", feature = "native-session"))]
            native: None,
        }
    }

    /// From now on `windows` takes what is for one of its surfaces. `wake`
    /// rings the owner, who reads `deliveries`.
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    pub fn serve_native_windows(
        &mut self,
        windows: Rc<RefCell<WindowInputs>>,
        deliveries: Sender<AuthorityClientInputDelivery>,
        wake: sophia_wake::Notifier,
    ) {
        self.native = Some(super::native::NativeInput::new(windows, deliveries, wake));
    }

    /// What the seat's keys leave behind after the event `serial`, whoever
    /// hears it. The event itself may follow much later, or never.
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    pub fn keyboard(&self, serial: u64, state: sophia_engine::SeatKeySnapshot) {
        if let Some(native) = &self.native {
            native.keyboard(serial, state);
        }
    }

    /// After all events of a turn. `outside`: whether the pointer has gone where
    /// no surface is, if it moved. Motion that is still held is older.
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    pub fn settle_seat(
        &self,
        state: sophia_engine::SeatKeySnapshot,
        outside: Option<bool>,
        motion_held: bool,
    ) {
        if let Some(native) = &self.native {
            native.settle(state, outside, motion_held);
        }
    }

    /// The frontend's own sender, for X adapters that inject through it.
    #[cfg(feature = "native-session")]
    pub(crate) fn frontend_sender(&self) -> XAuthorityRoutedInputSender {
        self.sender.clone()
    }

    /// Whether a native window takes an event now that nobody at the seat made.
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    pub fn accepts(&self, surface: sophia_protocol::SurfaceId) -> bool {
        self.native.as_ref().is_some_and(|n| n.accepts(surface))
    }

    pub fn try_send(
        &self,
        route: AuthorityRoutedInput,
    ) -> Result<(), TrySendError<AuthorityRoutedInput>> {
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        if let Some(native) = &self.native
            && native.take(&route)
        {
            return Ok(());
        }
        self.sender.try_send(route)
    }

    pub fn send(
        &self,
        route: AuthorityRoutedInput,
    ) -> Result<(), std::sync::mpsc::SendError<AuthorityRoutedInput>> {
        self.sender.send(route)
    }

    /// Settles a delivery in the recovery ledger. False means the ledger did
    /// not hold it.
    pub fn observe_delivery(&self, receipt: AuthorityClientInputDelivery) -> bool {
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        if let Some(native) = &self.native
            && native.settled(receipt.delivery)
        {
            return true;
        }
        self.sender.observe_delivery(receipt)
    }

    pub fn capacity(&self) -> usize {
        self.sender.capacity()
    }

    pub fn delivery_ticket(
        &self,
        id: AuthorityInputDeliveryId,
    ) -> Option<AuthorityInputDeliveryTicket> {
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        if let Some(ticket) = self.native.as_ref().and_then(|native| native.ticket(id)) {
            return Some(ticket);
        }
        self.sender.delivery_ticket(id)
    }

    pub fn recover_input_deliveries(
        &self,
        now: Instant,
        revoke_all: bool,
    ) -> RouteResult<Vec<AuthorityInputDeliveryTicket>> {
        Ok(self.sender.recover_input_deliveries(now, revoke_all)?)
    }

    pub fn disconnect_input_client(&self, client: AuthorityClientId) -> RouteResult<()> {
        Ok(self.sender.disconnect_input_client(client)?)
    }

    pub fn set_synthetic_admitted(&self, admitted: bool) {
        self.sender.set_synthetic_admitted(admitted);
    }

    pub fn applied_control_epoch(&self) -> u64 {
        self.sender.applied_control_epoch()
    }

    pub fn advance_control_epoch(&self, next: u64) -> bool {
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        if let Some(native) = &self.native {
            native.leave();
        }
        self.sender.advance_control_epoch(next)
    }
}
