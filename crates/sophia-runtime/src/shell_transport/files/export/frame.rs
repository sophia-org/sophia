use super::*;

#[cfg(feature = "experimental-native-frame-transaction")]
impl Inbound {
    pub(super) fn holds_sft(&self) -> bool {
        match self {
            Self::Frame(_) => true,
            #[cfg(feature = "experimental-target-pointer")]
            Self::FlaggedCommit(..) => true,
            _ => false,
        }
    }
}

impl ShellFiles {
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub(in crate::shell_transport) fn peek_frame_request(&self) -> Option<&ShellFrameRecord> {
        self.inbound.iter().find_map(|item| match item {
            Inbound::Frame(record) => Some(record.as_ref()),
            #[cfg(feature = "experimental-target-pointer")]
            Inbound::FlaggedCommit(record, _) => Some(record.as_ref()),
            _ => None,
        })
    }

    #[cfg(feature = "experimental-native-frame-transaction")]
    pub(in crate::shell_transport) fn take_frame_request(&mut self) -> Option<ShellFrameRecord> {
        let at = self.inbound.iter().position(Inbound::holds_sft)?;
        match self.inbound.remove(at) {
            Some(Inbound::Frame(record)) => Some(*record),
            #[cfg(feature = "experimental-target-pointer")]
            Some(Inbound::FlaggedCommit(record, _)) => Some(*record),
            _ => unreachable!("selected the first SFT request"),
        }
    }

    pub(super) fn frame_negotiation(
        &self,
        limits: Option<&ContentLimits>,
        capabilities: u64,
        revision: u16,
    ) -> Result<bool, Errno> {
        use sophia_protocol::shell_files::{
            SHELL_FRAME_LEAN_CAPABILITY, SHELL_FRAME_TERMINAL_ONLY_CAPABILITY,
        };
        #[cfg(feature = "experimental-panel-transfer")]
        if crate::shell_transport::negotiation_panel::transfer_revision(revision) {
            use crate::shell_transport::negotiation_panel::{matches_revision, retained_profile};
            if !matches_revision(revision, capabilities)
                || self.image.is_some()
                || self.descriptor
                || self.catalog_allowed
                    != (capabilities == crate::shell_transport::negotiation_panel::LAUNCHER_PULL)
                || !matches!(self.trial, transfer::Pilot::Eligible)
                || limits.is_none_or(|l| {
                    l.grant.connection_epoch != self.epoch
                        || if revision == crate::shell_transport::negotiation_panel::R20_REVISION
                            || crate::shell_transport::negotiation_panel::output_revision(revision)
                        {
                            !crate::panel_r20::limits_valid(l)
                        } else {
                            l.validate().is_err()
                        }
                })
            {
                return Err(Errno::EACCES);
            }
            return Ok(retained_profile(capabilities));
        }
        if revision != SHELL_FRAME_REVISION
            && capabilities
                & (SHELL_FRAME_CAPABILITY
                    | SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
                    | SHELL_FRAME_LEAN_CAPABILITY)
                == 0
        {
            return Ok(false);
        }
        let required = SHELL_FRAME_CAPABILITY
            | crate::owned_ring_protocol::CAPABILITY
            | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE;
        // Keep native-launcher/catalog, image/draw extensions and unknown bits out of this profile.
        let supported = ((1 << 11) - 1)
            | crate::owned_ring_protocol::CAPABILITY
            | SHELL_FRAME_CAPABILITY
            | SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
            | SHELL_FRAME_LEAN_CAPABILITY;
        if !cfg!(feature = "experimental-native-frame-transaction")
            || revision != SHELL_FRAME_REVISION
            || capabilities & required != required
            || capabilities & !supported != 0
            || (capabilities & SHELL_FRAME_LEAN_CAPABILITY != 0
                && capabilities & SHELL_FRAME_TERMINAL_ONLY_CAPABILITY == 0)
            || self.catalog_allowed
            || self.descriptor
            || self.image.as_ref().is_none_or(|image| {
                image.config.discovery.source_kinds != crate::owned_ring_protocol::SOURCE_KIND
            })
            || limits.is_none_or(|limits| {
                limits.grant.connection_epoch != self.epoch || limits.validate().is_err()
            })
        {
            return Err(Errno::EACCES);
        }
        Ok(true)
    }

    /// Negotiated bit 20: a complete `frame-submit` commit carries its ACK in
    /// the header word, gets no Submitted record and is recycled at admission.
    pub(super) fn lean(&self) -> bool {
        self.capabilities & sophia_protocol::shell_files::SHELL_FRAME_LEAN_CAPABILITY != 0
    }

    /// Under lean, a committed frame's successful source records wait in
    /// the journal for its terminal, so one `events` read carries them all
    /// and the client re-arms its read once per frame.
    pub(super) fn publish_image_records(&self) -> bool {
        !(self.lean() && self.lean_frames_in_flight > 0)
    }

    pub(in crate::shell_transport) fn retained_frames(&self) -> bool {
        #[cfg(all(
            feature = "experimental-panel-transfer",
            feature = "experimental-native-frame-transaction"
        ))]
        {
            crate::shell_transport::negotiation_panel::retained_profile(self.capabilities)
                && self.image.is_none()
                && self.image_revision == 0
        }
        #[cfg(not(all(
            feature = "experimental-panel-transfer",
            feature = "experimental-native-frame-transaction"
        )))]
        {
            false
        }
    }

    pub(super) fn submission_revision(&self) -> u16 {
        if cfg!(feature = "experimental-native-frame-transaction")
            && self.negotiated
            && self.content
            && (self.image_disclosed() || self.retained_frames())
            && self.capabilities & SHELL_FRAME_CAPABILITY != 0
        {
            SHELL_FRAME_REVISION
        } else if self.image_disclosed() {
            9
        } else {
            8
        }
    }

    #[cfg(feature = "experimental-native-frame-transaction")]
    pub(super) fn decode_sft_input(&self, bytes: &[u8]) -> Result<Inbound, Errno> {
        if self.submission_revision() != SHELL_FRAME_REVISION {
            return Err(Errno::EACCES);
        }
        let max_bytes = self
            .content_limits
            .as_ref()
            .ok_or(Errno::EACCES)?
            .max_candidate_bytes;
        let decode = decode_shell_frame_record;
        #[cfg(feature = "native-pixel-pull")]
        let decode = if crate::shell_transport::negotiation_panel::paired_bar(self.capabilities) {
            sophia_protocol::shell_files::decode_panel_frame_record
        } else {
            decode
        };
        let record = decode(
            bytes,
            ShellFileClass::Candidate,
            SHELL_FRAME_REVISION,
            max_bytes as usize,
        )
        .map_err(|_| Errno::EINVAL)?;
        if self.retained_frames()
            && matches!(&record, ShellFrameRecord::Commit(c) if c.image.is_some())
        {
            return Err(Errno::EACCES);
        }
        Ok(Inbound::Frame(Box::new(record)))
    }

    /// The bar's commit at revision 20, which has its own ceiling of targets.
    #[cfg(feature = "experimental-target-pointer")]
    pub(super) fn decode_r20_commit(&self, bytes: &[u8]) -> Result<Inbound, Errno> {
        if self.submission_revision() != SHELL_FRAME_REVISION {
            return Err(Errno::EACCES);
        }
        let limits = self.content_limits.as_ref().ok_or(Errno::EACCES)?;
        let (commit, flags) =
            crate::panel_r20::decode_commit(limits, self.pointer_permissions, bytes)
                .ok_or(Errno::EINVAL)?;
        if commit.image.is_some() {
            return Err(Errno::EACCES);
        }
        Ok(Inbound::FlaggedCommit(
            Box::new(ShellFrameRecord::Commit(commit)),
            flags,
        ))
    }
}
