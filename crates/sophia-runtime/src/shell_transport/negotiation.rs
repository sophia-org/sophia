//! Protected peer negotiation shared by standalone and component owners.
use super::*;

impl ShellComponentTransport {
    /// Reserve the complete footprint before the supervisor launches a peer.
    /// This is operator-side storage preparation, not a negotiated capability.
    /// A refused reservation changes neither this connection nor a neighbor.
    /// The caller must disconnect this owner on launch failure or abandonment.
    pub fn reserve_content(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        limits: ContentLimits,
    ) -> Result<(), ShellTransportError> {
        self.reserve_content_with_profile(epochs, limits, crate::ContentStoreProfile::Legacy)
    }

    /// The Session role selects storage before any peer is accepted. A client
    /// request cannot change this profile or borrow another role's reservation.
    pub fn reserve_content_with_profile(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        limits: ContentLimits,
        profile: crate::ContentStoreProfile,
    ) -> Result<(), ShellTransportError> {
        self.reserve_with(epochs, limits, |epochs, limits| {
            epochs.admit_with_profile(limits, profile)
        })
    }

    #[cfg(feature = "experimental-output-bindings")]
    pub fn reserve_output_bars(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        limits: ContentLimits,
    ) -> Result<(), ShellTransportError> {
        self.reserve_with(
            epochs,
            limits,
            crate::ContentEpochRegistry::admit_output_bars,
        )
    }

    fn reserve_with(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        limits: ContentLimits,
        admit: impl FnOnce(
            &mut crate::ContentEpochRegistry,
            ContentLimits,
        ) -> Result<(), ContentStoreError>,
    ) -> Result<(), ShellTransportError> {
        if self.negotiation.is_some()
            || self.wire.is_some()
            || self.content_grant.is_some()
            || self.reserved_limits.is_some()
            || epochs.resources(self.store_grant).is_some()
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        if limits.grant.connection_epoch <= self.connection_epoch {
            return Err(ShellTransportError::InvalidConnectionEpoch);
        }
        admit(epochs, limits.clone())?;
        self.store_grant = limits.grant;
        self.reserved_limits = Some(limits);
        Ok(())
    }
}
