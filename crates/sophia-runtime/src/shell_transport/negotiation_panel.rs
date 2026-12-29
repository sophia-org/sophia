//! A conformance-only Session transfer and the independent GPU sheet.
//! A pending handshake owns the selection. Installing, refusing or
//! dropping it leaves no selector on the next connection.
use super::*;

// Exact revision and mask from protocol/sophia-shell-transfer-v1.kdl.
// These never extend the ordinary shell negotiation range.
pub(super) const REVISION: u16 = 18;
const TRANSFER: u64 = 1 << 27;
const BASE: u64 = SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION;
pub(super) const WELCOME: u64 =
    BASE | TRANSFER | sophia_protocol::SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION;
pub(super) const RETAINED: u64 = WELCOME | sophia_protocol::shell_files::SHELL_FRAME_CAPABILITY;

pub(super) fn transfer_profile(capabilities: u64) -> bool {
    capabilities == WELCOME
        || (cfg!(feature = "experimental-native-frame-transaction") && capabilities == RETAINED)
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
pub(super) const SHEET_WELCOME: u64 =
    BASE | (1 << 26) | sophia_protocol::SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION;

#[derive(Clone, Copy)]
pub(super) enum Profile {
    Bytes,
    #[cfg(feature = "experimental-native-frame-transaction")]
    Retained,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    Sheet,
}

impl Profile {
    fn is_transfer(self) -> bool {
        match self {
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Self::Sheet => false,
            _ => true,
        }
    }
}

const GRANTED: ShellContentAdmissionPolicy = ShellContentAdmissionPolicy::Granted {
    discrete_input: true,
};

impl ShellComponentTransport {
    /// Call before handing a path to a protected child.
    #[cfg(feature = "experimental-resident-transfer")]
    pub fn prepare_panel_listener(&mut self) -> Result<(), ShellTransportError> {
        if self.wire.is_some() || self.negotiation.is_some() {
            return Err(ShellTransportError::WrongContentGrant);
        }
        Ok(self.endpoint.prepare_panel()?)
    }

    /// A reservation or launch can fail before there is a peer to disconnect.
    #[cfg(feature = "experimental-resident-transfer")]
    pub fn cancel_panel_listener(&mut self) {
        if self.endpoint.active_peer().is_none() && self.negotiation.is_none() {
            self.endpoint.restore_ordinary();
        }
    }

    /// A trial launch must have its own authenticated stream and already
    /// reserved bar epoch. Never configure a listener for old image sources.
    pub fn begin_panel_file_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        self.begin_private_panel(epochs, connection_epoch, timeout, policy, Profile::Bytes)
    }

    /// Explicitly select retained-only frames for a conformance peer.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn begin_retained_panel_file_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        self.begin_private_panel(epochs, connection_epoch, timeout, policy, Profile::Retained)
    }

    fn begin_private_panel(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        profile: Profile,
    ) -> Result<(), ShellTransportError> {
        // A protected peer alone cannot establish the host storage guarantees.
        if !cfg!(any(test, feature = "test-support")) && profile.is_transfer() {
            return Err(ShellTransportError::UnsupportedRevision);
        }
        #[cfg(feature = "experimental-resident-transfer")]
        if !self.endpoint.has_panel_listener() {
            return Err(ShellTransportError::WrongContentGrant);
        }
        if !self.authentication_required
            || self.authentication.is_none()
            || self.image_config.is_some()
            || self
                .reserved_limits
                .as_ref()
                .is_none_or(|l| l.grant != self.store_grant)
            || epochs.profile(self.store_grant) != Some(crate::ContentStoreProfile::Legacy)
            || policy != GRANTED
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        self.begin_file_negotiation(epochs, connection_epoch, timeout, policy)?;
        self.negotiation.as_mut().expect("new handshake").panel = Some(profile);
        Ok(())
    }

    pub(super) fn select_panel_negotiation(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        epoch: u64,
        policy: ShellContentAdmissionPolicy,
        hello: ShellV1ClientHello,
    ) -> Result<(ShellV1ServerWelcome, Option<ContentLimits>), ShellTransportError> {
        let owner = self
            .negotiation
            .as_ref()
            .ok_or(ShellTransportError::WrongContentGrant)?;
        let (revision, welcome) = match owner.panel.ok_or(ShellTransportError::WrongContentGrant)? {
            Profile::Bytes => (REVISION, WELCOME),
            #[cfg(feature = "experimental-native-frame-transaction")]
            Profile::Retained => (REVISION, RETAINED),
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Profile::Sheet => (17, SHEET_WELCOME),
        };
        if (hello.minimum_revision, hello.maximum_revision) != (revision, revision) {
            return Err(ShellTransportError::UnsupportedRevision);
        }
        if hello.required_capabilities
            != welcome & !sophia_protocol::SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION
        {
            return Err(ShellTransportError::MissingCapability);
        }
        if !self.authentication_required
            || self.image_config.is_some()
            || policy != GRANTED
            || self.store_grant.connection_epoch != epoch
            || self
                .reserved_limits
                .as_ref()
                .is_none_or(|l| l.grant != self.store_grant)
            || epochs.profile(self.store_grant) != Some(crate::ContentStoreProfile::Legacy)
            || owner.epoch != epoch
            || owner.policy != policy
            || owner.descriptor
            || owner.frame_transactions
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        // Reuse the exact policy for the five bar functions. There is
        // only one hello on the wire. No r10 source or r13 frame state.
        let base = sophia_protocol::SOPHIA_SHELL_INDICATOR_REVISION;
        let (mut selected, limits) = self.select_legacy_negotiation(
            epochs,
            epoch,
            policy,
            ShellV1ClientHello {
                minimum_revision: base,
                maximum_revision: base,
                required_capabilities: BASE,
            },
        )?;
        if limits.as_ref().is_none_or(|l| l.grant != self.store_grant)
            || selected.capabilities != WELCOME & !TRANSFER
        {
            return Err(ShellTransportError::MissingCapability);
        }
        selected.selected_revision = revision;
        selected.capabilities = welcome;
        Ok((selected, limits))
    }
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
impl ShellComponentTransport {
    /// Owner selection precedes the offer. A client cannot upgrade a
    /// byte connection, choose the sheet by itself or downgrade in place.
    pub fn begin_sheet_file_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        self.begin_private_panel(epochs, epoch, timeout, policy, Profile::Sheet)
    }
}
