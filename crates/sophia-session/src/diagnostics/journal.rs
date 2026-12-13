//! Lossless event segments. Each row has a versioned kind byte, a canonical
//! unsigned LEB128 payload length, sequence and clocks, then exactly that
//! many bytes of reduced text or schema-ordered unsigned fields.
use std::io::{self, Write};

use super::{DIAGNOSTIC_RECORD_MAX_BYTES, SEGMENT_LIMIT, Stamp};

mod panel;
pub(super) use panel::Panel;

pub(super) const FORMAT_MARKER: &str = "events-format";
pub(super) const FORMAT_V1: &[u8] = b"sophia-events-v1\n";

pub(super) fn segment_name(index: usize) -> String {
    format!("events.{index}.v1")
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid diagnostic journal record",
    )
}

fn digits(value: u64) -> usize {
    value.checked_ilog10().unwrap_or(0) as usize + 1
}

pub(super) enum Body<'a> {
    Text(&'a str),
    Panel(&'a Panel),
}

impl Body<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Text(s) => s.len(),
            Self::Panel(p) => p.text_len(),
        }
    }

    pub(super) fn entry_len(&self, sequence: u64, stamp: Stamp) -> usize {
        digits(sequence) + digits(stamp.utc_msec) + digits(stamp.boot_msec) + 4 + self.len()
    }

    #[cfg(feature = "native-session")]
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Text(text) => text.split_whitespace().next().unwrap_or(text),
            Self::Panel(record) => record.name(),
        }
    }

    #[cfg(feature = "native-session")]
    pub(super) fn encode(&self, out: &mut Vec<u8>, sequence: u64, stamp: Stamp) {
        fn number(out: &mut Vec<u8>, mut value: u64) {
            while value >= 128 {
                out.push(value as u8 | 0x80);
                value >>= 7;
            }
            out.push(value as u8);
        }
        match *self {
            Self::Text(s) => {
                out.push(0x10);
                number(out, s.len() as u64);
            }
            Self::Panel(panel) => {
                // Even the ten-field binding occupies at most 100 payload bytes.
                out.push(panel.tag());
                out.push(0);
            }
        }
        let length_at = out.len() - 1;
        for n in [sequence, stamp.utc_msec, stamp.boot_msec] {
            number(out, n);
        }
        match *self {
            Self::Text(text) => out.extend_from_slice(text.as_bytes()),
            Self::Panel(panel) => {
                let start = out.len();
                for &v in panel.values() {
                    number(out, v);
                }
                out[length_at] = (out.len() - start) as u8;
            }
        }
    }
}

fn number(bytes: &mut &[u8]) -> io::Result<u64> {
    let mut result = 0;
    for i in 0..10 {
        let (&byte, rest) = bytes.split_first().ok_or(io::ErrorKind::UnexpectedEof)?;
        *bytes = rest;
        if (i == 9 && byte > 1) || (i != 0 && byte == 0) {
            return Err(invalid());
        }
        result |= u64::from(byte & 127) << (7 * i);
        if byte < 128 {
            return Ok(result);
        }
    }
    Err(invalid())
}

pub(super) fn decode_segment(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let (text, partial) = decode_segment_prefix(bytes)?;
    if partial {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(text)
}

pub(super) fn decode_segment_prefix(mut bytes: &[u8]) -> io::Result<(Vec<u8>, bool)> {
    if bytes.len() as u64 > SEGMENT_LIMIT {
        return Err(invalid());
    }
    let mut out = Vec::new();
    let mut last_seq = 0;
    while let Some((&tag, rest)) = bytes.split_first() {
        bytes = rest;
        if !(0x10..=0x14).contains(&tag) {
            return Err(invalid());
        }
        let next = (|| -> io::Result<()> {
            let n = number(&mut bytes)?;
            let (min, max) = if tag == 0x10 {
                // A worker-generated suppression notice includes the bounded
                // input record name plus its own fixed syntax and counters.
                (7, DIAGNOSTIC_RECORD_MAX_BYTES + 128)
            } else {
                let fields = Panel::field_count(tag)?;
                (fields, 10 * fields)
            };
            if n < min as u64 || n > max as u64 {
                return Err(invalid());
            }
            let sequence = number(&mut bytes)?;
            if sequence <= last_seq {
                return Err(invalid());
            }
            let stamp = Stamp {
                utc_msec: number(&mut bytes)?,
                boot_msec: number(&mut bytes)?,
            };
            let partial = bytes.len() < n as usize;
            let (mut payload, rest) = bytes.split_at(bytes.len().min(n as usize));
            bytes = rest;
            let panel;
            let body = if tag == 0x10 {
                let prefix = if n > DIAGNOSTIC_RECORD_MAX_BYTES as u64 {
                    b"sophia_session_record_budget schema=1 ".as_slice()
                } else {
                    b"sophia_".as_slice()
                };
                let seen = prefix.len().min(payload.len());
                if prefix[..seen] != payload[..seen] || payload.iter().any(|b| b.is_ascii_control())
                {
                    return Err(invalid());
                }
                let text = match std::str::from_utf8(payload) {
                    Ok(s) => s,
                    Err(e) if partial && e.error_len().is_none() => {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    Err(_) => return Err(invalid()),
                };
                if partial {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                Body::Text(text)
            } else {
                panel = Panel::unpack(tag, || {
                    number(&mut payload).map_err(|e| if partial { e } else { invalid() })
                })?;
                // If all fields are complete and the declared payload is
                // longer, even a physically short suffix cannot be valid.
                if !payload.is_empty() || partial {
                    return Err(invalid());
                }
                Body::Panel(&panel)
            };
            if out.len() as u64 + body.entry_len(sequence, stamp) as u64 > SEGMENT_LIMIT {
                return Err(invalid());
            }
            write!(out, "{sequence}\t{}\t{}\t", stamp.utc_msec, stamp.boot_msec)?;
            match body {
                Body::Text(s) => out.extend_from_slice(s.as_bytes()),
                Body::Panel(p) => write!(out, "{p}")?,
            }
            out.push(b'\n');
            last_seq = sequence;
            Ok(())
        })();
        match next {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok((out, true)),
            Err(e) => return Err(e),
        }
    }
    Ok((out, false))
}

#[path = "../../tests/support/diagnostic_journal_codec.rs"]
mod tests;
