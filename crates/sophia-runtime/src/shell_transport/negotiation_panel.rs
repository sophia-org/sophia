//! One disposable handshake. Neither number is a public allocation.
//! A pending handshake owns the selection. Installing, refusing or
//! dropping it leaves no selector on the next connection.
use super::*;

const REVISION: u16 = 16;
const TRANSFER: u64 = 1 << 25;
const BASE: u64 = SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION;
pub(super) const WELCOME: u64 =
    BASE | TRANSFER | sophia_protocol::SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION;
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
        self.negotiation.as_mut().expect("new handshake").panel = true;
        Ok(())
    }

    pub(super) fn select_panel_negotiation(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        epoch: u64,
        policy: ShellContentAdmissionPolicy,
        hello: ShellV1ClientHello,
    ) -> Result<(ShellV1ServerWelcome, Option<ContentLimits>), ShellTransportError> {
        if (hello.minimum_revision, hello.maximum_revision) != (REVISION, REVISION) {
            return Err(ShellTransportError::UnsupportedRevision);
        }
        if hello.required_capabilities != BASE | TRANSFER {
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
            || self.negotiation.as_ref().is_none_or(|n| {
                !n.panel
                    || n.epoch != epoch
                    || n.policy != policy
                    || n.descriptor
                    || n.frame_transactions
            })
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
        selected.selected_revision = REVISION;
        selected.capabilities = WELCOME;
        Ok((selected, limits))
    }
}
