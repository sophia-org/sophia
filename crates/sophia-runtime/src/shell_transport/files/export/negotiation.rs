use super::*;

impl ShellFiles {
    /// An export awaiting exactly one Negotiate record for `epoch`. Qids are
    /// logical per component and continue from `qid_base` across epochs.
    /// `catalog_allowed` is fixed by the role profile Session selected before
    /// the peer connected (launcher, dock), independent of negotiation.
    pub(in crate::shell_transport) fn awaiting_negotiation(
        epoch: u64,
        role: &str,
        catalog_allowed: bool,
        bounds: JournalBounds,
        qid_base: u64,
        now: Instant,
    ) -> Self {
        Self {
            epoch,
            // The attach's epoch is disclosed here, so a client learns it in
            // band before writing its first record header.
            #[cfg(all(feature = "panel-control-ring", target_os = "linux", target_pointer_width = "64", target_has_atomic = "64"))]
            upgrade: None,
            #[cfg(all(feature = "panel-control-ring", target_os = "linux", target_pointer_width = "64", target_has_atomic = "64"))]
            panel: role == "bar",
            #[cfg(all(feature = "panel-control-ring", target_os = "linux", target_pointer_width = "64", target_has_atomic = "64"))]
            ring_installed: false,
            api: format!(
                "sophia-shell-files version={SHELL_FILE_API_VERSION} role={role} epoch={epoch} fd_transfer=none\n"
            )
            .into_bytes(),
            connection: None,
            attached: false,
            revoked: false,
            negotiate_accepted: false,
            negotiated: false,
            content: false,
            catalog_allowed,
            descriptor: role == "descriptor",
            capabilities: 0,
            #[cfg(feature = "experimental-target-pointer")]
            shell_r20: false,
            #[cfg(feature = "experimental-target-pointer")]
            pointer_permissions: Default::default(),
            #[cfg(feature = "experimental-target-pointer")]
            pointer_appended: Default::default(),
            qid_base,
            next_qid: qid_base + NODE_QIDS,
            limits: None,
            content_limits: None,
            image_limits: ObjectSlot::default(),
            image_formats: ObjectSlot::default(),
            outputs: ObjectSlot::default(),
            #[cfg(feature = "experimental-output-bindings")]
            output_bindings: ObjectSlot::default(),
            #[cfg(feature = "experimental-output-bindings")]
            bindings: None,
            #[cfg(feature = "experimental-output-bindings")]
            discovery: None,
            #[cfg(all(feature = "experimental-output-bindings", target_os = "linux", target_arch = "x86_64"))]
            output_transfer: None,
            #[cfg(all(feature = "experimental-output-bindings", target_os = "linux", target_arch = "x86_64"))]
            output_visit_store: None,
            catalog: ObjectSlot::default(),
            indicators: ObjectSlot::default(),
            indicator_interval: None,
            descriptors: ObjectSlot::default(),
            tabs: ObjectSlot::default(),
            shortcuts: ObjectSlot::default(),
            snapshot_reserved_bytes: 0,
            staging: None,
            reuse_writer: None,
            accepted: None,
            paired_read: None,
            image: None,
            image_revision: 0,
            pending_image_refusal: None,
            pending_image_closed: None,
            submission_watermark: 0,
            lean_frames_in_flight: 0,
            journal: Journal::new(epoch, bounds, now),
            inbound: VecDeque::with_capacity(INBOUND_RECORDS),
            #[cfg(feature = "experimental-draw")]
            draw: draw::DrawQueue::default(),
            #[cfg(any(test, feature = "experimental-panel-transfer"))]
            trial: transfer::Pilot::new(role),
#[cfg(all(feature="experimental-panel-loan",target_os="linux",target_pointer_width="64",target_has_atomic="64"))]
            sheet: None,
            owned: owned_ring::OwnedRingExport::new(),
            candidate_parts: VecDeque::with_capacity(3),
            native_candidate_parts: VecDeque::with_capacity(3),
            catalog_candidate_parts: VecDeque::with_capacity(3),
        }
    }

    /// Records the owners' selection: the immutable limits object, if the
    /// profile has one, whether content records may be submitted, and the
    /// negotiated capability set that gates the native, catalog and
    /// indicator families and the `indicators` root name.
    pub(in crate::shell_transport) fn complete_negotiation(
        &mut self,
        limits: Option<(Vec<u8>, ContentLimits)>,
        capabilities: u64,
    ) -> Result<(), Errno> {
        self.complete_negotiation_with_image_revision(limits, capabilities, 0)
    }

    /// Negotiation completion with the selected image revision hooked in
    /// atomically: disclosure, readiness and candidate gating all read
    /// this one recorded value, never a later unchecked setter.
    pub(in crate::shell_transport) fn complete_negotiation_with_image_revision(
        &mut self,
        limits: Option<(Vec<u8>, ContentLimits)>,
        capabilities: u64,
        image_revision: u16,
    ) -> Result<(), Errno> {
        if self.revoked {
            return Err(Errno::ESTALE);
        }
        if self.negotiated {
            return Err(EALREADY);
        }
        let frame = self.frame_negotiation(
            limits.as_ref().map(|(_, limits)| limits),
            capabilities,
            image_revision,
        )?;
        // A retained frame selects the SFT journal layout without an image source.
        #[cfg(feature = "experimental-panel-transfer")]
        let transfer = crate::shell_transport::negotiation_panel::transfer_revision(image_revision);
        #[cfg(not(feature = "experimental-panel-transfer"))]
        let transfer = false;
        #[cfg(feature = "experimental-target-pointer")]
        let r20 = image_revision == crate::shell_transport::negotiation_panel::R20_REVISION
            || crate::shell_transport::negotiation_panel::output_revision(image_revision);
        #[cfg(feature = "experimental-output-bindings")]
        let multiple = crate::shell_transport::negotiation_panel::output_revision(image_revision);
        #[cfg(feature = "experimental-output-bindings")]
        if multiple != (capabilities & sophia_protocol::shell_r22::selection::MULTI_OUTPUT_BAR != 0)
        {
            return Err(Errno::EACCES);
        }
        let image_revision = if transfer {
            0
        } else if frame {
            crate::owned_ring_protocol::REVISION
        } else {
            image_revision
        };
        let image_objects = if self.image.is_some()
            && image_revision == crate::owned_ring_protocol::REVISION
            && capabilities & crate::owned_ring_protocol::CAPABILITY != 0
        {
            let (_, content_limits) = limits.as_ref().ok_or(Errno::EACCES)?;
            self.validate_image_content_limits(content_limits)?;
            self.prepare_image_objects()?
        } else {
            Vec::new()
        };
        #[cfg(feature = "experimental-output-bindings")]
        if multiple {
            let grant = limits.as_ref().ok_or(Errno::EACCES)?.1.grant;
            self.bindings = Some(crate::OutputBindings::new(grant).map_err(|_| Errno::EACCES)?);
            self.discovery = Some(transfer::discovery::OutputDiscovery::new(grant));
        }
        self.content = limits.is_some();
        if let Some((bytes, limits)) = limits {
            self.limits = Some(bytes);
            self.content_limits = Some(limits);
        }
        self.capabilities = capabilities;
        #[cfg(feature = "experimental-target-pointer")]
        {
            self.shell_r20 = r20;
        }
        self.image_revision = image_revision;
        if frame {
            self.journal.enable_frame_revision();
        } else if image_revision == crate::owned_ring_protocol::REVISION {
            self.journal.enable_image_revision();
        }
        self.negotiated = true;
        self.install_image_objects(image_objects);
        self.snapshot_reserved_bytes = self.selected_snapshot_bound();
        Ok(())
    }
}
