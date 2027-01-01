//! A bounded producer queue keeps diagnostic disk I/O off the session owner loop.
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::storage::Directory;
use super::{METADATA_LIMIT, SEGMENT_LIMIT, SEGMENTS, Stamp};

mod budget;
#[cfg(feature = "native-session")]
mod journal_worker;
#[cfg(feature = "native-session")]
mod journal_writer;
#[cfg(feature = "experimental-panel-transfer")]
mod panel;
mod session;
#[cfg(feature = "experimental-panel-loan")]
mod sheet;

use budget::{Admission, NAME_SEGMENT_SHARE, SegmentBudget, budget_name};

const QUEUE_CAPACITY: usize = 256;
pub const DIAGNOSTIC_RECORD_MAX_BYTES: usize = 4096;

static SINK: OnceLock<Sink> = OnceLock::new();
static INSTALL_LOCK: Mutex<()> = Mutex::new(());

use super::flight::FrameHistory;
struct Sink {
    #[cfg(feature = "native-session")]
    history: FrameHistory,
    #[cfg(feature = "native-session")]
    recorder: Option<super::flight::Recorder>,
    sender: SyncSender<Event>,
    priority: SyncSender<Event>,
    identities: SyncSender<IdentityJob>,
    discarded: Arc<AtomicU64>,
}

enum Event {
    Line(Stamp, String),
    #[cfg(feature = "native-session")]
    Panel(Stamp, super::journal::Panel),
}

struct IdentityJob(Stamp, &'static str, u64, Option<File>);

pub struct Capture {
    #[cfg(feature = "native-session")]
    _witness: Option<super::flight::Witness>,
    stop: Arc<AtomicBool>,
    finished: mpsc::Receiver<()>,
    /// The run's directory, for its failure cause.
    run: Directory,
}

/// A failed run's cause, kept beside its records. The text is the run's own
/// error, which the records never carry; like application output it is
/// private, and `keep` leaves it out unless asked.
pub const FAILURE_CAUSE: &str = "failure-cause";
/// The most of a failure's text kept, before escaping.
const FAILURE_CAUSE_LIMIT: usize = 1024;

pub fn recording() -> bool {
    SINK.get().is_some()
}

/// Returns true when the installed capture owns presentation, including when
/// a full queue discards this line. Callers must not fall back to an unbounded log.
pub fn capture_line(line: &str) -> bool {
    let Some(sink) = SINK.get() else {
        return false;
    };
    if line.len() > DIAGNOSTIC_RECORD_MAX_BYTES {
        sink.discarded.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    if let Some(line) = reduced_record(line) {
        send(sink, Event::Line(Stamp::now(), line));
    }
    true
}

/// This closed type admits only the numeric fields and flags of the native
/// binding and completion schemas. Text callers must use capture_line.
#[cfg(feature = "native-session")]
pub fn capture_native_panel(record: &sophia_backend_live::NativePanelEvidence) -> bool {
    capture_fixed_record(|| super::journal::Panel::from_native(record))
}

#[cfg(feature = "native-session")]
pub(crate) fn capture_content_frame(record: &crate::output::content_frame::ContentFrame) -> bool {
    capture_fixed_record(|| super::journal::Panel::from_content(record))
}

#[cfg(feature = "native-session")]
fn capture_fixed_record(record: impl FnOnce() -> super::journal::Panel) -> bool {
    let Some(sink) = SINK.get() else {
        return false;
    };
    match sink.history {
        FrameHistory::Full => send(sink, Event::Panel(Stamp::now(), record())),
        FrameHistory::Off | FrameHistory::Minimal => (),
        FrameHistory::Flight => {
            if !sink.recorder.as_ref().is_some_and(|r| r.publish(record())) {
                sink.discarded.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    true
}

/// Pin the executed inode while the supervised peer is known to be alive.
/// The PID is host control state; only the role, epoch and digest are persisted.
pub fn capture_process_identity(role: &'static str, pid: u32, epoch: u64) {
    let Some(sink) = SINK.get() else {
        return;
    };
    if !matches!(role, "wm" | "shell" | "sophia") {
        return;
    }
    let file = File::open(format!("/proc/{pid}/exe")).ok();
    let stamp = Stamp::now();
    send(
        sink,
        Event::Line(
            stamp,
            format!(
                "sophia_session_component schema=1 role={role} epoch={epoch} digest=unavailable status=pending"
            ),
        ),
    );
    if sink
        .identities
        .try_send(IdentityJob(stamp, role, epoch, file))
        .is_err()
    {
        sink.discarded.fetch_add(1, Ordering::Relaxed);
    }
}

fn identity_record(line: &str) -> bool {
    [
        "sophia_live_desktop_profile ",
        // One record per proof session. Keep it with the profile even when
        // the rotating event history fills before an external deadline.
        "sophia_live_session_startup schema=2 status=ready ",
        "sophia_session_component ",
        "sophia_session_profile ",
        "sophia_config_reload ",
    ]
    .iter()
    .any(|prefix| line.starts_with(prefix))
}

/// Sparse shell records that explain a failure hours later, kept beside the
/// rotating segments. The vocabulary is closed by record and status: feedback
/// and anything a service pass can repeat stay in the segments alone.
pub(super) const NOTABLE: &str = "notable.log";

fn notable_record(line: &str) -> bool {
    let mut words = line.split(' ');
    match words.next() {
        #[cfg(feature = "experimental-panel-transfer")]
        Some(name) if panel::family(name) => true,
        #[cfg(feature = "experimental-panel-loan")]
        Some("sophia_panel_sheet") => true,
        Some("sophia_native_launcher" | "sophia_catalog_launch") => true,
        Some("sophia_shell_component") => words
            .find_map(|word| word.strip_prefix("status="))
            .is_some_and(|status| {
                matches!(
                    status,
                    "negotiated"
                        | "negotiation_failed"
                        | "process_exited"
                        | "memory_limit_hits"
                        | "process_failed"
                        | "stop_failed"
                        | "start_refused"
                        | "start_failed"
                        | "start_backoff"
                        | "catalog_failed"
                        | "dock_failed"
                        | "service_failed"
                        | "input_failed"
                )
            }),
        _ => false,
    }
}

/// Keep one entry until the file is full, then say so once. A full file is
/// not a storage failure: the segments still hold the record.
fn append_notable(directory: &Directory, entry: &str, full: &mut bool) -> io::Result<()> {
    const FULL: &str = "sophia_session_notable schema=1 status=full\n";
    if *full {
        return Ok(());
    }
    let used = match directory.stat(NOTABLE) {
        Ok(stat) => u64::try_from(stat.st_size).unwrap_or(METADATA_LIMIT),
        Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
        Err(error) => return Err(error),
    };
    // Room for the notice is reserved from the first entry on.
    if used + (entry.len() + 64 + FULL.len()) as u64 <= METADATA_LIMIT {
        return directory.append(NOTABLE, entry, METADATA_LIMIT);
    }
    *full = true;
    // The notice stands where the refused entry would have: same stamps.
    let stamps = entry
        .match_indices('\t')
        .nth(2)
        .map_or("", |(end, _)| &entry[..=end]);
    directory.append(NOTABLE, &format!("{stamps}{FULL}"), METADATA_LIMIT)
}

/// Why the session ended. These are the last records a failed login leaves,
/// written as the owner is already returning, so they must not wait behind a
/// burst of ordinary records or be dropped when that burst fills the queue.
fn terminal_record(line: &str) -> bool {
    [
        "sophia_session_failure ",
        "sophia_session_result ",
        "sophia_session_panic ",
    ]
    .iter()
    .any(|prefix| line.starts_with(prefix))
}

fn send(sink: &Sink, event: Event) {
    let urgent = match &event {
        Event::Line(_, line) => identity_record(line) || terminal_record(line),
        #[cfg(feature = "native-session")]
        Event::Panel(_, _) => false,
    };
    let sender = if urgent { &sink.priority } else { &sink.sender };
    if matches!(
        sender.try_send(event),
        Err(TrySendError::Full(_) | TrySendError::Disconnected(_))
    ) {
        sink.discarded.fetch_add(1, Ordering::Relaxed);
    }
}

impl Capture {
    pub fn start(path: &Path) -> io::Result<Self> {
        Self::start_with_history(path, FrameHistory::Full, Path::new("/proc/self/exe"))
    }

    pub fn start_with_history(
        path: &Path,
        history: FrameHistory,
        witness_exe: &Path,
    ) -> io::Result<Self> {
        #[cfg(not(feature = "native-session"))]
        let _ = (history, witness_exe);
        let _install = INSTALL_LOCK
            .lock()
            .map_err(|_| io::Error::other("capture installation lock poisoned"))?;
        if SINK.get().is_some() {
            return Err(io::Error::other("session capture already installed"));
        }
        let directory = Directory::open(path, false)?;
        let run = Directory::open(path, false)?;
        #[cfg(feature = "native-session")]
        let journal = journal_writer::JournalWriter::start(&directory)?;
        #[cfg(not(feature = "native-session"))]
        refuse_binary_run(&directory)?;
        #[cfg(feature = "native-session")]
        let (recorder, witness) = {
            if matches!(history, FrameHistory::Flight | FrameHistory::Minimal) && journal.is_none()
            {
                return Err(io::Error::other(
                    "frame history requires a fresh native journal",
                ));
            }
            if history == FrameHistory::Flight {
                let recorder = super::flight::Recorder::new()?;
                let witness = super::flight::Witness::start(path, &recorder, witness_exe)?;
                (Some(recorder), Some(witness))
            } else {
                if history == FrameHistory::Minimal {
                    let _lock = run.lock()?;
                    run.replace(
                        "flight.health",
                        "schema=1 status=minimal published=0 retained=0\n",
                    )?;
                }
                (None, None)
            }
        };
        let discarded = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);
        let (priority_tx, priority_rx) = mpsc::sync_channel(32);
        let (identity_tx, identity_rx) = mpsc::sync_channel::<IdentityJob>(8);
        let hash_stop = stop.clone();
        std::thread::Builder::new().name("session-identities".into()).spawn(move || {
            while !hash_stop.load(Ordering::Acquire) {
                let Ok(IdentityJob(stamp, role, epoch, file)) = identity_rx.recv_timeout(Duration::from_millis(100)) else { continue; };
                let digest = file.and_then(|mut file| {
                    let mut hasher = Sha256::new();
                    io::copy(&mut file, &mut hasher).ok()?;
                    Some(format!("{:x}", hasher.finalize()))
                }).unwrap_or_else(|| "unavailable".into());
                if let Some(sink) = SINK.get() {
                    send(sink, Event::Line(stamp, format!("sophia_session_component schema=1 role={role} epoch={epoch} digest={digest} status=complete")));
                }
            }
        })?;
        let (finished_tx, finished) = mpsc::channel();
        SINK.set(Sink {
            #[cfg(feature = "native-session")]
            history,
            #[cfg(feature = "native-session")]
            recorder,
            sender,
            priority: priority_tx,
            identities: identity_tx,
            discarded: discarded.clone(),
        })
        .map_err(|_| io::Error::other("session capture already installed"))?;
        let worker_stop = stop.clone();
        std::thread::Builder::new()
            .name("session-records".into())
            .spawn(move || {
                #[cfg(feature = "native-session")]
                if let Some(journal) = journal {
                    journal_worker::run(
                        journal,
                        &directory,
                        &receiver,
                        &priority_rx,
                        &worker_stop,
                        &discarded,
                    );
                    let _ = finished_tx.send(());
                    return;
                }
                let mut sequence = 0u64;
                let mut rotated = 0u64;
                let mut errors = 0u64;
                let mut notable_full = false;
                let mut budget = SegmentBudget::default();
                let mut synced = Instant::now();
                loop {
                    // Read before looking. The wait is on the ordinary queue
                    // alone, so a priority record can arrive during it; when
                    // the stop is read only after a wait that found nothing,
                    // that record is abandoned. Read first, a priority record
                    // accepted before the stop is found by a later pass.
                    let stopping = worker_stop.load(Ordering::Acquire);
                    let event = match priority_rx.try_recv() {
                        Ok(event) => Some(event),
                        Err(_) => match receiver.recv_timeout(Duration::from_millis(100)) {
                            Ok(event) => Some(event),
                            Err(mpsc::RecvTimeoutError::Timeout) => None,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        },
                    };
                    let empty = event.is_none();
                    let result = (|| -> io::Result<()> {
                        let _lock = directory.lock()?;
                        if let Some(event) = event {
                            let (stamp, line, identity) = match event {
                                Event::Line(stamp, line) => {
                                    let identity = identity_record(&line);
                                    (stamp, line, identity)
                                }
                                #[cfg(feature = "native-session")]
                                Event::Panel(stamp, panel) => (stamp, panel.to_string(), false),
                            };
                            let entry = append_event(
                                &directory,
                                stamp,
                                &line,
                                &mut rotated,
                                &mut sequence,
                                &mut budget,
                            )?;
                            // The identity journal is separately bounded and
                            // carries the small, sparse vocabulary the share
                            // exists to protect, so it takes the record even
                            // when the event segment's budget refused it.
                            if identity {
                                directory.append("identity.log", &entry, METADATA_LIMIT)?;
                            }
                            if notable_record(&line) {
                                append_notable(&directory, &entry, &mut notable_full)?;
                            }
                        }
                        if synced.elapsed() >= Duration::from_secs(5) || (empty && stopping) {
                            for name in ["events.0.log", "identity.log", NOTABLE] {
                                match directory.sync(name) {
                                    Ok(()) => {}
                                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                                    Err(error) => return Err(error),
                                }
                            }
                            write_health(
                                &directory,
                                sequence,
                                discarded.load(Ordering::Relaxed),
                                rotated,
                                budget.total_suppressed(),
                                errors,
                                if stopping { "stopped" } else { "running" },
                            )?;
                            synced = Instant::now();
                        }
                        Ok(())
                    })();
                    if result.is_err() {
                        errors = errors.saturating_add(1);
                        if !empty {
                            discarded.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    if empty && stopping {
                        break;
                    }
                }
                let _ = finished_tx.send(());
            })?;
        Ok(Self {
            #[cfg(feature = "native-session")]
            _witness: witness,
            stop,
            finished,
            run,
        })
    }

    /// Keeps `cause`, the run's error, as its failure cause: at most
    /// FAILURE_CAUSE_LIMIT bytes, control and non-ASCII bytes escaped, a
    /// cut marked. A failure needs its text to be diagnosed, and the session
    /// records deliberately hold none.
    pub fn record_failure_cause(&self, cause: &str) -> io::Result<()> {
        let bytes = cause.as_bytes();
        let kept = &bytes[..bytes.len().min(FAILURE_CAUSE_LIMIT)];
        let mut text = super::application::escape_bytes(kept);
        if kept.len() < bytes.len() {
            text.push_str(" [cut]");
        }
        text.push('\n');
        let _lock = self.run.lock()?;
        self.run.replace(FAILURE_CAUSE, &text)
    }
}

// Reduced recorders retain their text format and cannot append text to a
// native recorder's binary run. Inspecting such histories is always supported.
#[cfg(not(feature = "native-session"))]
fn refuse_binary_run(directory: &Directory) -> io::Result<()> {
    use super::journal::{FORMAT_MARKER, segment_name};
    use rustix::fs::OFlags;
    let _lock = directory.lock()?;
    for name in std::iter::once(FORMAT_MARKER.to_owned()).chain((0..SEGMENTS).map(segment_name)) {
        match directory.file(&name, OFlags::RDONLY) {
            Ok(_) => return Err(io::Error::other("diagnostic journal already exists")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    directory.file(
        "events.0.log",
        OFlags::WRONLY | OFlags::CREATE | OFlags::APPEND,
    )?;
    Ok(())
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // A wedged filesystem must not prevent TTY recovery. A stale health
        // record truthfully leaves the last unsynchronized tail unconfirmed.
        let _ = self.finished.recv_timeout(Duration::from_millis(500));
    }
}

fn write_health(
    directory: &Directory,
    sequence: u64,
    discarded: u64,
    rotated: u64,
    suppressed: u64,
    errors: u64,
    state: &str,
) -> io::Result<()> {
    directory.replace("health", &format!("sequence={sequence}\ndiscarded={discarded}\nrotated_bytes={rotated}\nsuppressed={suppressed}\nstorage_errors={errors}\nrecording={state}\nsynchronized_boot_msec={}\n", Stamp::now().boot_msec))
}

/// Append one record, rotating and enforcing the per-name share.
///
/// Formats the entry here rather than taking one, because rotation writes
/// records of its own: a segment that closes with names it had to suppress
/// says so at the head of the next one, and those records must carry the
/// sequence numbers *before* the record whose arrival rotated the segment.
/// The entry is reformatted after a rotation for exactly that reason, which
/// costs one `format!` per fifteen megabytes.
///
/// Returns the entry as written, for the identity journal to reuse.
fn append_event(
    directory: &Directory,
    stamp: Stamp,
    line: &str,
    rotated: &mut u64,
    sequence: &mut u64,
    budget: &mut SegmentBudget,
) -> io::Result<String> {
    use rustix::fs::OFlags;
    let format_entry = |sequence: u64| {
        format!(
            "{sequence}\t{}\t{}\t{line}\n",
            stamp.utc_msec, stamp.boot_msec
        )
    };
    let mut entry = format_entry(sequence.saturating_add(1));
    let open_segment = || {
        directory.file(
            "events.0.log",
            OFlags::WRONLY | OFlags::CREATE | OFlags::APPEND,
        )
    };
    let file = open_segment()?;
    let rotate = file.metadata()?.len() + entry.len() as u64 > SEGMENT_LIMIT;
    if rotate {
        let oldest = format!("events.{}.log", SEGMENTS - 1);
        if let Ok(file) = directory.file(&oldest, OFlags::RDONLY) {
            *rotated = rotated.saturating_add(file.metadata()?.len());
        }
        for index in (0..SEGMENTS - 1).rev() {
            let source = directory.path.join(format!("events.{index}.log"));
            let target = directory.path.join(format!("events.{}.log", index + 1));
            match std::fs::rename(source, target) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        // What the closed segment refused, said out loud at the head of the
        // new one. A suppressed record is still evidence of its own kind's
        // volume, and silence here would make a bounded log read like a quiet
        // session.
        let suppressed = budget.rotate();
        if !suppressed.is_empty() {
            let mut file = open_segment()?;
            for (name, count) in suppressed {
                *sequence = sequence.saturating_add(1);
                let notice = Stamp::now();
                file.write_all(
                    format!(
                        "{sequence}\t{}\t{}\tsophia_session_record_budget schema=1 status=suppressed name={name} suppressed={count} share_bytes={NAME_SEGMENT_SHARE}\n",
                        notice.utc_msec, notice.boot_msec,
                    )
                    .as_bytes(),
                )?;
            }
            entry = format_entry(sequence.saturating_add(1));
        }
    }
    // All segment operations hold the directory lock. After a rename, the
    // size check's descriptor still points at the retired segment.
    let append = |bytes: &[u8]| {
        let mut active = if rotate { open_segment()? } else { file };
        active.write_all(bytes)
    };
    *sequence = sequence.saturating_add(1);
    let name = budget_name(line);
    match budget.admit(name, entry.len() as u64) {
        Admission::Written => {}
        Admission::Suppressed => return Ok(entry),
        Admission::SuppressedFirst => {
            // Said where the cut begins, so the gap in a kind is visible in
            // the segment it happens in rather than inferable only from the
            // health total. The count follows at rotation.
            *sequence = sequence.saturating_add(1);
            let notice = Stamp::now();
            append(
                format!(
                    "{sequence}\t{}\t{}\tsophia_session_record_budget schema=1 status=share_spent name={name} share_bytes={NAME_SEGMENT_SHARE}\n",
                    notice.utc_msec, notice.boot_msec,
                )
                .as_bytes(),
            )?;
            return Ok(entry);
        }
    }
    append(entry.as_bytes())?;
    Ok(entry)
}

include!("capture/records.rs");
