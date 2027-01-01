//! Retained protected handshake. No sleep or blocking socket operation here.
//! Admission and the reset of connection state surround one submitted
//! Negotiate record and its journaled answer.
use super::*;
use std::time::Instant;

/// One pending handshake reserves two answer records within this many bytes
/// (the welcome and the limits, or the refusal).
pub(super) const REPLY_BYTES: usize = 512;
pub(super) const REPLY_RECORDS: usize = 2;

/// How long a program may take to connect, which it does only once it is loaded.
/// From a cold or busy disk that alone can take longer than any handshake.
const START_LIMIT: Duration = Duration::from_secs(30);

/// `body "Negotiate" size=16`.
const NEGOTIATE_BODY_BYTES: usize = 16;

pub(super) struct PendingNegotiation {
    pub(super) deadline: Instant,
    pub(super) epoch: u64,
    pub(super) policy: ShellContentAdmissionPolicy,
    pub(super) stage: Stage,
    pub(super) refusal: Option<ContentAdmissionRefused>,
    /// Host-selected metadata role. A bar's compatibility bit 0 cannot select it.
    pub(super) descriptor: bool,
    /// Owner permission for this one handshake, never inherited by a replacement.
    pub(super) frame_transactions: bool,
    pub(super) frame_terminal_only: bool,
    pub(super) frame_lean: bool,
    #[cfg(feature = "experimental-panel-transfer")]
    pub(super) panel: Option<super::negotiation_panel::Profile>,
}

pub(super) enum Stage {
    /// No peer accepted yet, and how long the handshake may take after that.
    Waiting(Duration),
    /// A file peer accepted but not yet served as an export.
    Accepted(UnixStream),
    Files(Box<files::ShellFileWire>),
}

impl ShellComponentTransport {
    /// Also permit lean commits (bit 20) for this handshake; requires terminal-only.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn begin_lean_frame_file_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        self.begin_terminal_frame_file_negotiation(epochs, connection_epoch, timeout, policy)?;
        self.negotiation.as_mut().expect("just started").frame_lean = true;
        Ok(())
    }
    /// Permit the required bit-19 option for this one SFT handshake.
    /// Ordinary r13 requests still receive Prepared notices.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn begin_terminal_frame_file_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        self.begin_frame_file_negotiation(epochs, connection_epoch, timeout, policy)?;
        self.negotiation
            .as_mut()
            .expect("just started")
            .frame_terminal_only = true;
        Ok(())
    }
    /// Opt in this epoch to the bounded SFT bar profile. The peer must still
    /// request r13/bit18; ordinary requests keep their ordinary revision.
    /// Requires a pre-reserved Legacy content store and authenticated image channel.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn begin_frame_file_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        if !self.authentication_required
            || self.reserved_limits.is_none()
            || epochs.profile(self.store_grant) != Some(crate::ContentStoreProfile::Legacy)
            || self
                .image_config
                .as_ref()
                .is_none_or(|config| config.discovery.connection_epoch != connection_epoch)
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        self.begin_file_negotiation(epochs, connection_epoch, timeout, policy)?;
        self.negotiation
            .as_mut()
            .expect("just started")
            .frame_transactions = true;
        Ok(())
    }

    /// Admits the descriptor file profile explicitly, before accepting a peer.
    /// Metadata requires no content reservation. Combined content still needs
    /// the normal policy grant; native-launcher and persistent-catalog stores
    /// belong to different profiles and cannot be reused for descriptors.
    pub fn begin_descriptor_file_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        if epochs
            .profile(self.store_grant)
            .is_some_and(|profile| profile != crate::ContentStoreProfile::Legacy)
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        self.begin_file_negotiation(epochs, connection_epoch, timeout, policy)?;
        self.negotiation.as_mut().expect("just started").descriptor = true;
        Ok(())
    }

    /// Start without accepting or contacting a peer, over `sophia_shell_fs_v1`:
    /// the admitted
    /// stream is served as this component's 9P export, and negotiation is
    /// its one submitted Negotiate record. Nothing here changes admission.
    pub fn begin_file_negotiation(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        connection_epoch: u64,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ShellTransportError> {
        if connection_epoch == 0 || connection_epoch <= self.connection_epoch {
            return Err(ShellTransportError::InvalidConnectionEpoch);
        }
        if self.negotiation.is_some() || self.wire.is_some() || self.content_grant.is_some() {
            return Err(ShellTransportError::WrongContentGrant);
        }
        if self.reserved_limits.as_ref().is_some_and(|limits| {
            limits.grant.connection_epoch != connection_epoch
                || epochs.resources(limits.grant).is_none()
        }) {
            return Err(ShellTransportError::WrongContentGrant);
        }
        let deadline = Instant::now() + START_LIMIT;
        deadline
            .checked_add(timeout)
            .ok_or_else(|| ShellTransportError::Io("negotiation deadline out of range".into()))?;
        self.negotiation = Some(PendingNegotiation {
            deadline,
            epoch: connection_epoch,
            policy,
            stage: Stage::Waiting(timeout),
            refusal: None,
            descriptor: false,
            frame_transactions: false,
            frame_terminal_only: false,
            frame_lean: false,
            #[cfg(feature = "experimental-panel-transfer")]
            panel: None,
        });
        Ok(())
    }

    /// Expire an unfinished handshake at a peer barrier without a timed sleep.
    #[cfg(feature = "test-support")]
    pub fn expire_negotiation_for_test(&mut self) {
        self.negotiation
            .as_mut()
            .expect("pending handshake")
            .deadline = Instant::now();
    }

    /// As if this much time had gone by.
    #[cfg(feature = "test-support")]
    pub fn age_negotiation_for_test(&mut self, by: Duration) {
        self.negotiation
            .as_mut()
            .expect("pending handshake")
            .deadline -= by;
    }

    /// At most one accept. A positive budget runs bounded 9P server turns.
    /// Zero performs no I/O, but still checks the deadline.
    /// None means pending. Welcome is returned exactly once after output
    /// custody: journal admission, which does not imply peer receipt.
    /// On returned failure, the exact reservation/socket is revoked; neighbors
    /// remain owned by the registry. Interruption/unwind is not a terminal ACK.
    pub fn poll_negotiation(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        byte_budget: usize,
    ) -> Result<Option<ShellV1ServerWelcome>, ShellTransportError> {
        let result = self.visit_negotiation(epochs, byte_budget.min(64 * 1024));
        if result.is_err() && self.negotiation.is_some() {
            let _ = self.disconnect(epochs);
        }
        result
    }

    fn visit_negotiation(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        budget: usize,
    ) -> Result<Option<ShellV1ServerWelcome>, ShellTransportError> {
        let pending = self
            .negotiation
            .as_mut()
            .ok_or(ShellTransportError::NotConnected)?;
        if Instant::now() >= pending.deadline {
            // One deadline until accept, and one that spans attach and the file handshake.
            return Err(match &pending.stage {
                Stage::Waiting(_) => RoleEndpointError::AcceptTimedOut.into(),
                Stage::Files(_) if pending.refusal.is_some() => {
                    ShellTransportError::RefusalAckTimedOut
                }
                Stage::Files(wire) if wire.export().attached() => {
                    ShellTransportError::HelloTimedOut
                }
                Stage::Accepted(_) | Stage::Files(_) => ShellTransportError::AttachTimedOut,
            });
        }
        if budget == 0 {
            return Ok(None);
        }
        if let Stage::Waiting(timeout) = pending.stage {
            let Some(stream) = self.endpoint.poll_expected()? else {
                return Ok(None);
            };
            let pending = self.negotiation.as_mut().expect("visit retains handshake");
            // Store before the fallible mode change. Returned-error cleanup owns it.
            pending.stage = Stage::Accepted(stream);
            pending.deadline = Instant::now() + timeout;
            let stream = match &pending.stage {
                Stage::Accepted(stream) => stream,
                Stage::Waiting(_) | Stage::Files(_) => unreachable!("just accepted"),
            };
            stream
                .set_nonblocking(true)
                .map_err(|error| ShellTransportError::Io(error.to_string()))?;
        }
        self.visit_file_negotiation(epochs)
    }

    /// Resets connection state after the export's last fallible admission step.
    pub(super) fn install_negotiated(
        &mut self,
        welcome: ShellV1ServerWelcome,
        limits: Option<ContentLimits>,
    ) {
        self.connection_epoch = welcome.connection_epoch;
        self.content_grant = limits.as_ref().map(|limits| limits.grant);
        self.content_limits = limits;
        self.reserved_limits = None;
        self.peer_closed = false;
        self.owner_serviced = false;
        self.output.clear();
        self.output_blocked = false;
        self.action_cancellations.clear();
        self.indicator_response = None;
        self.catalog_response = None;
        self.native_control = super::native_launcher::control::NativeControl::default();
        self.descriptor_state = super::descriptor_state::DescriptorState::default();
        self.tab_state = super::descriptor_state::DescriptorState::default();
        self.reference_state = super::reference::ReferenceState::default();
        self.launcher_state = super::launcher::LauncherState::default();
        #[cfg(feature = "experimental-target-pointer")]
        {
            self.pointer = super::pointer::PointerState::default();
        }
        self.capabilities = welcome.capabilities;
    }

    /// One nonblocking turn of the pending file export. The accepted stream
    /// becomes the export's single connection on the first visit. A refusal
    /// is journaled and the component is revoked once the peer acknowledged
    /// it, or at the negotiation deadline, whichever comes first.
    fn visit_file_negotiation(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
    ) -> Result<Option<ShellV1ServerWelcome>, ShellTransportError> {
        let profile = epochs.profile(self.store_grant);
        let file_qids = self.file_qids;
        let pending = self.negotiation.as_mut().expect("visit retains handshake");
        if let Stage::Accepted(_) = pending.stage {
            let Stage::Accepted(stream) =
                std::mem::replace(&mut pending.stage, Stage::Waiting(Duration::ZERO))
            else {
                unreachable!("matched above");
            };
            let (role, bounds) = if pending.descriptor {
                (
                    "descriptor",
                    super::files::journal_bounds(super::files::DESCRIPTOR_RECORD_BYTES),
                )
            } else {
                super::files::role_bounds(profile)
            };
            #[cfg(all(
                feature = "experimental-output-bindings",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            let bounds = if matches!(
                pending.panel,
                Some(super::negotiation_panel::Profile::Outputs(_))
            ) {
                super::files::journal_bounds(sophia_protocol::shell_r22::allocation::RESULT_BYTES)
            } else {
                bounds
            };
            // The launcher/dock profile discloses `catalog`; the bar's Legacy
            // profile never does, no matter which capabilities it negotiates.
            let catalog_allowed = matches!(
                profile,
                Some(crate::ContentStoreProfile::NativeLauncher)
                    | Some(crate::ContentStoreProfile::PersistentCatalog)
            );
            let mut export = super::files::ShellFiles::awaiting_negotiation(
                pending.epoch,
                role,
                catalog_allowed,
                bounds,
                file_qids,
                Instant::now(),
            );
            if let Some(config) = &self.image_config
                && config.discovery.connection_epoch == pending.epoch
            {
                export
                    .configure_image_channel(Some(super::files::ShellImageChannelConfig {
                        discovery: config.discovery.clone(),
                        limits: config.limits,
                        formats: config.formats.clone(),
                        role_bounds: config.role_bounds,
                    }))
                    .map_err(|error| {
                        ShellTransportError::Io(format!("image configuration: {error:?}"))
                    })?;
            }
            pending.stage = Stage::Files(Box::new(super::files::ShellFileWire::adopt(
                stream,
                export,
                self.authentication.take(),
                self.authentication_required,
            )?));
        }
        let Stage::Files(wire) = &mut pending.stage else {
            unreachable!("a file handshake is served as an export");
        };
        wire.turn()?;
        if let Some(refusal) = &pending.refusal {
            if wire.export().journal().records() == 0 {
                return Err(ShellTransportError::ContentAdmissionRefused(
                    refusal.clone(),
                ));
            }
            return Ok(None);
        }
        let hello = match wire.export_mut().take_inbound() {
            None => return Ok(None),
            Some(super::files::Inbound::Negotiate(hello)) => hello,
            // No family record decodes before negotiation completes.
            Some(_) => return Err(ShellTransportError::WrongContentRecord),
        };
        let epoch = pending.epoch;
        let policy = pending.policy;
        // Admission is retained in the actual registry before encoding.
        let selected = self.select_negotiation(epochs, epoch, policy, hello);
        let pending = self.negotiation.as_mut().expect("visit retains handshake");
        let Stage::Files(wire) = &mut pending.stage else {
            unreachable!("a file handshake is served as an export");
        };
        match selected {
            Ok((welcome, limits)) => {
                #[cfg(feature = "experimental-target-pointer")]
                let pointer = pending
                    .panel
                    .map(|profile| profile.pointer_permissions(welcome.capabilities))
                    .unwrap_or_default();
                #[cfg(feature = "experimental-target-pointer")]
                {
                    wire.export_mut().pointer_permissions = pointer;
                }
                let owned_image = matches!(welcome.selected_revision, 10 | 13)
                    && welcome.capabilities & crate::owned_ring_protocol::CAPABILITY != 0;
                let image_listener = if owned_image {
                    let directory = self
                        .endpoint
                        .socket_path()
                        .parent()
                        .ok_or(ShellTransportError::WrongContentGrant)?;
                    Some(
                        crate::image_channel::ImageChannelListener::bind(directory)
                            .map_err(|error| ShellTransportError::Io(error.to_string()))?,
                    )
                } else {
                    None
                };
                let limits_object = limits
                    .as_ref()
                    .map(|limits| {
                        #[cfg(feature = "experimental-target-pointer")]
                        if welcome.selected_revision == super::negotiation_panel::R20_REVISION {
                            return crate::panel_r20::encode_limits(
                                epoch,
                                limits,
                                welcome.capabilities,
                                pointer,
                            )
                            .map(|bytes| (bytes, limits.clone()))
                            .map_err(|_| ShellTransportError::WrongContentRecord);
                        }
                        #[cfg(feature = "experimental-output-bindings")]
                        if super::negotiation_panel::output_revision(welcome.selected_revision) {
                            use sophia_protocol::shell_files::{ShellFileHeader, ShellFileKind};
                            use sophia_protocol::shell_r22::selection;
                            let header = ShellFileHeader {
                                kind: ShellFileKind::Limits,
                                connection_epoch: epoch,
                                submission_id: 0,
                                sequence: 0,
                            };
                            return selection::Limits {
                                base: crate::panel_r20::r20_limits(limits, pointer),
                                max_bar_sources: 2,
                            }
                            .encode(header, welcome.capabilities & selection::TARGET_POINTER)
                            .map(|bytes| (bytes, limits.clone()))
                            .map_err(|_| ShellTransportError::WrongContentRecord);
                        }
                        super::files::encode_limits_object(epoch, limits)
                            .map(|bytes| (bytes, limits.clone()))
                    })
                    .transpose()?;
                let body = super::files::encode_negotiated(welcome, limits.is_some())?;
                let selected_profile = owned_image;
                #[cfg(feature = "experimental-panel-transfer")]
                let selected_profile = selected_profile
                    || super::negotiation_panel::transfer_revision(welcome.selected_revision);
                let completed = if selected_profile {
                    wire.export_mut().complete_negotiation_with_image_revision(
                        limits_object,
                        welcome.capabilities,
                        welcome.selected_revision,
                    )
                } else {
                    wire.export_mut()
                        .complete_negotiation(limits_object, welcome.capabilities)
                };
                completed.map_err(|error| ShellTransportError::Io(format!("{error:?}")))?;
                if let Some(listener) = image_listener {
                    let expected = self
                        .endpoint
                        .active_peer()
                        .ok_or(ShellTransportError::WrongContentGrant)?;
                    wire.install_image_transport(listener, expected)
                        .map_err(|error| {
                            ShellTransportError::Io(format!("image transport: {error:?}"))
                        })?;
                }
                if !wire.append(
                    sophia_protocol::shell_files::ShellFileKind::Negotiated,
                    &body,
                    true,
                )? {
                    return Err(ShellTransportError::ContentQueueSaturated);
                }
                wire.turn()?;
                // No fallible operation after removing the exact handshake owner.
                let pending = self.negotiation.take().expect("completed handshake");
                let Stage::Files(wire) = pending.stage else {
                    unreachable!("a file handshake is served as an export");
                };
                self.install_negotiated(welcome, limits);
                #[cfg(feature = "experimental-target-pointer")]
                {
                    self.pointer.permissions = pointer;
                }
                self.wire = Some(wire);
                Ok(Some(welcome))
            }
            Err(ShellTransportError::ContentAdmissionRefused(refusal)) => {
                let body = super::files::encode_refused(&refusal)?;
                if !wire.append(
                    sophia_protocol::shell_files::ShellFileKind::Refused,
                    &body,
                    true,
                )? {
                    return Err(ShellTransportError::ContentQueueSaturated);
                }
                wire.turn()?;
                pending.refusal = Some(refusal);
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
}

impl PendingNegotiation {
    /// The next logical qid of an adopted but unfinished file export, so a
    /// following epoch never reuses a qid this peer already observed.
    pub(super) fn file_qids(&self) -> Option<u64> {
        match &self.stage {
            Stage::Files(wire) => Some(wire.export().next_qid()),
            _ => None,
        }
    }

    /// Input this handshake holds for the peer's one Negotiate record.
    pub(super) fn input_bytes(&self) -> usize {
        sophia_protocol::shell_files::SHELL_FILE_HEADER_BYTES + NEGOTIATE_BODY_BYTES
    }
}
