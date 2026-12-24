//! One capture worker owns the binary segments. Readers serialize snapshots
//! with its existing run lock. Cached descriptors are never used after the
//! directory entry changes, and the lock is released before waiting for input.
use std::fs::File;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;

use rustix::fs::{FileType, OFlags, Stat};

use super::budget::{Admission, NAME_SEGMENT_SHARE, SegmentBudget};
use super::{Directory, Event, SEGMENT_LIMIT, SEGMENTS, Stamp};
use crate::diagnostics::journal::{Body, FORMAT_MARKER, FORMAT_V1, segment_name};

struct Pinned {
    file: Arc<File>,
    device: u64,
    inode: u64,
}

impl Pinned {
    fn new(file: File) -> io::Result<Self> {
        let meta = file.metadata()?;
        Ok(Self {
            file: Arc::new(file),
            device: meta.dev(),
            inode: meta.ino(),
        })
    }

    fn validate(&self, stat: &Stat) -> io::Result<()> {
        if self.device != stat.st_dev
            || self.inode != stat.st_ino
            || FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
            || stat.st_uid != rustix::process::getuid().as_raw()
            || stat.st_mode & 0o077 != 0
            || stat.st_nlink != 1
        {
            return Err(changed());
        }
        Ok(())
    }
}

fn changed() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "diagnostic journal file changed during capture",
    )
}

pub(super) struct Lock(Arc<File>);

impl Drop for Lock {
    fn drop(&mut self) {
        // Closing the recorder also releases the kernel lock.
        let _ = self.0.unlock();
    }
}

pub(super) struct JournalWriter {
    lock: Pinned,
    active: Pinned,
    physical: u64,
    logical: [u64; SEGMENTS],
    pending: Vec<u8>,
    pending_count: u64,
    pub(super) current_buffered: bool,
    notable_full: bool,
    /// A partial write or interrupted rotation leaves a recoverable prefix.
    /// Never put a later record beyond an unconfirmed tail.
    pub(super) failed: bool,
}

impl JournalWriter {
    pub(super) fn start(directory: &Directory) -> io::Result<Option<Self>> {
        let lock = Pinned::new(directory.lock()?)?;
        let present = |name: &str| -> io::Result<bool> {
            match directory.stat(name) {
                Ok(_) => Ok(true),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(e) => Err(e),
            }
        };
        if present(FORMAT_MARKER)? {
            return Err(changed());
        }
        let mut legacy = false;
        for i in 0..SEGMENTS {
            if present(&segment_name(i))? {
                return Err(changed());
            }
            legacy |= present(&format!("events.{i}.log"))?;
        }
        if legacy {
            return Ok(None);
        }
        directory.replace_bytes(FORMAT_MARKER, FORMAT_V1)?;
        let active = Self::create_segment(directory)?;
        lock.file.unlock()?;
        Ok(Some(Self {
            lock,
            active,
            physical: 0,
            logical: [0; SEGMENTS],
            pending: Vec::with_capacity(4096),
            pending_count: 0,
            current_buffered: false,
            notable_full: false,
            failed: false,
        }))
    }

    fn create_segment(directory: &Directory) -> io::Result<Pinned> {
        Pinned::new(directory.file(
            "events.0.v1",
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::APPEND,
        )?)
    }

    pub(super) fn lock(&self, directory: &Directory) -> io::Result<Lock> {
        self.lock.validate(&directory.stat("lock")?)?;
        self.lock.file.lock()?;
        let guard = Lock(Arc::clone(&self.lock.file));
        self.lock.validate(&directory.stat("lock")?)?;
        Ok(guard)
    }

    pub(super) fn verify_active(&self, directory: &Directory) -> io::Result<()> {
        let stat = directory.stat("events.0.v1")?;
        self.active.validate(&stat)?;
        if u64::try_from(stat.st_size).ok() != Some(self.physical) {
            return Err(changed());
        }
        Ok(())
    }

    pub(super) fn flush(&mut self, directory: &Directory) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let mut file = self.active.file.as_ref();
        write_batch(&mut file, &self.pending, |written| {
            // A short append followed by an error can include several whole
            // frames. Roll the entire unconfirmed batch back while locked,
            // only if the same private inode still has exactly our own tail.
            let stat = directory.stat("events.0.v1")?;
            self.active.validate(&stat)?;
            if u64::try_from(stat.st_size).ok() != Some(self.physical + written as u64) {
                return Err(changed());
            }
            self.active.file.set_len(self.physical)
        })?;
        self.physical += self.pending.len() as u64;
        self.pending.clear();
        self.pending_count = 0;
        self.current_buffered = false;
        Ok(())
    }

    pub(super) fn abandon(&mut self) -> u64 {
        self.failed = true;
        self.pending.clear();
        std::mem::take(&mut self.pending_count)
    }

    pub(super) fn sync(&self, directory: &Directory) -> io::Result<()> {
        // On failure, health may count drops/errors, but "stopped" must not
        // imply a successful sync of a replaced or unconfirmed active name.
        self.verify_active(directory)?;
        self.active.file.sync_all()
    }

    fn buffer(&mut self, body: Body<'_>, seq: u64, stamp: Stamp, length: u64) {
        self.logical[0] += length;
        body.encode(&mut self.pending, seq, stamp);
    }

    fn notice(&mut self, seq: u64, stamp: Stamp, notice: &str) {
        let body = Body::Text(notice);
        let length = body.entry_len(seq, stamp) as u64;
        self.buffer(body, seq, stamp, length);
    }

    fn rotate(&mut self, directory: &Directory, rotated: &mut u64) -> io::Result<()> {
        self.flush(directory)?;
        self.active.file.sync_all()?;
        for i in (0..SEGMENTS - 1).rev() {
            let src = segment_name(i);
            let dst = segment_name(i + 1);
            // Only overwrite or move regular private single-link segments.
            // A failure ends recording before any later append.
            for name in [&src, &dst] {
                match directory.file(name, OFlags::RDONLY) {
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
            match directory.rename(&src, &dst) {
                Ok(()) => {}
                Err(e) if i != 0 && self.logical[i] == 0 && e.kind() == io::ErrorKind::NotFound => {
                }
                Err(e) => return Err(e),
            }
        }
        self.active = Self::create_segment(directory)?;
        self.physical = 0;
        *rotated = rotated.saturating_add(self.logical[SEGMENTS - 1]);
        self.logical.rotate_right(1);
        self.logical[0] = 0;
        Ok(())
    }

    pub(super) fn append(
        &mut self,
        directory: &Directory,
        event: &Event,
        sequence: &mut u64,
        rotated: &mut u64,
        budget: &mut SegmentBudget,
    ) -> io::Result<()> {
        self.current_buffered = false;
        let (stamp, body) = match event {
            Event::Line(stamp, line) => (*stamp, Body::Text(line)),
            Event::Panel(stamp, panel) => (*stamp, Body::Panel(panel)),
        };
        let next = |seq: u64| {
            seq.checked_add(1)
                .ok_or_else(|| io::Error::other("diagnostic sequence exhausted"))
        };
        let mut assigned = next(*sequence)?;
        let mut length = body.entry_len(assigned, stamp) as u64;
        let name = body.name();
        let remaining = SEGMENT_LIMIT - self.logical[0];
        // Near the boundary a short refused row may generate a longer notice.
        // Rotate before admitting it if the actual notice would overflow.
        let share_notice = || {
            format!(
                "sophia_session_record_budget schema=1 status=share_spent name={name} share_bytes={NAME_SEGMENT_SHARE}"
            )
        };
        let first_notice =
            if remaining < name.len() as u64 + 192 && budget.next_starts_suppression(name) {
                Some((share_notice(), Stamp::now()))
            } else {
                None
            };
        let need_space = if let Some((line, now)) = &first_notice {
            Body::Text(line).entry_len(next(assigned)?, *now) as u64 > remaining
        } else {
            false
        };
        if length > remaining || need_space {
            self.rotate(directory, rotated)?;
            for (name, count) in budget.rotate() {
                *sequence = next(*sequence)?;
                let notice = format!(
                    "sophia_session_record_budget schema=1 status=suppressed name={name} suppressed={count} share_bytes={NAME_SEGMENT_SHARE}"
                );
                self.notice(*sequence, Stamp::now(), &notice);
            }
            assigned = next(*sequence)?;
            length = body.entry_len(assigned, stamp) as u64;
        }
        *sequence = assigned;
        match budget.admit(name, length) {
            Admission::Written => {
                self.buffer(body, assigned, stamp, length);
                self.pending_count += 1;
                self.current_buffered = true;
            }
            Admission::Suppressed => {}
            Admission::SuppressedFirst => {
                *sequence = next(*sequence)?;
                let (notice, now) = first_notice.unwrap_or_else(|| (share_notice(), Stamp::now()));
                self.notice(*sequence, now, &notice);
                self.pending_count += 1;
                self.current_buffered = true;
            }
        }
        // Both files take the record even when its segment share is spent.
        if let Event::Line(_, line) = event {
            let entry = || {
                format!(
                    "{assigned}\t{}\t{}\t{line}\n",
                    stamp.utc_msec, stamp.boot_msec
                )
            };
            if super::identity_record(line) {
                self.flush(directory)?;
                directory.append("identity.log", &entry(), super::METADATA_LIMIT)?;
            } else if super::notable_record(line) {
                self.flush(directory)?;
                super::append_notable(directory, &entry(), &mut self.notable_full)?;
            }
        }
        Ok(())
    }
}

// Unlike write_all, report how much belongs to this append when it fails.
fn write_batch(
    out: &mut impl Write,
    bytes: &[u8],
    rollback: impl FnOnce(usize) -> io::Result<()>,
) -> io::Result<()> {
    let mut written = 0;
    while written < bytes.len() {
        let error = match out.write(&bytes[written..]) {
            Ok(0) => io::ErrorKind::WriteZero.into(),
            Ok(n) => {
                written += n;
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => e,
        };
        if written != 0 {
            rollback(written)?;
        }
        return Err(error);
    }
    Ok(())
}

#[path = "../../../tests/support/diagnostic_journal_writer.rs"]
mod tests;
