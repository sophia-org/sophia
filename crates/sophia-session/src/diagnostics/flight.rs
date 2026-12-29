//! The recent frame stream has an independent sequence. Only the four
//! numeric panel schemas enter it. Ordinary evidence stays in events.v1.
use std::fmt::Write;
use std::fs::File;
use std::io;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::Path;

use super::journal::Panel;
use super::storage::{Directory, invalid};
use sha2::{Digest, Sha256};

#[cfg(feature = "native-session")]
mod witness;
#[cfg(feature = "native-session")]
pub(super) use witness::Witness;
#[cfg(feature = "native-session")]
pub use witness::witness_main;

/// Recording policy for closed native panel events only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameHistory {
    /// Do not produce frame records. Ordinary diagnostic events remain active.
    Off,
    /// The original v1 journal, including all four frame records.
    Full,
    /// Keep the recent suffix in memory and persist it on exit.
    #[cfg(feature = "native-session")]
    Flight,
    /// Diagnostic cost control. This intentionally omits the four frame records.
    #[cfg(feature = "native-session")]
    Minimal,
}

const BYTES: usize = 4 * 1024 * 1024;
const WIDTH: usize = 16;
const SLOT: usize = WIDTH * 8;
const SLOTS: u64 = (BYTES / SLOT - 1) as u64;
// Leave space for an interrupted publication and for live readers. No
// partially written row ever displaces a member of the committed suffix.
const RETAIN: u64 = 32000;
const MAGIC: u64 = u64::from_le_bytes(*b"SPHFLT01");
const LIVE: &str = "flight.live";
const SAVED: &str = "flight.v1";
const MARK: &str = "flight.mark";
const HEADER: usize = 32;
const HASH: usize = 32;

fn offset(sequence: u64) -> usize {
    (1 + (sequence - 1) % SLOTS) as usize * SLOT
}

#[cfg(feature = "native-session")]
pub(super) struct Recorder {
    ring: sophia_linux_peer::AtomicRing,
    busy: std::sync::atomic::AtomicBool,
}

#[cfg(feature = "native-session")]
impl Recorder {
    pub(super) fn new() -> io::Result<Self> {
        let ring = sophia_linux_peer::AtomicRing::create(BYTES)?;
        ring.words()[0].store(MAGIC, std::sync::atomic::Ordering::Release);
        Ok(Self {
            ring,
            busy: false.into(),
        })
    }

    // No blocking, allocation, notification or file access on publication.
    pub(super) fn publish(&self, panel: Panel) -> bool {
        use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        if self.busy.swap(true, Acquire) {
            return false;
        }
        let words = self.ring.words();
        let Some(seq) = words[1].load(Relaxed).checked_add(1) else {
            self.busy.store(false, Release);
            return false;
        };
        let stamp = super::Stamp::now();
        let start = offset(seq) / 8;
        let row = &words[start..start + WIDTH];
        let mut fields = [0; WIDTH];
        fields[..4].copy_from_slice(&[seq, stamp.utc_msec, stamp.boot_msec, panel.tag() as u64]);
        fields[4..4 + panel.values().len()].copy_from_slice(panel.values());
        fields[15] = !seq;
        for (word, value) in row.iter().zip(fields) {
            word.store(value, Relaxed);
        }
        words[1].store(seq, Release);
        self.busy.store(false, Release);
        true
    }
}

fn bad() -> io::Error {
    invalid("invalid or unavailable diagnostic frame history")
}

fn word(bytes: &[u8], index: usize) -> u64 {
    u64::from_le_bytes(bytes[index * 8..index * 8 + 8].try_into().unwrap())
}

fn verify_file(file: &File) -> io::Result<()> {
    use rustix::fs::{SealFlags, fcntl_get_seals};
    let required = SealFlags::GROW | SealFlags::SHRINK | SealFlags::FUTURE_WRITE | SealFlags::SEAL;
    if !fcntl_get_seals(file)?.contains(required)
        || file.metadata()?.len() != BYTES as u64
        || !file.metadata()?.is_file()
    {
        return Err(bad());
    }
    Ok(())
}

fn high(file: &File) -> io::Result<u64> {
    let mut buf = [0; 16];
    file.read_exact_at(&mut buf, 0)?;
    if u64::from_ne_bytes(buf[..8].try_into().unwrap()) != MAGIC {
        return Err(bad());
    }
    Ok(u64::from_ne_bytes(buf[8..].try_into().unwrap()))
}

// Cold path only. A snapshot contains the committed suffix in sequence
// order. Never persist unused slots, including an interrupted next write.
fn snapshot(file: &File) -> io::Result<Vec<u8>> {
    verify_file(file)?;
    for _ in 0..3 {
        let last = high(file)?;
        let count = last.min(RETAIN);
        let mut bytes = Vec::with_capacity(HEADER + count as usize * SLOT + HASH);
        for n in [MAGIC, last, count, 0] {
            bytes.extend_from_slice(&n.to_le_bytes());
        }
        if count > 0 {
            let start = offset(last - count + 1);
            let size = count as usize * SLOT;
            let first = size.min(BYTES - start);
            bytes.resize(HEADER + size, 0);
            file.read_exact_at(&mut bytes[HEADER..HEADER + first], start as u64)?;
            if first < size {
                file.read_exact_at(&mut bytes[HEADER + first..], SLOT as u64)?;
            }
        }
        let end = high(file)?;
        if end < last || end - last >= SLOTS - RETAIN {
            continue;
        }
        #[cfg(target_endian = "big")]
        for chunk in bytes[HEADER..].chunks_exact_mut(8) {
            chunk.reverse();
        }
        let digest = Sha256::digest(&bytes);
        bytes.extend_from_slice(&digest);
        decode(&bytes, false)?;
        return Ok(bytes);
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "frame recorder wrapped during snapshot",
    ))
}

fn decode(bytes: &[u8], render: bool) -> io::Result<String> {
    if bytes.len() < HEADER + HASH || word(bytes, 0) != MAGIC || word(bytes, 3) != 0 {
        return Err(bad());
    }
    let last = word(bytes, 1);
    let count = last.min(RETAIN);
    if word(bytes, 2) != count || bytes.len() != HEADER + count as usize * SLOT + HASH {
        return Err(bad());
    }
    let (data, digest) = bytes.split_at(bytes.len() - HASH);
    if &Sha256::digest(data)[..] != digest {
        return Err(bad());
    }
    let mut text = String::new();
    for (index, row) in data[HEADER..].as_chunks::<SLOT>().0.iter().enumerate() {
        let seq = last - count + index as u64 + 1;
        if word(row, 0) != seq || word(row, 15) != !seq {
            return Err(bad());
        }
        let mut cursor = 4;
        let panel = Panel::unpack(word(row, 3).try_into().map_err(|_| bad())?, || {
            let field = word(row, cursor);
            cursor += 1;
            Ok(field)
        })?;
        if row[cursor * 8..15 * 8].iter().any(|b| *b != 0) {
            return Err(bad());
        }
        if render {
            writeln!(text, "{seq}\t{}\t{}\t{panel}", word(row, 1), word(row, 2)).unwrap();
        }
    }
    Ok(text)
}

fn optional<T>(value: io::Result<T>) -> io::Result<Option<T>> {
    match value {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn current(run: &Directory) -> io::Result<Option<Vec<u8>>> {
    if let Some(bytes) = optional(run.read_bytes(SAVED, BYTES as u64))? {
        return Ok(Some(bytes));
    }
    let Some(live) = optional(run.read(LIVE, 512))? else {
        return Ok(None);
    };
    let fields = live.split_whitespace().collect::<Vec<_>>();
    let [boot, pid, ticks, dev, ino] = fields.as_slice() else {
        return Err(bad());
    };
    let pid = pid.parse::<u32>().map_err(|_| bad())?;
    if super::boot_id()? != *boot || super::start_ticks(pid)? != *ticks {
        return Err(bad());
    }
    let source = format!("/proc/{pid}/fd/0");
    if !std::fs::read_link(&source)?.starts_with("/memfd:sophia-ring-producer (deleted)") {
        return Err(bad());
    }
    use rustix::fs::{Mode, OFlags, open};
    let file = File::from(open(
        source,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let meta = file.metadata()?;
    if meta.dev().to_string() != *dev
        || meta.ino().to_string() != *ino
        || super::start_ticks(pid)? != *ticks
    {
        return Err(bad());
    }
    snapshot(&file).map(Some)
}

pub(super) fn mark(run: &Directory, id: &str) -> io::Result<()> {
    if let Some(bytes) = current(run)? {
        decode(&bytes, false)?;
        let mut marked = id.as_bytes().to_vec();
        marked.push(b'\n');
        marked.extend(bytes);
        run.replace_bytes(MARK, &marked)?;
    }
    Ok(())
}

pub(super) fn marked(run: &Directory) -> io::Result<Option<(String, String)>> {
    let Some(bytes) = optional(run.read_bytes(MARK, BYTES as u64))? else {
        return Ok(None);
    };
    if bytes.get(36) != Some(&b'\n')
        || !bytes[..36]
            .iter()
            .all(|b| b.is_ascii_hexdigit() || *b == b'-')
    {
        return Err(bad());
    }
    Ok(Some((
        String::from_utf8(bytes[..36].to_vec()).map_err(|_| bad())?,
        decode(&bytes[37..], true)?,
    )))
}

pub(super) fn read(run: &Directory) -> io::Result<Option<String>> {
    current(run)?.map(|bytes| decode(&bytes, true)).transpose()
}

pub fn frame_text(path: &Path) -> io::Result<String> {
    let run = Directory::open_existing_run(path)?;
    let _lock = run.lock()?;
    read(&run)?.ok_or_else(bad)
}

#[path = "../../tests/support/diagnostic_flight.rs"]
mod tests;
