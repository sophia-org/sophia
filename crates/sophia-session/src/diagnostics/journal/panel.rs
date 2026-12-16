//! The four schema-1 records whose fields already have closed Rust types.
//! The on-disk field order and the exported spelling are versioned together.
use std::fmt::{self, Write};

use super::invalid;

pub(in crate::diagnostics) enum Panel {
    Binding([u64; 10]),
    Completion([u64; 8]),
    Prepared([u64; 6]),
    Presented([u64; 9]),
}

struct Schema {
    prefix: &'static str,
    keys: &'static [&'static str],
}
const BINDING: Schema = Schema {
    prefix: "sophia_shell_native_binding schema=1",
    keys: &[
        "connection_epoch",
        "content_grant_epoch",
        "output",
        "candidate_generation",
        "native_owner",
        "native_frame",
        "head",
        "target_generation",
        "heads",
        "mode_refresh_millihz",
    ],
};
const COMPLETION: Schema = Schema {
    prefix: "sophia_shell_native_completion schema=1",
    keys: &[
        "output",
        "native_owner",
        "native_frame",
        "heads",
        "monotonic_usec",
        "timestamp_source",
        "missing_kernel_timestamp",
        "drm_timestamp_monotonic",
    ],
};
const PREPARED: Schema = Schema {
    prefix: "sophia_live_shell_content schema=1 status=prepared",
    keys: &[
        "output",
        "candidate_generation",
        "staging_bytes",
        "resident_bytes",
        "retiring_bytes",
        "backing_bytes",
    ],
};
const PRESENTED: Schema = Schema {
    prefix: "sophia_live_shell_content schema=1 status=presented",
    keys: &[
        "output",
        "candidate_generation",
        "presentation_epoch",
        "staging_bytes",
        "resident_bytes",
        "retiring_bytes",
        "backing_bytes",
        "connection_epoch",
        "content_grant_epoch",
    ],
};

impl Panel {
    pub(super) fn field_count(tag: u8) -> std::io::Result<usize> {
        match tag {
            0x11 => Ok(BINDING.keys.len()),
            0x12 => Ok(COMPLETION.keys.len()),
            0x13 => Ok(PREPARED.keys.len()),
            0x14 => Ok(PRESENTED.keys.len()),
            _ => Err(invalid()),
        }
    }

    pub(in crate::diagnostics) fn unpack(
        tag: u8,
        mut number: impl FnMut() -> std::io::Result<u64>,
    ) -> std::io::Result<Self> {
        fn fields<const N: usize>(
            tag: u8,
            next: &mut impl FnMut() -> std::io::Result<u64>,
        ) -> std::io::Result<[u64; N]> {
            let mut values = [0; N];
            for (index, slot) in values.iter_mut().enumerate() {
                let n = next()?;
                match (tag, index) {
                    (0x11, 8) | (0x12, 3) if usize::try_from(n).is_err() => return Err(invalid()),
                    (0x11, 9) if u32::try_from(n).is_err() => return Err(invalid()),
                    (0x12, 5..=7) if n > 1 => return Err(invalid()),
                    _ => {}
                }
                *slot = n;
            }
            Ok(values)
        }
        match tag {
            0x11 => Ok(Self::Binding(fields(tag, &mut number)?)),
            0x12 => Ok(Self::Completion(fields(tag, &mut number)?)),
            0x13 => Ok(Self::Prepared(fields(tag, &mut number)?)),
            0x14 => Ok(Self::Presented(fields(tag, &mut number)?)),
            _ => Err(invalid()),
        }
    }

    #[cfg(feature = "native-session")]
    pub(in crate::diagnostics) fn from_native(
        record: &sophia_backend_live::NativePanelEvidence,
    ) -> Self {
        use sophia_backend_live::NativePanelEvidence;
        match *record {
            NativePanelEvidence::Binding {
                connection_epoch,
                content_grant_epoch,
                output,
                candidate_generation,
                native_owner,
                native_frame,
                head,
                target_generation,
                heads,
                mode_refresh_millihz,
            } => Self::Binding([
                connection_epoch,
                content_grant_epoch,
                output,
                candidate_generation,
                native_owner,
                native_frame,
                head,
                target_generation,
                heads as u64,
                mode_refresh_millihz.into(),
            ]),
            NativePanelEvidence::Completion {
                output,
                native_owner,
                native_frame,
                heads,
                monotonic_usec,
                kernel_timestamp,
                missing_kernel_timestamp,
                drm_timestamp_monotonic,
            } => Self::Completion([
                output,
                native_owner,
                native_frame,
                heads as u64,
                monotonic_usec,
                kernel_timestamp.into(),
                missing_kernel_timestamp.into(),
                drm_timestamp_monotonic.into(),
            ]),
        }
    }

    #[cfg(feature = "native-session")]
    pub(in crate::diagnostics) fn from_content(
        record: &crate::output::content_frame::ContentFrame,
    ) -> Self {
        use crate::output::content_frame::Phase;
        let u = &record.usage;
        match record.phase {
            Phase::Prepared => Self::Prepared([
                record.output,
                record.generation,
                u.staging,
                u.resident,
                u.retiring,
                u.backing,
            ]),
            Phase::Presented { epoch, grant } => Self::Presented([
                record.output,
                record.generation,
                epoch,
                u.staging,
                u.resident,
                u.retiring,
                u.backing,
                grant.connection_epoch,
                grant.content_grant_epoch,
            ]),
        }
    }

    #[cfg(feature = "native-session")]
    pub(in crate::diagnostics) fn tag(&self) -> u8 {
        match self {
            Self::Binding(_) => 0x11,
            Self::Completion(_) => 0x12,
            Self::Prepared(_) => 0x13,
            Self::Presented(_) => 0x14,
        }
    }

    #[cfg(feature = "native-session")]
    pub(in crate::diagnostics) fn name(&self) -> &'static str {
        match self {
            Self::Binding(_) => "sophia_shell_native_binding",
            Self::Completion(_) => "sophia_shell_native_completion",
            Self::Prepared(_) | Self::Presented(_) => "sophia_live_shell_content",
        }
    }

    fn schema(&self) -> &'static Schema {
        match self {
            Self::Binding(_) => &BINDING,
            Self::Completion(_) => &COMPLETION,
            Self::Prepared(_) => &PREPARED,
            Self::Presented(_) => &PRESENTED,
        }
    }

    pub(in crate::diagnostics) fn values(&self) -> &[u64] {
        match self {
            Self::Binding(v) => v,
            Self::Completion(v) => v,
            Self::Prepared(v) => v,
            Self::Presented(v) => v,
        }
    }

    fn timestamp_source(&self, field: usize, value: u64) -> Option<&'static str> {
        (matches!(self, Self::Completion(_)) && field == 5).then_some(if value == 1 {
            "kernel"
        } else {
            "observation_fallback"
        })
    }

    pub(super) fn text_len(&self) -> usize {
        let schema = self.schema();
        let mut length = schema.prefix.len();
        for (i, (key, &value)) in schema.keys.iter().zip(self.values()).enumerate() {
            length += 2
                + key.len()
                + self
                    .timestamp_source(i, value)
                    .map_or_else(|| super::digits(value), str::len);
        }
        length
    }
}

impl fmt::Display for Panel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let schema = self.schema();
        f.write_str(schema.prefix)?;
        for (i, (key, &value)) in schema.keys.iter().zip(self.values()).enumerate() {
            f.write_char(' ')?;
            f.write_str(key)?;
            f.write_char('=')?;
            if let Some(source) = self.timestamp_source(i, value) {
                f.write_str(source)?;
            } else {
                write!(f, "{value}")?;
            }
        }
        Ok(())
    }
}
