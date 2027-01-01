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

fn append_line(
    writer: &mut JournalWriter,
    dir: &Directory,
    budget: &mut SegmentBudget,
    sequence: &mut u64,
    line: &str,
) {
    let stamp = Stamp {
        utc_msec: 1,
        boot_msec: 2,
    };
    writer
        .append(
            dir,
            &Event::Line(stamp, line.to_string()),
            sequence,
            &mut 0,
            budget,
        )
        .unwrap();
}

#[test]
fn an_early_failure_outlives_every_segment() {
    const FAILURE: &str =
        "sophia_shell_component schema=1 status=catalog_failed slot=1 stage=input cause=codec";
    let (_temp, dir, mut writer) = Temp::open();
    let _lock = writer.lock(&dir).unwrap();
    let (mut budget, mut seq) = (SegmentBudget::default(), 0);
    append_line(&mut writer, &dir, &mut budget, &mut seq, FAILURE);
    for _ in 0..SEGMENTS + 1 {
        // Close the segment without writing fifteen megabytes.
        writer.logical[0] = SEGMENT_LIMIT;
        append_line(
            &mut writer,
            &dir,
            &mut budget,
            &mut seq,
            "sophia_count schema=1",
        );
    }
    writer.flush(&dir).unwrap();
    for index in 0..SEGMENTS {
        let bytes = dir.read_bytes(&segment_name(index), SEGMENT_LIMIT).unwrap();
        let text = String::from_utf8(decode_segment(&bytes).unwrap()).unwrap();
        assert!(!text.contains("catalog_failed"), "{text}");
    }
    let notable = dir
        .read(super::super::NOTABLE, super::super::METADATA_LIMIT)
        .unwrap();
    assert_eq!(notable, format!("1\t1\t2\t{FAILURE}\n"));
}

#[test]
fn a_full_notable_file_says_so_once_and_costs_no_ordinary_record() {
    let limit = super::super::METADATA_LIMIT;
    let (_temp, dir, mut writer) = Temp::open();
    let _lock = writer.lock(&dir).unwrap();
    let (mut budget, mut seq) = (SegmentBudget::default(), 0);
    let row = format!(
        "sophia_shell_component schema=1 status=start_failed pad={}",
        "0".repeat(3000)
    );
    let rows = limit / 3000 + 20;
    for _ in 0..rows {
        append_line(&mut writer, &dir, &mut budget, &mut seq, &row);
    }
    writer.flush(&dir).unwrap();
    assert!(!writer.failed);
    assert_eq!((seq, budget.total_suppressed()), (rows, 0));
    let notable = dir.read(super::super::NOTABLE, limit).unwrap();
    assert!(notable.len() as u64 <= limit);
    assert_eq!(notable.matches("status=full").count(), 1);
    let last = notable.lines().last().unwrap();
    assert!(
        last.ends_with("\t1\t2\tsophia_session_notable schema=1 status=full"),
        "{last}"
    );
    let bytes = dir.read_bytes("events.0.v1", SEGMENT_LIMIT).unwrap();
    let kept = decode_segment(&bytes).unwrap();
    assert_eq!(kept.iter().filter(|b| **b == b'\n').count() as u64, rows);
}

#[test]
fn only_sparse_failures_and_launches_are_notable() {
    for line in [
        "sophia_shell_component schema=1 status=catalog_failed slot=1",
        "sophia_shell_component schema=1 status=memory_limit_hits slot=0 connection_epoch=1 memory_max_events=194",
        "sophia_shell_component schema=1 status=process_exited slot=1",
        "sophia_shell_component schema=1 status=negotiated slot=1",
        "sophia_native_launcher schema=1 status=open_requested output=1",
        "sophia_catalog_launch schema=1 status=process_started",
    ] {
        assert!(super::super::notable_record(line), "{line}");
    }
    for line in [
        "sophia_shell_component schema=1 status=candidate_stale slot=0",
        "sophia_shell_component schema=1 status=panel_feedback slot=0",
        "sophia_shell_component schema=1 status=poll_failed",
        "sophia_shell_component schema=1 status=image_drain_failed slot=0",
        "sophia_shell_component schema=1 slot=1",
        "sophia_shell_component_catalog schema=1 status=built",
        "sophia_owner_wait schema=1 status=catalog_failed",
    ] {
        assert!(!super::super::notable_record(line), "{line}");
    }
}

#[cfg(feature = "experimental-panel-transfer")]
#[test]
fn panel_record_survives_in_events_and_notable_without_stderr() {
    let (_temp, dir, mut writer) = Temp::open();
    let _lock = writer.lock(&dir).unwrap();
    let (mut budget, mut seq) = (SegmentBudget::default(), 0);
    let lines = [
        "sophia_panel_trial schema=1 status=start transport=session_owned slot=0 connection_epoch=1 content_grant_epoch=2",
        "sophia_panel_storage schema=1 status=locked epoch=1 images=2 extent=184320 required=589824 queue=212992 charged=589824",
        "sophia_panel_trial schema=1 status=cause slot=0 stage=Trial cause=outputs_changed next=Rollback connection_epoch=1",
        "sophia_panel_trial schema=1 status=rollback transport=ordinary slot=0 connection_epoch=3 content_grant_epoch=4",
    ];
    for line in lines {
        let reduced = super::super::reduced_record(line).unwrap();
        append_line(&mut writer, &dir, &mut budget, &mut seq, &reduced);
    }
    writer.flush(&dir).unwrap();
    let events = String::from_utf8(
        decode_segment(&dir.read_bytes("events.0.v1", SEGMENT_LIMIT).unwrap()).unwrap(),
    )
    .unwrap();
    let notable = dir
        .read(super::super::NOTABLE, super::super::METADATA_LIMIT)
        .unwrap();
    for actual in [events, notable] {
        let bodies: Vec<_> = actual
            .lines()
            .map(|l| l.splitn(4, '\t').nth(3).unwrap())
            .collect();
        assert_eq!(bodies, lines);
    }
}
