//! Explicit SFT admission; no revision range or implicit image capability.
use super::FileWire;
use crate::{ShellClientError, ShellClientOptions, wire::Inbound};
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::{SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE, ShellContentRecord};

pub(super) fn validate_negotiated(
    options: &ShellClientOptions,
    value: &ShellFileNegotiated,
) -> Result<(), ShellClientError> {
    #[cfg(feature = "experimental-panel-transfer")]
    crate::panel_trial::accept(options, value)?;
    #[cfg(feature = "experimental-panel-sheet")]
    crate::panel_sheet::accept(options, value)?;
    let caps = value.welcome.capabilities;
    #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
    if value.welcome.selected_revision == 19
        || cfg!(feature = "experimental-target-pointer") && value.welcome.selected_revision == 20
        || (caps | options.required_capabilities) & (3 << 28) != 0
    {
        let revision = value.welcome.selected_revision;
        return if options.minimum_revision == revision
            && options.maximum_revision == revision
            && super::pull::revision(options.required_capabilities) == Some(revision)
            && (caps == options.required_capabilities | 2
                && options.required_capabilities != super::pull::LAUNCHER
                || caps == super::pull::LAUNCHER && caps == options.required_capabilities)
            && value.limits_published
        {
            Ok(())
        } else {
            Err(ShellClientError::MissingCapability)
        };
    }
    if (caps | options.required_capabilities)
        & (SHELL_FRAME_CAPABILITY
            | SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
            | SHELL_FRAME_LEAN_CAPABILITY)
        == 0
        && value.welcome.selected_revision != SHELL_FRAME_REVISION
    {
        return Ok(());
    }
    let required = SHELL_FRAME_CAPABILITY
        | crate::IMAGE_CAPABILITY_OWNED_RING
        | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE;
    let unsupported =
        crate::IMAGE_CAPABILITY_SEALED | crate::IMAGE_CAPABILITY_DMA_BUF | (1 << 16) | (1 << 17);
    if value.welcome.selected_revision != SHELL_FRAME_REVISION
        || options.required_capabilities & required != required
        || caps & required != required
        || caps & unsupported != 0
        || (caps ^ options.required_capabilities)
            & (SHELL_FRAME_TERMINAL_ONLY_CAPABILITY | SHELL_FRAME_LEAN_CAPABILITY)
            != 0
        || (caps & SHELL_FRAME_LEAN_CAPABILITY != 0
            && caps & SHELL_FRAME_TERMINAL_ONLY_CAPABILITY == 0)
        || !value.limits_published
    {
        return Err(ShellClientError::MissingCapability);
    }
    Ok(())
}

pub(super) fn frame_max_bytes(inbox: &std::collections::VecDeque<Inbound>) -> usize {
    inbox
        .iter()
        .find_map(|item| match item {
            Inbound::Content(_, ShellContentRecord::Limits(limits)) => {
                Some(limits.max_candidate_bytes as usize)
            }
            _ => None,
        })
        .unwrap_or(0)
        .min(SHELL_FILE_MAX_CANDIDATE_BYTES)
}

impl FileWire {
    /// Negotiated bit 20: complete `frame-submit` commits fold the ACK and
    /// settle on their Rwrite alone.
    pub(super) fn lean(&self) -> bool {
        self.capabilities & SHELL_FRAME_LEAN_CAPABILITY != 0
    }

    pub(crate) fn require_frame(&self) -> Result<(), ShellClientError> {
        if self.revision != SHELL_FRAME_REVISION || self.capabilities & SHELL_FRAME_CAPABILITY == 0
        {
            return Err(ShellClientError::MissingCapability);
        }
        Ok(())
    }

    /// Revision 22 has the events, and its own calls for what is sent.
    pub(crate) fn may_receive_frames(&self) -> Result<(), ShellClientError> {
        #[cfg(feature = "experimental-output-bindings")]
        if self.bindings.is_some() {
            return Ok(());
        }
        self.require_frame()
    }

    pub(super) fn decode_frame_event(
        &self,
        header: ShellFileHeader,
        record: &[u8],
    ) -> Result<(u64, super::events::Event), ShellClientError> {
        self.may_receive_frames()?;
        if header.connection_epoch != self.epoch {
            return Err(ShellClientError::Protocol(
                "frame event from another connection epoch",
            ));
        }
        let value = decode_shell_frame_record(
            record,
            ShellFileClass::Event,
            SHELL_FRAME_REVISION,
            SHELL_FILE_MAX_CANDIDATE_BYTES,
        )?;
        if self.capabilities & SHELL_FRAME_TERMINAL_ONLY_CAPABILITY != 0
            && matches!(&value, ShellFrameRecord::Outcome { outcome, .. } if outcome.kind == 1)
        {
            return Err(ShellClientError::Protocol("Prepared in terminal-only mode"));
        }
        Ok((
            header.sequence,
            super::events::Event::Inbound(Inbound::Frame(value)),
        ))
    }

    pub(crate) fn encode_frame(
        &mut self,
        value: &ShellFrameRecord,
    ) -> Result<Vec<Vec<u8>>, ShellClientError> {
        #[cfg(feature = "experimental-output-bindings")]
        self.refuse_submission()?;
        self.check_frame(value)?;
        let header = self.next_header(value.kind());
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if super::pull::paired(self.capabilities) {
            let bytes = encode_panel_frame_record(header, value, self.revision)?;
            return self.stage_panel_frame(value, bytes);
        }
        if shell_frame_record_bytes(header, value, self.revision)? > self.frame_max_bytes {
            return Err(ShellClientError::InvalidArgument(
                "frame exceeds granted candidate bytes",
            ));
        }
        let bytes = encode_shell_frame_record(header, value, self.revision)?;
        Ok(self.stage_records(vec![bytes]))
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
    pub(super) fn stage_panel_frame(
        &mut self,
        value: &ShellFrameRecord,
        bytes: Vec<u8>,
    ) -> Result<Vec<Vec<u8>>, ShellClientError> {
        if bytes.len() > self.frame_max_bytes {
            return Err(ShellClientError::InvalidArgument(
                "frame exceeds granted candidate bytes",
            ));
        }
        if let Some(pair) = self.pull.as_mut().and_then(|p| p.pair.as_mut()) {
            pair.stage(value);
        }
        Ok(self.stage_records(vec![bytes]))
    }

    pub(super) fn check_frame(&mut self, value: &ShellFrameRecord) -> Result<(), ShellClientError> {
        self.require_frame()?;
        // A record that found the queue full must not affect the checks below.
        self.cancel_encoded();
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if super::pull::selected(self.capabilities)
            && !self.pull.as_ref().is_some_and(|p| p.allows(value))
        {
            return Err(ShellClientError::MissingCapability);
        }
        if let Some(error) = &self.fatal {
            return Err(error.clone());
        }
        if !matches!(
            value,
            ShellFrameRecord::Open { .. }
                | ShellFrameRecord::Close { .. }
                | ShellFrameRecord::Commit(_)
        ) {
            return Err(ShellClientError::WrongDirection);
        }
        if self.next_submission_id == u64::MAX {
            return Err(ShellClientError::InvalidArgument(
                "submission identity exhausted",
            ));
        }
        Ok(())
    }
}
