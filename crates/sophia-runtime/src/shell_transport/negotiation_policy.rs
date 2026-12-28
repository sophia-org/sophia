//! Shared capability and exact registry admission; no socket I/O.
use super::*;

impl ShellComponentTransport {
    pub(super) fn select_negotiation(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        connection_epoch: u64,
        content_policy: ShellContentAdmissionPolicy,
        hello: ShellV1ClientHello,
    ) -> Result<(ShellV1ServerWelcome, Option<ContentLimits>), ShellTransportError> {
        #[cfg(feature = "experimental-panel-transfer")]
        if self.negotiation.as_ref().is_some_and(|n| n.panel.is_some()) {
            return self.select_panel_negotiation(epochs, connection_epoch, content_policy, hello);
        }
        const SEALED: u64 = 1 << 13;
        const DMA: u64 = 1 << 14;
        const OWNED: u64 = crate::owned_ring_protocol::CAPABILITY;
        if epochs.profile(self.store_grant) == Some(crate::ContentStoreProfile::Edge) {
            let revision = crate::owned_ring_protocol::REVISION;
            if (hello.minimum_revision, hello.maximum_revision) != (revision, revision) {
                return Err(ShellTransportError::UnsupportedRevision);
            }
            let required = OWNED
                | sophia_protocol::SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION
                | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT;
            if hello.required_capabilities != required {
                return Err(ShellTransportError::MissingCapability);
            }
        }
        if hello.required_capabilities
            & sophia_protocol::shell_files::SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
            != 0
            && hello.required_capabilities & sophia_protocol::shell_files::SHELL_FRAME_CAPABILITY
                == 0
        {
            return Err(ShellTransportError::MissingCapability);
        }
        if hello.required_capabilities & sophia_protocol::shell_files::SHELL_FRAME_LEAN_CAPABILITY
            != 0
            && hello.required_capabilities
                & sophia_protocol::shell_files::SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
                == 0
        {
            return Err(ShellTransportError::MissingCapability);
        }
        if hello.required_capabilities & sophia_protocol::shell_files::SHELL_FRAME_CAPABILITY != 0 {
            return self.select_frame_negotiation(epochs, connection_epoch, content_policy, hello);
        }
        if hello.required_capabilities & (SEALED | DMA | OWNED) != 0 {
            if hello.minimum_revision == 0
                || hello.minimum_revision > 10
                || hello.maximum_revision < 10
                || hello.minimum_revision > hello.maximum_revision
            {
                return Err(ShellTransportError::UnsupportedRevision);
            }
            // DMA-BUF is an additive r10 opt-in only where the owner configured
            // capture; sealed sources stay retired at r10.
            let dma = if cfg!(feature = "experimental-shell-capture")
                && self.image_config.as_ref().is_some_and(|config| {
                    config.discovery.source_kinds
                        & sophia_protocol::shell_files::SHELL_IMAGE_SOURCE_DMA_BUF
                        != 0
                }) {
                hello.required_capabilities & DMA
            } else {
                0
            };
            let retired_or_unavailable = hello.required_capabilities & (SEALED | DMA) & !dma;
            if retired_or_unavailable != 0 {
                return Err(ShellTransportError::ContentAdmissionRefused(
                    ContentAdmissionRefused {
                        reason: 4,
                        denied_capabilities: retired_or_unavailable,
                    },
                ));
            }
            if hello.required_capabilities & OWNED == 0
                || !self.authentication_required
                || self
                    .image_config
                    .as_ref()
                    .is_none_or(|config| config.discovery.connection_epoch != connection_epoch)
                || hello.required_capabilities
                    & sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                    == 0
            {
                return Err(ShellTransportError::MissingCapability);
            }
            // Reuse the role's existing capability and content-policy checks.
            // This is local validation, not an on-wire revision downgrade.
            let base = ShellV1ClientHello {
                minimum_revision: 1,
                maximum_revision: 8,
                required_capabilities: hello.required_capabilities & !(OWNED | DMA),
            };
            let (mut welcome, limits) =
                self.select_legacy_negotiation(epochs, connection_epoch, content_policy, base)?;
            if limits.is_none() {
                return Err(ShellTransportError::MissingCapability);
            }
            welcome.selected_revision = crate::owned_ring_protocol::REVISION;
            welcome.capabilities |= OWNED | dma;
            return Ok((welcome, limits));
        }
        self.select_legacy_negotiation(epochs, connection_epoch, content_policy, hello)
    }

    fn select_frame_negotiation(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        connection_epoch: u64,
        policy: ShellContentAdmissionPolicy,
        hello: ShellV1ClientHello,
    ) -> Result<(ShellV1ServerWelcome, Option<ContentLimits>), ShellTransportError> {
        use sophia_protocol::shell_files::{
            SHELL_FRAME_CAPABILITY, SHELL_FRAME_LEAN_CAPABILITY, SHELL_FRAME_REVISION,
            SHELL_FRAME_TERMINAL_ONLY_CAPABILITY,
        };
        if !cfg!(feature = "experimental-native-frame-transaction")
            || !self
                .negotiation
                .as_ref()
                .is_some_and(|pending| pending.frame_transactions)
        {
            return Err(ShellTransportError::ContentAdmissionRefused(
                ContentAdmissionRefused {
                    reason: content_admission::UNAVAILABLE,
                    denied_capabilities: SHELL_FRAME_CAPABILITY,
                },
            ));
        }
        // This first owner profile accepts an exact r13 request, not future revisions.
        if (hello.minimum_revision, hello.maximum_revision)
            != (SHELL_FRAME_REVISION, SHELL_FRAME_REVISION)
        {
            return Err(ShellTransportError::UnsupportedRevision);
        }
        // Owner-permitted options for this handshake, echoed only when requested.
        let pending = self.negotiation.as_ref().expect("checked above");
        let options = if pending.frame_terminal_only {
            SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
        } else {
            0
        } | if pending.frame_lean {
            SHELL_FRAME_LEAN_CAPABILITY
        } else {
            0
        };
        let allowed = ((1 << 11) - 1)
            | crate::owned_ring_protocol::CAPABILITY
            | SHELL_FRAME_CAPABILITY
            | options;
        let denied = hello.required_capabilities & !allowed;
        if denied != 0 {
            return Err(ShellTransportError::ContentAdmissionRefused(
                ContentAdmissionRefused {
                    reason: content_admission::UNAVAILABLE,
                    denied_capabilities: denied,
                },
            ));
        }
        let required = crate::owned_ring_protocol::CAPABILITY
            | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
            | sophia_protocol::SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER;
        if hello.required_capabilities & required != required {
            return Err(ShellTransportError::MissingCapability);
        }
        // Keep the authenticated owned-ring and ordinary role/policy checks in one place.
        let (mut welcome, limits) = self.select_negotiation(
            epochs,
            connection_epoch,
            policy,
            ShellV1ClientHello {
                minimum_revision: crate::owned_ring_protocol::REVISION,
                maximum_revision: crate::owned_ring_protocol::REVISION,
                required_capabilities: hello.required_capabilities
                    & !(SHELL_FRAME_CAPABILITY
                        | SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
                        | SHELL_FRAME_LEAN_CAPABILITY),
            },
        )?;
        if welcome.selected_revision != crate::owned_ring_protocol::REVISION || limits.is_none() {
            return Err(ShellTransportError::MissingCapability);
        }
        welcome.selected_revision = SHELL_FRAME_REVISION;
        welcome.capabilities |= SHELL_FRAME_CAPABILITY | (hello.required_capabilities & options);
        Ok((welcome, limits))
    }

    pub(super) fn select_legacy_negotiation(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        connection_epoch: u64,
        content_policy: ShellContentAdmissionPolicy,
        hello: ShellV1ClientHello,
    ) -> Result<(ShellV1ServerWelcome, Option<ContentLimits>), ShellTransportError> {
        // A bar shares the descriptor compatibility bit, but none of its metadata feeds.
        let descriptor = self
            .negotiation
            .as_ref()
            .is_some_and(|pending| pending.descriptor);
        let maximum_revision = if descriptor {
            8
        } else {
            sophia_protocol::SOPHIA_SHELL_INDICATOR_REVISION
        };
        if epochs.profile(self.store_grant) == Some(crate::ContentStoreProfile::PersistentCatalog) {
            return self.select_catalog_negotiation(connection_epoch, content_policy, hello);
        }
        if epochs.profile(self.store_grant) == Some(crate::ContentStoreProfile::NativeLauncher) {
            return self.select_native_launcher_negotiation(
                connection_epoch,
                content_policy,
                hello,
            );
        }
        if hello.minimum_revision == 0
            || hello.minimum_revision > hello.maximum_revision
            || hello.minimum_revision > maximum_revision
        {
            return Err(ShellTransportError::UnsupportedRevision);
        }
        let edge = epochs.profile(self.store_grant) == Some(crate::ContentStoreProfile::Edge);
        if !edge && hello.required_capabilities & SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER == 0 {
            return Err(ShellTransportError::MissingCapability);
        }
        let revision = hello.maximum_revision.min(maximum_revision);
        let capabilities = (hello.required_capabilities
            & SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER)
            | sophia_protocol::SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION
            | if descriptor && revision >= 2 {
                hello.required_capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_TAB_GROUPS
            } else {
                0
            };
        let capabilities = capabilities
            | if descriptor && revision >= 3 {
                hello.required_capabilities
                    & (sophia_protocol::SOPHIA_SHELL_CAPABILITY_SHORTCUT_CATALOG
                        | sophia_protocol::SOPHIA_SHELL_CAPABILITY_REFERENCE_SHEET)
            } else {
                0
            };
        let launcher_mask = sophia_protocol::SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG
            | sophia_protocol::SOPHIA_SHELL_CAPABILITY_APPLICATION_LAUNCHER;
        let capabilities = capabilities
            | if descriptor && revision >= 4 {
                hello.required_capabilities & launcher_mask
            } else {
                0
            };
        let content_request = hello.required_capabilities
            & (sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT);
        if content_request & sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT != 0
            && content_request & sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE == 0
        {
            return Err(ShellTransportError::MissingCapability);
        }
        let content_decision = content_admission::decide(revision, content_request, content_policy);
        let content_capabilities = match content_decision {
            content_admission::ContentAdmissionDecision::NotRequested => 0,
            content_admission::ContentAdmissionDecision::Granted(capabilities) => capabilities,
            content_admission::ContentAdmissionDecision::Refused(refusal) => {
                return Err(ShellTransportError::ContentAdmissionRefused(refusal));
            }
        };
        let indicator_mask = sophia_protocol::SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS
            | sophia_protocol::SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION;
        let capabilities = capabilities | content_capabilities;
        let capabilities = capabilities
            | if revision >= sophia_protocol::SOPHIA_SHELL_INDICATOR_REVISION {
                hello.required_capabilities & indicator_mask
            } else {
                0
            };
        if capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION != 0
            && capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS == 0
        {
            return Err(ShellTransportError::MissingCapability);
        }
        if capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_APPLICATION_LAUNCHER != 0
            && capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG == 0
        {
            return Err(ShellTransportError::MissingCapability);
        }
        if capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_REFERENCE_SHEET != 0
            && capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_SHORTCUT_CATALOG == 0
        {
            return Err(ShellTransportError::MissingCapability);
        }
        if hello.required_capabilities & !capabilities != 0 {
            return Err(ShellTransportError::MissingCapability);
        }
        let welcome = ShellV1ServerWelcome {
            selected_revision: revision,
            connection_epoch,
            capabilities,
            max_descriptors: SOPHIA_SHELL_MAX_DESCRIPTORS as u16,
            max_label_bytes: sophia_protocol::MAX_CHROME_LABEL_LEN as u16,
            max_pending_activations: SOPHIA_SHELL_MAX_PENDING_ACTIVATIONS as u16,
        };
        if content_capabilities == 0 && self.reserved_limits.is_some() {
            return Err(ShellTransportError::MissingCapability);
        }
        let content_limits = if content_capabilities != 0 {
            if let Some(limits) = &self.reserved_limits {
                Some(limits.clone())
            } else {
                let limits = ContentLimits::prototype(epochs.next_grant(connection_epoch)?);
                match epochs.admit(limits.clone()) {
                    Ok(()) => {
                        self.store_grant = limits.grant;
                    }
                    Err(ContentStoreError::Budget) => {
                        return Err(ShellTransportError::ContentAdmissionRefused(
                            ContentAdmissionRefused {
                                reason: 4,
                                denied_capabilities: content_request,
                            },
                        ));
                    }
                    Err(error) => return Err(error.into()),
                }
                Some(limits)
            }
        } else {
            None
        };
        Ok((welcome, content_limits))
    }
}
