//! Draft shell revision 20: selection, Limits, the `FrameCommit` scene and
//! the pointer records of `TARGET_POINTER` (`spec/sophia-shell-r20.md`). No client offers the revision. The revision 19
//! codec checks the first 264 bytes of Limits and stays as it is.
use crate::shell_files::{
    SHELL_FILE_HEADER_BYTES, ShellFileCodecError, ShellFileHeader, ShellFileNegotiated,
    ShellFilePayloadError, decode_shell_file_limits, encode_shell_file_limits,
};
use crate::{ContentLimits, InvalidRecord, ShellV1ClientHello};

pub mod commit;
pub mod pointer;

pub const REVISION: u16 = 20;
pub const BASE: u64 = 0x3004_0781;
pub const TARGET_POINTER: u64 = 1 << 30;
pub const CONTENT_OVERLAY: u64 = 1 << 31;
pub const LIMITS_BYTES: usize = SHELL_FILE_HEADER_BYTES + 296;

const EXTENSIONS: u64 = TARGET_POINTER | CONTENT_OVERLAY;
const BASE_BYTES: usize = SHELL_FILE_HEADER_BYTES + 264;
const TARGETS_AT: usize = SHELL_FILE_HEADER_BYTES + 136;
const POPOUT_AT: usize = SHELL_FILE_HEADER_BYTES + 196;
const TARGETS: u32 = 128;
const TARGETS_R19: u32 = 64;
const POPOUT: u32 = 2048;
const POPOUT_R19: u32 = 1024;

/// `base` may hold the two raised ceilings, which [`ContentLimits::validate`]
/// refuses because it checks revision 19. Use [`Limits::validate`] instead.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Limits {
    pub base: ContentLimits,
    pub hover_granted: bool,
    pub press_granted: bool,
    pub drag_granted: bool,
    pub drag_axis_steps: u32,
    pub drag_max_rate_millihz: u32,
    pub max_overlays: u32,
    pub max_overlay_extent_px: u32,
    pub max_overlay_bytes: u32,
    pub overlay_lifetime_ms: u32,
}

/// The offer for a set of extensions, or none if a bit is not one of the two.
pub fn offer(extensions: u64) -> Option<ShellV1ClientHello> {
    (extensions & !EXTENSIONS == 0).then_some(ShellV1ClientHello {
        minimum_revision: REVISION,
        maximum_revision: REVISION,
        required_capabilities: BASE | extensions,
    })
}

/// The welcome mask of a host that implements `implemented` in full, or none
/// when it must end the attach.
pub fn select(offer: ShellV1ClientHello, implemented: u64) -> Option<u64> {
    (implemented & !EXTENSIONS == 0
        && offer.minimum_revision == REVISION
        && offer.maximum_revision == REVISION
        && offer.required_capabilities & !implemented == BASE)
        .then_some(offer.required_capabilities | 2)
}

/// The client's check of the answer to its own offer.
pub fn accepts(offer: ShellV1ClientHello, reply: &ShellFileNegotiated) -> bool {
    reply.welcome.selected_revision == REVISION
        && reply.limits_published
        && select(offer, EXTENSIONS) == Some(reply.welcome.capabilities)
}

impl Limits {
    /// Every revision 19 rule for `base`, except that the target and popout
    /// ceilings are those of revision 20, and the rules of the added fields.
    ///
    /// # Errors
    /// The same `InvalidRecord` as [`ContentLimits::validate`].
    pub fn validate(&self) -> Result<(), InvalidRecord> {
        self.check(EXTENSIONS)
            .map_err(|_| InvalidRecord("content limits"))?;
        self.base_r19().validate()
    }

    /// `base` with the two raised values cut to what revision 19 accepts.
    fn base_r19(&self) -> ContentLimits {
        let mut base = self.base.clone();
        base.max_candidate_targets = base.max_candidate_targets.min(TARGETS_R19);
        base.max_popout_extent_px = base.max_popout_extent_px.min(POPOUT_R19);
        base
    }

    /// The revision 20 fields and ceilings. The rest of `base` is checked by
    /// the revision 19 codec.
    fn check(&self, extensions: u64) -> Result<(), ShellFilePayloadError> {
        let pointer = self.hover_granted || self.press_granted || self.drag_granted;
        let drag = if self.drag_granted {
            (16..=4096).contains(&self.drag_axis_steps)
                && (1000..=240_000).contains(&self.drag_max_rate_millihz)
                && self.drag_max_rate_millihz.is_multiple_of(1000)
        } else {
            self.drag_axis_steps == 0 && self.drag_max_rate_millihz == 0
        };
        let overlay = match self.max_overlays {
            0 => {
                self.max_overlay_extent_px == 0
                    && self.max_overlay_bytes == 0
                    && self.overlay_lifetime_ms == 0
            }
            1 => {
                (1..=1024).contains(&self.max_overlay_extent_px)
                    && (1..=1_048_576).contains(&self.max_overlay_bytes)
                    && (1000..=10_000).contains(&self.overlay_lifetime_ms)
            }
            _ => false,
        };
        (extensions & !EXTENSIONS == 0
            && self.base.max_candidate_targets <= TARGETS
            && self.base.max_popout_extent_px <= POPOUT
            && (extensions & TARGET_POINTER != 0 || !pointer)
            && (extensions & CONTENT_OVERLAY != 0 || self.max_overlays == 0)
            && drag
            && overlay)
            .then_some(())
            .ok_or(ShellFilePayloadError::Value)
    }

    pub fn encode(
        &self,
        header: ShellFileHeader,
        extensions: u64,
    ) -> Result<Vec<u8>, ShellFilePayloadError> {
        self.check(extensions)?;
        let mut bytes = encode_shell_file_limits(header, self.base_r19())?;
        put(&mut bytes, 0, LIMITS_BYTES as u32);
        put(&mut bytes, TARGETS_AT, self.base.max_candidate_targets);
        put(&mut bytes, POPOUT_AT, self.base.max_popout_extent_px);
        for granted in [self.hover_granted, self.press_granted, self.drag_granted] {
            bytes.extend(u16::from(granted).to_le_bytes());
        }
        bytes.extend([0; 2]);
        for value in [
            self.drag_axis_steps,
            self.drag_max_rate_millihz,
            self.max_overlays,
            self.max_overlay_extent_px,
            self.max_overlay_bytes,
            self.overlay_lifetime_ms,
        ] {
            bytes.extend(value.to_le_bytes());
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8], extensions: u64) -> Result<Self, ShellFilePayloadError> {
        if bytes.len() != LIMITS_BYTES || get(bytes, 0) != LIMITS_BYTES as u32 {
            return Err(ShellFileCodecError::Length.into());
        }
        let (targets, popout) = (get(bytes, TARGETS_AT), get(bytes, POPOUT_AT));
        let mut old = bytes[..BASE_BYTES].to_vec();
        put(&mut old, 0, BASE_BYTES as u32);
        put(&mut old, TARGETS_AT, targets.min(TARGETS_R19));
        put(&mut old, POPOUT_AT, popout.min(POPOUT_R19));
        let mut base = decode_shell_file_limits(&old)?;
        base.max_candidate_targets = targets;
        base.max_popout_extent_px = popout;
        let added = &bytes[BASE_BYTES..];
        if added[6..8] != [0; 2] {
            return Err(ShellFileCodecError::Reserved.into());
        }
        let granted = |at| match [added[at], added[at + 1]] {
            [0, 0] => Ok(false),
            [1, 0] => Ok(true),
            _ => Err(ShellFilePayloadError::Value),
        };
        let limits = Self {
            base,
            hover_granted: granted(0)?,
            press_granted: granted(2)?,
            drag_granted: granted(4)?,
            drag_axis_steps: get(added, 8),
            drag_max_rate_millihz: get(added, 12),
            max_overlays: get(added, 16),
            max_overlay_extent_px: get(added, 20),
            max_overlay_bytes: get(added, 24),
            overlay_lifetime_ms: get(added, 28),
        };
        limits.check(extensions)?;
        Ok(limits)
    }
}

/// Callers have checked the length.
fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
