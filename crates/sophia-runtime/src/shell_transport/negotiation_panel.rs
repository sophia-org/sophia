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

// Isolated conformance profile. A client cannot select this path
// through an ordinary negotiation, even when both trials are compiled.
pub(super) const PULL_REVISION: u16 = 19;
const PULL: u64 = (WELCOME & !TRANSFER) | (1 << 28);
const LAUNCHER: u64 = sophia_protocol::SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
    | sophia_protocol::SOPHIA_SHELL_CAPABILITY_NATIVE_LAUNCHER;
pub(super) const LAUNCHER_PULL: u64 = LAUNCHER | (1 << 28);
const PULL_RETAINED: u64 = PULL | sophia_protocol::shell_files::SHELL_FRAME_CAPABILITY;
pub(super) const PAIRED_BAR: u64 = PULL_RETAINED | (1 << 29);
/// `TARGET_POINTER` of draft revision 20.
pub(super) const POINTER: u64 = 1 << 30;

/// Draft revision 20 of the paired bar. Without an extension its mask is the
/// one of revision 19.
pub(super) const R20_REVISION: u16 = 20;
/// The extensions that a client can select. Only a bar that the operator put on
/// revision 20 gets here. The transport serves every pointer record, and Session
/// decides when to send one.
#[cfg(all(
    feature = "experimental-target-pointer",
    target_os = "linux",
    target_arch = "x86_64"
))]
const IMPLEMENTED: u64 = POINTER;

/// Negotiated masks for a two-source bar. A solitary source can never
/// provide this profile, even when the peer knows the extension bit.
#[cfg(feature = "experimental-output-bindings")]
pub(super) fn output_bar(caps: u64) -> bool {
    use sophia_protocol::shell_r22::selection::BASE;
    caps == BASE | 2 || caps == BASE | 2 | POINTER
}

pub(super) fn output_revision(revision: u16) -> bool {
    #[cfg(feature = "experimental-output-bindings")]
    if revision == sophia_protocol::shell_r22::selection::REVISION {
        return true;
    }
    let _ = revision;
    false
}

/// The paired bar at revision 19 or 20, with or without pointer events.
pub(super) fn paired_bar(caps: u64) -> bool {
    caps == PAIRED_BAR
        || (cfg!(feature = "experimental-target-pointer") && caps == PAIRED_BAR | POINTER)
}

pub(super) fn pull_profile(caps: u64) -> bool {
    cfg!(all(
        feature = "experimental-resident-transfer",
        target_arch = "x86_64",
        target_os = "linux"
    )) && (caps == PULL
        || {
            #[cfg(feature = "experimental-output-bindings")]
            {
                output_bar(caps)
            }
            #[cfg(not(feature = "experimental-output-bindings"))]
            {
                false
            }
        }
        || (cfg!(feature = "native-pixel-pull") && (caps == LAUNCHER_PULL || paired_bar(caps)))
        || (cfg!(feature = "experimental-native-frame-transaction") && caps == PULL_RETAINED))
}
pub(super) fn transfer_revision(revision: u16) -> bool {
    revision == REVISION
        || revision == PULL_REVISION
        || revision == R20_REVISION
        || output_revision(revision)
}
pub(super) fn matches_revision(revision: u16, caps: u64) -> bool {
    #[cfg(feature = "experimental-output-bindings")]
    if output_revision(revision) || output_bar(caps) {
        return output_revision(revision) && output_bar(caps) && transfer_profile(caps);
    }
    transfer_profile(caps)
        && if revision == PULL_REVISION {
            pull_profile(caps) && caps & POINTER == 0
        } else if revision == R20_REVISION {
            cfg!(feature = "experimental-target-pointer") && paired_bar(caps)
        } else {
            revision == REVISION && !pull_profile(caps)
        }
}
pub(super) fn retained_profile(caps: u64) -> bool {
    #[cfg(feature = "experimental-output-bindings")]
    if output_bar(caps) {
        return transfer_profile(caps);
    }
    transfer_profile(caps) && (matches!(caps, RETAINED | PULL_RETAINED) || paired_bar(caps))
}
pub(super) fn transfer_profile(capabilities: u64) -> bool {
    pull_profile(capabilities)
        || capabilities == WELCOME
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
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    Pull(bool),
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    Popout,
    #[cfg(all(
        feature = "experimental-target-pointer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    R20(crate::ContentPointerPermissions),
    #[cfg(all(
        feature = "experimental-output-bindings",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    Outputs(crate::ContentPointerPermissions),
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
    /// What a connection with these capabilities is permitted. A capability
    /// grants nothing, and without it nothing is granted.
    #[cfg(feature = "experimental-target-pointer")]
    pub(super) fn pointer_permissions(self, capabilities: u64) -> crate::ContentPointerPermissions {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        if let Self::R20(pointer) = self
            && capabilities & POINTER != 0
        {
            return pointer;
        }
        #[cfg(all(
            feature = "experimental-output-bindings",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if let Self::Outputs(pointer) = self
            && capabilities & POINTER != 0
        {
            return pointer;
        }
        let _ = capabilities;
        Default::default()
    }

    fn native(self) -> bool {
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        {
            #[cfg(feature = "experimental-target-pointer")]
            if matches!(self, Self::R20(_)) {
                return true;
            }
            #[cfg(feature = "experimental-output-bindings")]
            if matches!(self, Self::Outputs(_)) {
                return true;
            }
            matches!(self, Self::Pull(_) | Self::Popout)
        }
        #[cfg(not(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        )))]
        {
            false
        }
    }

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

    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    pub fn begin_pull_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        retained: bool,
    ) -> Result<(), ShellTransportError> {
        if retained && !cfg!(feature = "experimental-native-frame-transaction") {
            return Err(ShellTransportError::UnsupportedRevision);
        }
        self.begin_private_panel(epochs, epoch, timeout, policy, Profile::Pull(retained))
    }

    /// Select only for a protected bar with both destination pairs prepaid.
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn begin_popout_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        self.begin_private_panel(epochs, epoch, timeout, policy, Profile::Popout)
    }

    /// Revision 20 alone, for the same bar as [`Self::begin_popout_negotiation`].
    /// The peer cannot reach it from revision 19, or fall back to 19 here.
    /// `pointer` is what the operator allows. It takes effect only if the peer
    /// also selects the capability.
    #[cfg(all(
        feature = "experimental-target-pointer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn begin_r20_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        pointer: crate::ContentPointerPermissions,
    ) -> Result<(), ShellTransportError> {
        self.begin_private_panel(epochs, epoch, timeout, policy, Profile::R20(pointer))
    }

    #[cfg(all(
        feature = "experimental-output-bindings",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn begin_output_bar_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        pointer: crate::ContentPointerPermissions,
    ) -> Result<(), ShellTransportError> {
        self.begin_private_panel(epochs, epoch, timeout, policy, Profile::Outputs(pointer))
    }

    fn begin_private_panel(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        profile: Profile,
    ) -> Result<(), ShellTransportError> {
        #[cfg(all(
            feature = "experimental-output-bindings",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if matches!(profile, Profile::Outputs(_))
            != epochs
                .resources(self.store_grant)
                .is_some_and(|s| s.funds_popout())
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        // A protected peer alone cannot establish the host storage guarantees.
        if !cfg!(any(test, feature = "test-support")) && profile.is_transfer() && !profile.native()
        {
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
            || !(epochs.profile(self.store_grant) == Some(crate::ContentStoreProfile::Legacy)
                || (profile.native()
                    && epochs.profile(self.store_grant)
                        == Some(crate::ContentStoreProfile::NativeLauncher)))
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
        let profile = owner.panel.ok_or(ShellTransportError::WrongContentGrant)?;
        let launcher =
            epochs.profile(self.store_grant) == Some(crate::ContentStoreProfile::NativeLauncher);
        let (revision, welcome) = match profile {
            #[cfg(all(
                feature = "native-pixel-pull",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Profile::Pull(false) if launcher => (PULL_REVISION, LAUNCHER_PULL),
            #[cfg(all(
                feature = "native-pixel-pull",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Profile::Pull(true) if launcher => return Err(ShellTransportError::MissingCapability),
            #[cfg(all(
                feature = "native-pixel-pull",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Profile::Popout if launcher => return Err(ShellTransportError::MissingCapability),
            #[cfg(all(
                feature = "native-pixel-pull",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Profile::Popout => (PULL_REVISION, PAIRED_BAR),
            #[cfg(all(
                feature = "experimental-target-pointer",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Profile::R20(_) if launcher => return Err(ShellTransportError::MissingCapability),
            #[cfg(all(
                feature = "experimental-target-pointer",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Profile::R20(_) => (
                R20_REVISION,
                sophia_protocol::shell_r20::select(hello, IMPLEMENTED)
                    .ok_or(ShellTransportError::MissingCapability)?,
            ),
            #[cfg(all(
                feature = "experimental-output-bindings",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Profile::Outputs(_) => {
                use sophia_protocol::shell_r22::selection;
                if launcher
                    || !epochs
                        .resources(self.store_grant)
                        .is_some_and(|s| s.funds_popout())
                {
                    return Err(ShellTransportError::WrongContentGrant);
                }
                (
                    selection::REVISION,
                    selection::select(hello, IMPLEMENTED)
                        .ok_or(ShellTransportError::MissingCapability)?,
                )
            }
            Profile::Bytes => (REVISION, WELCOME),
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer"
            ))]
            Profile::Pull(retained) => (PULL_REVISION, if retained { PULL_RETAINED } else { PULL }),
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
            || !(epochs.profile(self.store_grant) == Some(crate::ContentStoreProfile::Legacy)
                || (profile.native()
                    && epochs.profile(self.store_grant)
                        == Some(crate::ContentStoreProfile::NativeLauncher)))
            || owner.epoch != epoch
            || owner.policy != policy
            || owner.descriptor
            || owner.frame_transactions
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        if launcher {
            // Reuse the protected launcher policy. Only this role gets the
            // catalogue. Its epoch cannot acquire bar or retained-frame bits.
            let base = sophia_protocol::SOPHIA_SHELL_NATIVE_LAUNCHER_REVISION;
            let (mut selected, limits) = self.select_native_launcher_negotiation(
                epoch,
                policy,
                ShellV1ClientHello {
                    minimum_revision: base,
                    maximum_revision: base,
                    required_capabilities: LAUNCHER,
                },
            )?;
            if welcome != LAUNCHER_PULL || selected.capabilities != LAUNCHER {
                return Err(ShellTransportError::MissingCapability);
            }
            selected.selected_revision = revision;
            selected.capabilities = welcome;
            return Ok((selected, limits));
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
        #[cfg(feature = "native-pixel-pull")]
        if paired_bar(welcome) || output_revision(revision) {
            let candidates = epochs
                .active_candidates_mut(self.store_grant)
                .ok_or(ShellTransportError::WrongContentGrant)?;
            // Only the single-output profile has one connection-wide pair.
            // Each revision 22 stream validates its own binding's pictures.
            if paired_bar(welcome) {
                candidates.enable_retained_popout();
            }
            #[cfg(feature = "experimental-target-pointer")]
            candidates.set_drag_axis_steps(profile.pointer_permissions(welcome).drag_axis_steps());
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
