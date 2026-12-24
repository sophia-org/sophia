//! Charge and append only records already waiting. Priority is checked before
//! each further dequeue, and no filesystem lock spans a queue wait.
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::{Directory, Event, SegmentBudget, journal_writer::JournalWriter, write_health};

const MAX_READY_BATCH: usize = 16;

pub(super) fn run(
    mut writer: JournalWriter,
    directory: &Directory,
    ordinary: &Receiver<Event>,
    priority: &Receiver<Event>,
    stop: &AtomicBool,
    discarded: &AtomicU64,
) {
    let mut sequence = 0u64;
    let mut rotated = 0;
    let mut errors = 0u64;
    let mut budget = SegmentBudget::default();
    let mut synced = Instant::now();
    loop {
        // Acquire before trying either queue so stop can only end an empty
        // pass after any priority events admitted before it have been checked.
        let stopping = stop.load(Ordering::Acquire);
        let first = match priority.try_recv() {
            Ok(event) => Some(event),
            Err(_) => match ordinary.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
        };
        let empty = first.is_none();
        let finished = stopping && empty;
        let sync_due = finished || synced.elapsed() >= Duration::from_secs(5);
        if empty && !sync_due {
            continue;
        }
        let mut remaining = first;
        let result = (|| -> io::Result<()> {
            let _lock = writer.lock(directory)?;
            if remaining.is_some() && !writer.failed {
                writer.verify_active(directory)?;
            }
            for i in 0..MAX_READY_BATCH {
                let Some(event) = remaining.take() else {
                    break;
                };
                if writer.failed {
                    discarded.fetch_add(1, Ordering::Relaxed);
                } else if let Err(error) =
                    writer.append(directory, &event, &mut sequence, &mut rotated, &mut budget)
                {
                    // The current event may not have reached the append buffer.
                    discarded.fetch_add(u64::from(!writer.current_buffered), Ordering::Relaxed);
                    return Err(error);
                }
                if i + 1 < MAX_READY_BATCH {
                    remaining = priority.try_recv().or_else(|_| ordinary.try_recv()).ok();
                }
            }
            writer.flush(directory)?;
            if sync_due {
                if !writer.failed {
                    writer.sync(directory)?;
                }
                for name in ["identity.log", super::NOTABLE] {
                    match directory.sync(name) {
                        Ok(()) => {}
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(e) => return Err(e),
                    }
                }
                let state = if writer.failed {
                    "failed"
                } else if finished {
                    "stopped"
                } else {
                    "running"
                };
                write_health(
                    directory,
                    sequence,
                    discarded.load(Ordering::Relaxed),
                    rotated,
                    budget.total_suppressed(),
                    errors,
                    state,
                )?;
                synced = Instant::now();
            }
            Ok(())
        })();
        if result.is_err() {
            errors = errors.saturating_add(1);
            discarded.fetch_add(
                writer.abandon() + u64::from(remaining.is_some()),
                Ordering::Relaxed,
            );
            // Try to publish failed health promptly if the directory stays accessible.
            if !sync_due {
                synced = Instant::now()
                    .checked_sub(Duration::from_secs(5))
                    .unwrap_or(synced);
            }
        }
        if finished {
            break;
        }
    }
}
