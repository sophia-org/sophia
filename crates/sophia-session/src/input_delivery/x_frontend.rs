//! The Session's handle on routed input: the X frontend's queue with its
//! delivery recovery ledger, and before it the native windows.
use std::sync::mpsc::TrySendError;
use std::time::Instant;
#[cfg(all(target_os = "linux", feature = "native-session"))]
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc::Sender,
};

#[cfg(all(target_os = "linux", feature = "native-session"))]
use sophia_9p_authority::windows::WindowInputs;
use sophia_protocol::{
    AuthorityClientId, AuthorityClientInputDelivery, AuthorityInputDeliveryId,
    AuthorityInputDeliveryTicket, AuthorityRoutedInput,
};
use sophia_x_authority::XAuthorityRoutedInputSender;

use super::kept_keys::KeptKeys;

/// Route failures keep the frontend's own error inside the box, so
/// diagnostics that classify it by downcast still see it.
type RouteResult<T> = Result<T, Box<dyn std::error::Error>>;

pub struct FrontendInput {
    sender: XAuthorityRoutedInputSender,
    kept: KeptKeys,
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    native: Option<super::native::NativeInput>,
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    outside: Cell<bool>,
    /// The seat whose pointer the X side was last told is in an X window.
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    in_x: Cell<Option<sophia_protocol::SeatId>>,
}

impl FrontendInput {
    pub fn new(sender: XAuthorityRoutedInputSender) -> Self {
        Self {
            sender,
            kept: KeptKeys::default(),
            #[cfg(all(target_os = "linux", feature = "native-session"))]
            native: None,
            #[cfg(all(target_os = "linux", feature = "native-session"))]
            outside: Cell::default(),
            #[cfg(all(target_os = "linux", feature = "native-session"))]
            in_x: Cell::default(),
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
        self.outside.set(outside.unwrap_or(self.outside.get()));
        let gone = self.outside.get() && !motion_held;
        if let Some(native) = &self.native {
            native.settle(state, gone);
        }
        if gone {
            self.leave_x();
        }
    }

    /// Tells the X side once that the pointer left its windows. What a full
    /// queue refuses is said again after the next turn.
    #[cfg(all(target_os = "linux", feature = "native-session"))]
    fn leave_x(&self) {
        if let Some(seat) = self.in_x.get()
            && self.sender.pointer_left(seat)
        {
            self.in_x.set(None);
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

    /// Whether the keys pressed from now on stay in the X window they are
    /// for, whatever focus or grab its client has elsewhere.
    pub fn keep_keys(&self, on: bool) {
        self.kept.keep(on);
    }

    /// A window that is gone gets no release any more.
    pub fn forget_keys(&self, surface: sophia_protocol::SurfaceId) {
        self.kept.forget(surface);
    }

    pub fn try_send(
        &self,
        mut route: AuthorityRoutedInput,
    ) -> Result<(), TrySendError<AuthorityRoutedInput>> {
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        if let Some(native) = &self.native
            && native.take(&route)
        {
            if seat_pointer(&route).is_some() {
                self.leave_x();
            }
            return Ok(());
        }
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        let seat = seat_pointer(&route);
        self.kept.mark(&mut route);
        self.sender.try_send(route)?;
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        self.in_x.set(seat.or(self.in_x.get()));
        Ok(())
    }

    pub fn send(
        &self,
        mut route: AuthorityRoutedInput,
    ) -> Result<(), std::sync::mpsc::SendError<AuthorityRoutedInput>> {
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        let seat = seat_pointer(&route);
        self.kept.mark(&mut route);
        self.sender.send(route)?;
        #[cfg(all(target_os = "linux", feature = "native-session"))]
        self.in_x.set(seat.or(self.in_x.get()));
        Ok(())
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
        self.kept.clear();
        self.sender.advance_control_epoch(next)
    }
}

/// The seat, if the event is of its own pointer.
#[cfg(all(target_os = "linux", feature = "native-session"))]
fn seat_pointer(route: &AuthorityRoutedInput) -> Option<sophia_protocol::SeatId> {
    (route.origin == sophia_protocol::AuthorityRoutedInputOrigin::Physical
        && !matches!(
            route.request.kind,
            sophia_protocol::InputEventKind::Key { .. }
        ))
    .then_some(route.request.seat)
}
