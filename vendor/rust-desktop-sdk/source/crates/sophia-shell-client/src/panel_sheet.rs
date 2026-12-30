//! Private bar metadata only. Negotiation grants no image or transfer rights.
use crate::{ShellClientError, ShellClientOptions};
use sophia_9p_client::pipeline::Pipeline;
use sophia_shell_protocol::{shell_files::ShellFileNegotiated, *};
use std::{sync::Arc, time::Duration};

pub(crate) const REVISION: u16 = 17;
const SHEET: u64 = 1 << 26;
const REQUEST: u64 = SHEET
    | SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER
    | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
    | SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
    | SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS
    | SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION;
pub(crate) const SELECTED: u64 = REQUEST | SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION;

/// One exact private hello. No fallback or byte-transfer negotiation.
pub fn options(handshake_timeout: Duration) -> ShellClientOptions {
    ShellClientOptions {
        minimum_revision: REVISION,
        maximum_revision: REVISION,
        required_capabilities: REQUEST,
        handshake_timeout,
    }
}

pub(crate) fn request(value: &ShellClientOptions) -> Result<(), ShellClientError> {
    let opted = (value.minimum_revision..=value.maximum_revision).contains(&REVISION)
        || value.required_capabilities & SHEET != 0;
    if opted && *value != options(value.handshake_timeout) {
        return Err(ShellClientError::MissingCapability);
    }
    Ok(())
}

pub(crate) fn control(
    value: &ShellClientOptions,
    role: &str,
    pipeline: &Pipeline,
) -> Result<(), ShellClientError> {
    if value.minimum_revision == REVISION {
        if role != "bar" {
            return Err(ShellClientError::MissingCapability);
        }
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if pipeline.uses_control_ring() || pipeline.control_deadline().is_some() {
            return Err(ShellClientError::MissingCapability);
        }
    }
    Ok(())
}

pub(crate) fn accept(
    value: &ShellClientOptions,
    reply: &ShellFileNegotiated,
) -> Result<(), ShellClientError> {
    request(value)?;
    let selected = reply.welcome;
    if (value.minimum_revision == REVISION
        || selected.selected_revision == REVISION
        || selected.capabilities & SHEET != 0)
        && (*value != options(value.handshake_timeout)
            || selected.selected_revision != REVISION
            || selected.capabilities != SELECTED
            || !reply.limits_published)
    {
        return Err(ShellClientError::MissingCapability);
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/support/sheet_profile.rs"]
mod tests;

/// Validated private sheet metadata. One linear XR24 plane at offset zero.
/// This describes the advertised object. The receiver still checks the device
/// and the object it actually receives.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub grant: ContentGrant,
    pub topology: u64,
    pub output: ContentOutputId,
    pub allocation: ContentAllocationId,
    pub scale_generation: u64,
    pub width: u32,
    pub height: u32,
    pub render_major: u32,
    pub render_minor: u32,
    pub pitch: u32,
    pub bytes: u64,
    pub fourcc: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Copied,
    Withdrawn,
    Late,
}

#[derive(Debug)]
struct Identity {
    number: u64,
    freshness: u64,
}

/// Keep this token with the immutable source until its matching release.
#[derive(Debug)]
pub struct Offer(Arc<Identity>);

impl Offer {
    pub(crate) fn pair(number: u64, freshness: u64) -> (Self, Self) {
        let id = Arc::new(Identity { number, freshness });
        (Self(Arc::clone(&id)), Self(id))
    }

    pub fn number(&self) -> u64 {
        self.0.number
    }
    pub fn freshness(&self) -> u64 {
        self.0.freshness
    }

    /// Equal wire fields on a different connection never match.
    pub fn matches(&self, release: &Release) -> bool {
        Arc::ptr_eq(&self.0, &release.offer.0)
    }

    pub(crate) fn released(self, status: Status) -> Release {
        Release {
            offer: self,
            status,
        }
    }
}

/// A completed offer on the connection returning this value.
#[derive(Debug)]
pub struct Release {
    offer: Offer,
    status: Status,
}

impl Release {
    pub fn number(&self) -> u64 {
        self.offer.number()
    }
    pub fn freshness(&self) -> u64 {
        self.offer.freshness()
    }
    pub fn status(&self) -> Status {
        self.status
    }
}
