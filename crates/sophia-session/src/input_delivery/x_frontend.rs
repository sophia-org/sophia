//! The Session's handle on the X frontend's routed input queue and its
//! delivery recovery ledger.
use std::sync::mpsc::TrySendError;
use std::time::Instant;

use sophia_protocol::{
    AuthorityClientId, AuthorityClientInputDelivery, AuthorityInputDeliveryId,
    AuthorityInputDeliveryTicket, AuthorityRoutedInput,
};
use sophia_x_authority::XAuthorityRoutedInputSender;

/// Route failures keep the frontend's own error inside the box, so
/// diagnostics that classify it by downcast still see it.
type RouteResult<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Clone)]
pub struct FrontendInput {
    sender: XAuthorityRoutedInputSender,
}

impl FrontendInput {
    pub fn new(sender: XAuthorityRoutedInputSender) -> Self {
        Self { sender }
    }

    /// The frontend's own sender, for X adapters that inject through it.
    #[cfg(feature = "native-session")]
    pub(crate) fn frontend_sender(&self) -> XAuthorityRoutedInputSender {
        self.sender.clone()
    }

    pub fn try_send(
        &self,
        route: AuthorityRoutedInput,
    ) -> Result<(), TrySendError<AuthorityRoutedInput>> {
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
        self.sender.observe_delivery(receipt)
    }

    pub fn capacity(&self) -> usize {
        self.sender.capacity()
    }

    pub fn delivery_ticket(
        &self,
        id: AuthorityInputDeliveryId,
    ) -> Option<AuthorityInputDeliveryTicket> {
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
        self.sender.advance_control_epoch(next)
    }
}

/// The X authority's evdev key mapper, as the owner loop holds it.
///
/// It decides whether a key can be delivered at all and reports the X
/// keycode and the core modifier state from before the transition. Those
/// values are the X frontend's and reach only X-shaped consumers; the routed
/// record still carries the original evdev event.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FrontendKeyMapper(sophia_x_authority::XCoreKeyboardMapper);

impl FrontendKeyMapper {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_locks(caps_lock: bool, num_lock: bool) -> Self {
        Self(sophia_x_authority::XCoreKeyboardMapper::with_locks(
            caps_lock, num_lock,
        ))
    }

    pub fn map_evdev_key(&mut self, evdev_keycode: u32, pressed: bool) -> Option<(u8, u16)> {
        self.0.map_evdev_key(evdev_keycode, pressed)
    }

    pub fn modifier_mask(self) -> u16 {
        self.0.modifier_mask()
    }
}

/// Which keys repeat, read from the one keymap this owner compiles.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrontendKeyRepeat(sophia_x_authority::XkbKeymapSnapshot);

impl FrontendKeyRepeat {
    pub fn new(
        config: &sophia_x_authority::XkbRmlvoConfig,
    ) -> Result<Self, sophia_x_authority::XkbKeyboardError> {
        sophia_x_authority::XkbKeymapSnapshot::new(config).map(Self)
    }

    pub fn evdev_key_repeats(&self, evdev_keycode: u32) -> bool {
        self.0.evdev_key_repeats(evdev_keycode)
    }
}
