//! Disposable two-output pilot only. No public shell allocation. This
//! check gives neither a content grant nor a private byte channel.
use crate::{ShellClientError, ShellClientOptions};
use sophia_shell_protocol::{shell_files::ShellFileNegotiated, *};
use std::time::Duration;

pub(crate) const REVISION: u16 = 16;
const TRANSFER: u64 = 1 << 25;
const REQUEST: u64 = TRANSFER
    | SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER
    | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
    | SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
    | SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS
    | SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION;
pub(crate) const SELECTED: u64 = REQUEST | SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION;

/// Exactly one profile. No r10 source, DMA-BUF, control ring, additional
/// requests, or automatic downgrade. Recovery starts a new ordinary peer.
pub fn options(handshake_timeout: Duration) -> ShellClientOptions {
    ShellClientOptions {
        minimum_revision: REVISION,
        maximum_revision: REVISION,
        required_capabilities: REQUEST,
        handshake_timeout,
    }
}
pub(crate) fn request(value: &ShellClientOptions) -> Result<(), ShellClientError> {
    let opted = value.minimum_revision == REVISION
        || value.maximum_revision == REVISION
        || value.required_capabilities & TRANSFER != 0;
    if opted && *value != options(value.handshake_timeout) {
        return Err(ShellClientError::MissingCapability);
    }
    Ok(())
}
pub(crate) fn accept(
    value: &ShellClientOptions,
    reply: &ShellFileNegotiated,
) -> Result<(), ShellClientError> {
    request(value)?;
    let selected = reply.welcome;
    let trial = value.required_capabilities & TRANSFER != 0
        || selected.selected_revision == REVISION
        || selected.capabilities & TRANSFER != 0;
    if trial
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
#[path = "../tests/support/panel_profile.rs"]
mod tests;

pub use sophia_pixel_transfer::{Area, Key, Outcome, Progress, Target};

/// Fixed output identity read from the private, single-open discovery file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Site {
    pub target: Target,
    pub output: ContentOutputId,
}

/// Owned raster returned only after both terminal records and the write
/// reply. The ordinary ResourceStatus is also delivered through the SDK.
#[derive(Debug, Eq, PartialEq)]
pub struct Released {
    pub key: Key,
    pub outcome: Outcome,
    pub bytes: Vec<u8>,
}
