//! Read a locked snapshot of a managed run in chronological segment order.
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use rustix::fs::OFlags;

use super::journal::{
    FORMAT_MARKER, FORMAT_V1, decode_segment, decode_segment_prefix, segment_name,
};
use super::storage::{Directory, field, invalid};
use super::{METADATA_LIMIT, SEGMENT_LIMIT, SEGMENTS};

pub(super) struct Snapshot {
    pub segments: Vec<(usize, String)>,
    pub incomplete_tail: bool,
}

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[derive(Default)]
struct Sequences {
    first: Option<u64>,
    last: u64,
    count: u64,
}

fn validate_rows(rows: &str, seen: &mut Sequences) -> io::Result<()> {
    if !rows.is_empty() && !rows.ends_with('\n') {
        return Err(invalid("incomplete diagnostic row"));
    }
    for line in rows.split_terminator('\n') {
        let mut fields = line.splitn(4, '\t');
        let mut number = || fields.next().and_then(|field| field.parse::<u64>().ok());
        let sequence = number().ok_or_else(|| invalid("invalid diagnostic sequence"))?;
        if sequence <= seen.last
            || number().is_none()
            || number().is_none()
            || fields.next().is_none_or(str::is_empty)
        {
            return Err(invalid("invalid or unordered diagnostic row"));
        }
        seen.first.get_or_insert(sequence);
        seen.last = sequence;
        seen.count += 1;
    }
    Ok(())
}

impl Snapshot {
    pub fn is_typed(run: &Directory) -> io::Result<bool> {
        let marker = optional(run.read_bytes(FORMAT_MARKER, 128))?;
        let typed = match marker.as_deref() {
            None => false,
            Some(bytes) if bytes == FORMAT_V1 => true,
            Some(_) => return Err(invalid("unknown managed events format")),
        };
        for index in 0..SEGMENTS {
            let other = if typed {
                format!("events.{index}.log")
            } else {
                segment_name(index)
            };
            if optional(run.stat(&other))?.is_some() {
                return Err(invalid("event segments disagree with the format marker"));
            }
        }
        Ok(typed)
    }

    // Legacy Store callers have historically tolerated unparseable text rows in inspect
    // and preserved them verbatim in keep. Strict export validates both wire formats.
    pub fn read(run: &Directory, recover_tail: bool, strict_legacy: bool) -> io::Result<Self> {
        let typed = Self::is_typed(run)?;
        let mut segments = Vec::new();
        let mut seen = Sequences::default();
        let mut incomplete_tail = false;
        for index in (0..SEGMENTS).rev() {
            let name = if typed {
                segment_name(index)
            } else {
                format!("events.{index}.log")
            };
            let Some(bytes) = optional(run.read_bytes(&name, SEGMENT_LIMIT))? else {
                if typed && (index == 0 || !segments.is_empty()) {
                    return Err(invalid("missing managed event segment"));
                }
                continue;
            };
            let bytes = if typed && index == 0 && recover_tail {
                let (rows, incomplete) = decode_segment_prefix(&bytes)?;
                incomplete_tail = incomplete;
                rows
            } else if typed {
                decode_segment(&bytes)?
            } else {
                bytes
            };
            let text =
                String::from_utf8(bytes).map_err(|_| invalid("invalid UTF-8 event segment"))?;
            if typed || strict_legacy {
                validate_rows(&text, &mut seen)?;
            }
            segments.push((index, text));
        }
        if typed
            && let Some(health) = optional(run.read("health", METADATA_LIMIT))?
            && field(&health, "recording") == Some("stopped")
            && field(&health, "storage_errors") == Some("0")
            && field(&health, "suppressed") == Some("0")
            && (field(&health, "sequence").and_then(|n| n.parse::<u64>().ok()) != Some(seen.last)
                || seen
                    .first
                    .is_some_and(|first| seen.last - first + 1 != seen.count)
                || (field(&health, "rotated_bytes") == Some("0") && seen.count != seen.last))
        {
            return Err(invalid(
                "stopped recorder sequence differs from retained events",
            ));
        }
        if strict_legacy && segments.is_empty() {
            let health = run.read("health", METADATA_LIMIT)?;
            if field(&health, "sequence") != Some("0")
                && field(&health, "recording") != Some("starting")
            {
                return Err(invalid(
                    "empty diagnostic run has no starting or empty health record",
                ));
            }
        }
        Ok(Self {
            segments,
            incomplete_tail,
        })
    }
}

/// Export the complete retained event stream from a private run, including a live run.
/// Validation completes under the writer's lock before any text is returned.
pub fn event_text(path: &Path) -> io::Result<String> {
    let run = Directory::open_existing_run(path)?;
    let lock = run.file("lock", OFlags::RDONLY)?;
    lock.lock_shared()?;
    let locked = lock.metadata()?;
    let check_lock = || -> io::Result<()> {
        let entry = run.stat("lock")?;
        if (entry.st_dev, entry.st_ino) != (locked.dev(), locked.ino())
            || entry.st_nlink != 1
            || entry.st_uid != rustix::process::getuid().as_raw()
            || entry.st_mode & 0o077 != 0
        {
            return Err(invalid("diagnostic lock changed during snapshot"));
        }
        Ok(())
    };
    check_lock()?;
    let snapshot = Snapshot::read(&run, false, true)?;
    check_lock()?;
    drop(lock);
    Ok(snapshot
        .segments
        .into_iter()
        .map(|(_, text)| text)
        .collect())
}
