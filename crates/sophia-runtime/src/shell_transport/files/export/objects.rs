//! The negotiated capability gates and snapshot-object slots:
//! which root names this attach discloses,
//! which kind maps to which slot, and the shared fits-then-qid-then-announce
//! publication sequence every one of them uses.
use super::*;

impl Node {
    /// A stable logical offset for this node's qid within the component.
    pub(super) fn index(self) -> u64 {
        match self {
            Self::Root => 0,
            Self::Api => 1,
            Self::Limits => 2,
            Self::Outputs => 3,
            #[cfg(feature = "experimental-output-bindings")]
            Self::OutputBindings => 30,
            Self::Events => 4,
            Self::Transaction => 5,
            Self::Submit => 6,
            Self::Ack => 7,
            Self::Catalog => 13,
            Self::Indicators => 14,
            Self::Descriptors => 15,
            Self::Tabs => 16,
            Self::Shortcuts => 17,
            Self::TransactionReuse => 18,
            Self::ImageChannel => 19,
            Self::ImageLimits => 20,
            Self::ImageFormats => 21,
            #[cfg(feature = "experimental-draw")]
            Self::Draw => 22,
            Self::OwnedRing => 23,
            Self::FrameSubmit => 24,
            Self::Status => 26,
            #[cfg(any(test, feature = "experimental-panel-transfer"))]
            Self::Trial => 27,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Self::Sheet => 28,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Self::SheetOffer => 29,
            #[cfg(all(
                feature = "panel-control-ring",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Self::RingBarrier => 25,
        }
    }

    /// The object kind this node names, for the pinned snapshot feeds.
    pub(super) fn object_kind(self) -> Option<ShellFileKind> {
        match self {
            Self::Outputs => Some(ShellFileKind::Outputs),
            #[cfg(feature = "experimental-output-bindings")]
            Self::OutputBindings => Some(ShellFileKind::OutputBindings),
            Self::Catalog => Some(ShellFileKind::Catalog),
            Self::Indicators => Some(ShellFileKind::Indicators),
            Self::Descriptors => Some(ShellFileKind::Descriptors),
            Self::Tabs => Some(ShellFileKind::Tabs),
            Self::Shortcuts => Some(ShellFileKind::Shortcuts),
            Self::ImageLimits => Some(ShellFileKind::ImageLimits),
            Self::ImageFormats => Some(ShellFileKind::ImageFormats),
            _ => None,
        }
    }
}

impl ShellFiles {
    pub(super) fn allocate_qid(&mut self) -> Result<u64, Errno> {
        let qid = self.next_qid;
        self.next_qid = qid.checked_add(1).ok_or(Errno::ENOSPC)?;
        Ok(qid)
    }

    pub(super) fn supports_descriptor_kind(&self, kind: ShellFileKind) -> bool {
        use sophia_protocol::*;
        let needed = match kind {
            ShellFileKind::Descriptors
            | ShellFileKind::DescriptorCandidate
            | ShellFileKind::DescriptorActivationAck
            | ShellFileKind::DescriptorOutcome
            | ShellFileKind::DescriptorActivation => SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER,
            ShellFileKind::Tabs | ShellFileKind::TabsCandidate => {
                SOPHIA_SHELL_CAPABILITY_TAB_GROUPS
            }
            ShellFileKind::Shortcuts => SOPHIA_SHELL_CAPABILITY_SHORTCUT_CATALOG,
            ShellFileKind::ReferenceRequest
            | ShellFileKind::ReferenceOutcome
            | ShellFileKind::ReferenceCandidate => SOPHIA_SHELL_CAPABILITY_REFERENCE_SHEET,
            ShellFileKind::LauncherRequest
            | ShellFileKind::LauncherOutcome
            | ShellFileKind::LauncherActivation
            | ShellFileKind::LaunchOutcome
            | ShellFileKind::LauncherCandidate
            | ShellFileKind::LauncherActivationAck => SOPHIA_SHELL_CAPABILITY_APPLICATION_LAUNCHER,
            _ => return false,
        };
        self.descriptor && self.negotiated && self.capabilities & needed != 0
    }

    /// The status line as it is now, for one open to pin (t257). It counts
    /// only what this attach can already read: a deferred run is left out
    /// until the read that would carry it.
    pub(super) fn status(&self) -> Handle {
        let selected = if self.negotiated {
            self.capabilities.to_string()
        } else {
            "none".into()
        };
        let (records, bytes) = self.journal.readable();
        Handle::Status(
            format!(
                "sophia-shell-status version=1 epoch={} selected={selected} journal_records={records} journal_bytes={bytes}\n",
                self.epoch
            )
            .into_boxed_str(),
        )
    }

    pub(super) fn supports_native_launcher(&self) -> bool {
        self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_NATIVE_LAUNCHER != 0
    }

    pub(super) fn supports_persistent_catalog(&self) -> bool {
        self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_PERSISTENT_CATALOG != 0
    }

    pub(super) fn supports_indicators(&self) -> bool {
        self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS != 0
    }

    pub(super) fn supports_indicator_activation(&self) -> bool {
        self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION != 0
    }

    /// The root vocabulary this attach discloses: the fixed names, plus
    /// `catalog` for the launcher/dock profile and `indicators` once bit 9
    /// is negotiated (bar's revision/bit selection is offer-dependent, so it
    /// is unknown, and the name absent, before negotiation completes).
    pub(super) fn root_entries(&self) -> Vec<(&'static [u8], Node)> {
        let mut entries: Vec<(&'static [u8], Node)> = vec![
            (b"api", Node::Api),
            (b"limits", Node::Limits),
            (b"outputs", Node::Outputs),
            (b"events", Node::Events),
            (b"transaction", Node::Transaction),
            (b"transaction-reuse", Node::TransactionReuse),
            (b"submit", Node::Submit),
            (b"ack", Node::Ack),
            (b"status", Node::Status),
        ];
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self.ring_eligible() {
            entries.push((b"control-ring-v1", Node::RingBarrier));
        }
        #[cfg(feature = "experimental-output-bindings")]
        if self.bindings.is_some() {
            entries.push((b"output-bindings", Node::OutputBindings));
        }
        if self.descriptor && !self.content {
            entries.retain(|(_, node)| !matches!(node, Node::Limits | Node::Outputs));
        }
        if (self.descriptor
            && self.negotiated
            && self.capabilities & sophia_protocol::SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG
                != 0)
            || (!self.descriptor && self.catalog_allowed)
        {
            entries.push((b"catalog", Node::Catalog));
        }
        if self.submission_revision() == SHELL_FRAME_REVISION && !self.retained_frames() {
            entries.push((b"frame-submit", Node::FrameSubmit));
        }
        if self.supports_indicators() {
            entries.push((b"indicators", Node::Indicators));
        }
        #[cfg(feature = "experimental-draw")]
        if self.negotiated && self.content {
            entries.push((b"experimental-draw-v1", Node::Draw));
        }
        #[cfg(any(test, feature = "experimental-panel-transfer"))]
        if self.disclose_transfer() {
            entries.push((self.transfer_name(), Node::Trial));
        }
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self.has_sheet() {
            entries.push((b"sheet", Node::Sheet));
            entries.push((b"sheet-offer", Node::SheetOffer));
        }
        if self.owned_disclosed() {
            entries.push((crate::owned_ring_protocol::CONTROL_FILE, Node::OwnedRing));
        }
        if self.image_disclosed() {
            entries.extend([
                (b"image-channel".as_slice(), Node::ImageChannel),
                (b"image-limits".as_slice(), Node::ImageLimits),
                (b"image-formats".as_slice(), Node::ImageFormats),
            ]);
        }
        for (name, node) in [
            (b"descriptors".as_slice(), Node::Descriptors),
            (b"tabs", Node::Tabs),
            (b"shortcuts", Node::Shortcuts),
        ] {
            if self.supports_descriptor_kind(node.object_kind().expect("descriptor feed")) {
                entries.push((name, node));
            }
        }
        entries
    }

    pub(super) fn object_slot(&self, kind: ShellFileKind) -> Option<&ObjectSlot> {
        match kind {
            ShellFileKind::ImageLimits => Some(&self.image_limits),
            ShellFileKind::ImageFormats => Some(&self.image_formats),
            ShellFileKind::Outputs => Some(&self.outputs),
            #[cfg(feature = "experimental-output-bindings")]
            ShellFileKind::OutputBindings => Some(&self.output_bindings),
            ShellFileKind::Catalog => Some(&self.catalog),
            ShellFileKind::Indicators => Some(&self.indicators),
            ShellFileKind::Descriptors => Some(&self.descriptors),
            ShellFileKind::Tabs => Some(&self.tabs),
            ShellFileKind::Shortcuts => Some(&self.shortcuts),
            _ => None,
        }
    }

    pub(super) fn object_slot_mut(&mut self, kind: ShellFileKind) -> Option<&mut ObjectSlot> {
        match kind {
            ShellFileKind::ImageLimits => Some(&mut self.image_limits),
            ShellFileKind::ImageFormats => Some(&mut self.image_formats),
            ShellFileKind::Outputs => Some(&mut self.outputs),
            #[cfg(feature = "experimental-output-bindings")]
            ShellFileKind::OutputBindings => Some(&mut self.output_bindings),
            ShellFileKind::Catalog => Some(&mut self.catalog),
            ShellFileKind::Indicators => Some(&mut self.indicators),
            ShellFileKind::Descriptors => Some(&mut self.descriptors),
            ShellFileKind::Tabs => Some(&mut self.tabs),
            ShellFileKind::Shortcuts => Some(&mut self.shortcuts),
            _ => None,
        }
    }

    /// Makes one snapshot object current and journals its publication, as one
    /// step: the event's room is checked before a qid is spent, and nothing
    /// changes on refusal. `Ok(false)` means the journal has no room yet.
    pub(in crate::shell_transport) fn publish_object(
        &mut self,
        kind: ShellFileKind,
        body: &[u8],
        credited: bool,
    ) -> Result<bool, Errno> {
        if self.revoked {
            return Err(Errno::ESTALE);
        }
        #[cfg(feature = "experimental-output-bindings")]
        if self.bindings.is_some()
            && matches!(kind, ShellFileKind::Outputs | ShellFileKind::OutputBindings)
        {
            // Only the joint publication path may replace either feed.
            return Err(Errno::EINVAL);
        }
        if self.object_slot(kind).is_none() {
            return Err(Errno::EINVAL);
        }
        // Admission is checked before decoding or allocating a new qid.
        // A content bar's inert bit 0 never discloses descriptor objects.
        if shell_file_descriptor_max_bytes(kind).is_some() && !self.supports_descriptor_kind(kind) {
            return Err(Errno::EACCES);
        }
        if !self.negotiated
            || !self
                .root_entries()
                .iter()
                .any(|(_, node)| node.object_kind() == Some(kind))
        {
            return Err(Errno::EACCES);
        }
        // Refuse before allocating the replacement's encoded buffer. The
        // current object and an older fid pin may both still be retained.
        if body
            .len()
            .checked_add(SHELL_FILE_HEADER_BYTES)
            .is_none_or(|bytes| bytes > super::snapshots::object_cap(kind).expect("object slot"))
        {
            return Err(Errno::EINVAL);
        }
        let bytes = encode_shell_file_record(
            ShellFileHeader {
                kind,
                connection_epoch: self.epoch,
                submission_id: 0,
                sequence: 0,
            },
            body,
        )
        .map_err(|_| Errno::EINVAL)?;
        let generation = match kind {
            ShellFileKind::Outputs => {
                let facts = decode_shell_file_outputs(&bytes).map_err(|_| Errno::EINVAL)?;
                let ShellContentRecord::OutputFacts(facts) = facts.record else {
                    return Err(Errno::EINVAL);
                };
                facts.facts_generation
            }
            ShellFileKind::Catalog => {
                let value = decode_shell_file_catalog(&bytes).map_err(|_| Errno::EINVAL)?;
                if self.descriptor
                    && (!value.catalog.identities.is_empty()
                        || value.catalog.catalog.connection_epoch != self.epoch)
                {
                    return Err(Errno::EINVAL);
                }
                value.catalog.catalog.generation
            }
            ShellFileKind::Indicators => {
                decode_shell_file_indicators(&bytes)
                    .map_err(|_| Errno::EINVAL)?
                    .snapshot
                    .generation
            }
            ShellFileKind::Descriptors | ShellFileKind::Tabs | ShellFileKind::Shortcuts => {
                let value =
                    decode_shell_file_descriptor(&bytes, kind).map_err(|_| Errno::EINVAL)?;
                match value.record {
                    ShellDescriptorRecord::Descriptors(v) => v.snapshot_generation,
                    ShellDescriptorRecord::Tabs(v) => v.generation,
                    ShellDescriptorRecord::Shortcuts(v) => v.generation,
                    _ => return Err(Errno::EINVAL),
                }
            }
            _ => return Err(Errno::EINVAL),
        };
        if !self
            .journal
            .fits(super::super::OBJECT_PUBLISHED_RECORD_BYTES, credited)
        {
            return Ok(false);
        }
        let qid = self.allocate_qid()?;
        let published = encode_shell_file_object_published_body(ShellFileObjectPublished {
            object: kind,
            generation,
            qid,
        })
        .map_err(|_| Errno::EINVAL)?;
        self.journal
            .append(ShellFileKind::ObjectPublished, &published, credited)?;
        self.object_slot_mut(kind).expect("checked above").current =
            Some(Arc::new(Object { kind, qid, bytes }));
        Ok(true)
    }
}

/// The part of `bytes` a read at `offset` for `count` returns; empty at or past the end.
pub(super) fn slice(bytes: &[u8], offset: u64, count: u32) -> ReadOutcome {
    let start = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(bytes.len());
    let end = start.saturating_add(count as usize).min(bytes.len());
    ReadOutcome::Ready(bytes[start..end].to_vec())
}
