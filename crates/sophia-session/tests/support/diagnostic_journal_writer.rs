#![cfg(test)]

use super::*;
use crate::diagnostics::journal::decode_segment;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Temp(PathBuf);
impl Temp {
    fn open() -> (Self, Directory, JournalWriter) {
        let path = std::env::temp_dir().join(format!(
            "sophia-journal-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let dir = Directory::open(&path, true).unwrap();
        let writer = JournalWriter::start(&dir).unwrap().unwrap();
        (Self(path), dir, writer)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn open_descriptors_do_not_authorize_changed_names_or_permissions() {
    let (_temp, dir, writer) = Temp::open();
    {
        let _lock = writer.lock(&dir).unwrap();
        writer.verify_active(&dir).unwrap();
    }
    assert!(JournalWriter::start(&dir).is_err());
    let path = dir.path.join("events.0.v1");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(writer.verify_active(&dir).is_err());
    std::fs::rename(&path, dir.path.join("displaced")).unwrap();
    drop(
        dir.file("events.0.v1", OFlags::CREATE | OFlags::WRONLY)
            .unwrap(),
    );
    assert!(writer.verify_active(&dir).is_err());
    dir.rename("lock", "old-lock").unwrap();
    drop(dir.file("lock", OFlags::CREATE | OFlags::WRONLY).unwrap());
    assert!(writer.lock(&dir).is_err());
}

#[test]
fn the_first_suppression_notice_must_also_fit_the_remaining_space() {
    let (_temp, dir, mut writer) = Temp::open();
    let _lock = writer.lock(&dir).unwrap();
    let mut budget = SegmentBudget::default();
    let (mut seq, mut rotated) = (100, 0);
    let name = "sophia_count";
    assert!(matches!(
        budget.admit(name, NAME_SEGMENT_SHARE),
        Admission::Written
    ));
    // Simulate a full logical segment where the incoming short row would
    // fit and the longer share_spent receipt would not.
    writer.logical[0] = SEGMENT_LIMIT - 40;
    let event = Event::Line(
        Stamp {
            utc_msec: 1,
            boot_msec: 2,
        },
        name.to_string(),
    );
    writer
        .append(&dir, &event, &mut seq, &mut rotated, &mut budget)
        .unwrap();
    writer.flush(&dir).unwrap();
    assert!(dir.path.join("events.1.v1").exists());
    let text = decode_segment(&dir.read_bytes("events.0.v1", SEGMENT_LIMIT).unwrap()).unwrap();
    assert_eq!(text, b"101\t1\t2\tsophia_count\n");
    assert_eq!(writer.logical[0], text.len() as u64);
    assert_eq!((rotated, budget.total_suppressed()), (0, 0));
}

#[test]
fn an_append_failure_counts_pending_source_records_without_counting_a_notice_twice() {
    let (_temp, dir, mut writer) = Temp::open();
    let _lock = writer.lock(&dir).unwrap();
    let mut budget = SegmentBudget::default();
    let (mut seq, mut rotated) = (0, 0);
    let stamp = Stamp {
        utc_msec: 1,
        boot_msec: 2,
    };
    let ordinary = Event::Line(stamp, "sophia_count".to_string());
    writer
        .append(&dir, &ordinary, &mut seq, &mut rotated, &mut budget)
        .unwrap();
    // A read-only fd for the very same inode makes write_all fail on the
    // real append path when the identity sidecar requires a flush.
    writer.active = Pinned::new(dir.file("events.0.v1", OFlags::RDONLY).unwrap()).unwrap();
    let identity = Event::Line(stamp, "sophia_session_component schema=1".to_string());
    assert!(
        writer
            .append(&dir, &identity, &mut seq, &mut rotated, &mut budget)
            .is_err()
    );
    let lost = u64::from(!writer.current_buffered) + writer.abandon();
    assert_eq!(lost, 2);
    assert!(writer.failed);
    assert_eq!(writer.abandon(), 0);
}

#[test]
fn a_failed_short_batch_rolls_back_only_its_own_bytes() {
    struct Short {
        written: usize,
    }
    impl Write for Short {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.written != 0 {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.written = buf.len().min(13);
            Ok(self.written)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut rollback = 0;
    let mut dest = Short { written: 0 };
    let err = write_batch(&mut dest, &[0; 32], |n| {
        rollback = n;
        Ok(())
    })
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::StorageFull);
    assert_eq!(rollback, 13);
}
