use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[cfg(feature = "native-session-base")]
use sophia_session::diagnostics::{Capture, Retention, Store, capture_line, executable_digest};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let nonce = fs::read_to_string("/proc/sys/kernel/random/uuid").unwrap();
        let path = std::env::temp_dir().join(format!("sophia-session-events-{}", nonce.trim()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        private_file(&path.join("lock"), &[]);
        Self(path)
    }

    fn events(&self, run: &Path) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sophia"))
            .args(["session", "events", "--directory"])
            .arg(run)
            .env("XDG_STATE_HOME", &self.0)
            .env_remove("SOPHIA_DIAGNOSTIC_DIR")
            .env_remove("SOPHIA_DIAGNOSTIC_SESSION")
            .output()
            .unwrap()
    }

    fn export(&self, run: &Path) -> String {
        let result = self.events(run);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    }

    fn refused(&self, run: &Path) {
        let result = self.events(run);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty(), "partial incident export");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn private_file(path: &Path, contents: &[u8]) {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap()
        .write_all(contents)
        .unwrap();
}

#[test]
fn legacy_export_reads_oldest_first_and_rejects_unsafe_segments_before_output() {
    let f = Fixture::new();
    let first = b"5\t1001\t1\tsophia_live_seat schema=1 status=active\n";
    let last = b"6\t1002\t2\tsophia_live_seat schema=1 status=released\n";
    private_file(&f.0.join("events.1.log"), first);
    let active = f.0.join("events.0.log");
    private_file(&active, last);
    assert_eq!(
        f.export(&f.0).as_bytes(),
        [first.as_slice(), last.as_slice()].concat()
    );

    let through_link = f.0.join("through-link");
    symlink(f.0.parent().unwrap(), &through_link).unwrap();
    f.refused(&through_link.join(f.0.file_name().unwrap()));
    f.refused(&f.0.join("..").join(f.0.file_name().unwrap()));
    let missing = f.0.join("missing");
    f.refused(&missing);
    assert!(!missing.exists());

    let real = f.0.join("elsewhere");
    fs::rename(&active, &real).unwrap();
    symlink(&real, &active).unwrap();
    f.refused(&f.0);
    fs::remove_file(&active).unwrap();
    fs::hard_link(&real, &active).unwrap();
    f.refused(&f.0);
    fs::remove_file(&real).unwrap();
    fs::set_permissions(&active, fs::Permissions::from_mode(0o644)).unwrap();
    f.refused(&f.0);
    f.refused(Path::new("."));
}

#[cfg(feature = "native-session-base")]
#[test]
fn managed_capture_exports_inspects_and_preserves_the_same_canonical_rows() {
    let f = Fixture::new();
    let store = Store::open(&f.0.join("sophia"), Retention::default()).unwrap();
    let run = store.begin("journal", std::process::id(), "").unwrap();
    let capture = Capture::start(&run.path).unwrap();
    let normal = "sophia_live_resource_sample schema=1 rss_kib=123";
    assert!(capture_line(&format!("{normal} private_value=secret")));
    let mut expected = vec![normal.to_owned()];
    #[cfg(feature = "native-session-base")]
    {
        use sophia_backend_live::NativePanelEvidence;
        use sophia_session::diagnostics::capture_native_panel;
        let record = NativePanelEvidence::Completion {
            output: 3,
            native_owner: 7,
            native_frame: u64::MAX,
            heads: 2,
            monotonic_usec: 11,
            kernel_timestamp: true,
            missing_kernel_timestamp: false,
            drm_timestamp_monotonic: true,
        };
        assert!(capture_native_panel(&record));
        expected.push(record.to_string());
    }
    let last = "sophia_live_resource_sample schema=1 rss_kib=456";
    assert!(capture_line(last));
    expected.push(last.to_owned());
    drop(capture);
    let marker = store.mark(Some(&run.id), "last visible frame").unwrap();
    store.finish(&run.id, Some(0)).unwrap();

    assert_eq!(
        fs::read(run.path.join("events-format")).unwrap(),
        b"sophia-events-v1\n"
    );
    let exported = f.export(&run.path);
    let rows: Vec<_> = exported.lines().collect();
    assert_eq!(rows.len(), expected.len());
    for (i, (row, expected)) in rows.iter().zip(&expected).enumerate() {
        let fields: Vec<_> = row.splitn(4, '\t').collect();
        assert_eq!(fields[0].parse::<usize>().unwrap(), i + 1);
        assert!(fields[1].parse::<u64>().unwrap() > 0);
        fields[2].parse::<u64>().unwrap();
        assert_eq!(fields[3], expected);
    }
    let inspected = store.inspect(&run.id, Some(&marker.id)).unwrap();
    assert_eq!(inspected.events, rows);
    assert!(inspected.markers.contains("last visible frame"));
    let kept = store.keep(&run.id).unwrap();
    assert_eq!(
        fs::read(kept.join("events.0.log")).unwrap(),
        exported.as_bytes()
    );
    assert_eq!(f.export(&kept), exported);
    assert!(!kept.join("events.0.v1").exists());
    assert!(!kept.join("events-format").exists());
    let hash = executable_digest(&kept.join("events.0.log")).unwrap();
    assert!(
        fs::read_to_string(kept.join("SHA256SUMS"))
            .unwrap()
            .lines()
            .any(|line| line == format!("{hash}  events.0.log"))
    );

    let segment = run.path.join("events.0.v1");
    let valid = fs::read(&segment).unwrap();
    // A cleanly stopped capture attests its final sequence even when the
    // missing final record leaves a well-formed sequence prefix on disk.
    let final_payload = last.as_bytes();
    assert!(valid.ends_with(final_payload));
    let start = valid[..valid.len() - final_payload.len()]
        .windows(3)
        .rposition(|bytes| bytes == [0x10, final_payload.len() as u8, rows.len() as u8])
        .unwrap();
    fs::write(&segment, &valid[..start]).unwrap();
    f.refused(&run.path);
    assert!(store.inspect(&run.id, None).is_err());
    assert!(store.keep(&run.id).is_err());
    fs::write(&segment, &valid).unwrap();

    let file = OpenOptions::new().write(true).open(&segment).unwrap();
    file.set_len(file.metadata().unwrap().len() - 1).unwrap();
    drop(file);
    f.refused(&run.path);
    assert!(store.inspect(&run.id, None).is_err());
    assert!(store.keep(&run.id).is_err());

    // An interrupted run can recover its complete prefix for incident review.
    // It cannot present that prefix as a complete export or a clean snapshot.
    let mut owner = Command::new("sleep").arg("30").spawn().unwrap();
    let orphan = store.begin("orphan", owner.id(), "").unwrap();
    let mark = store.mark(Some(&orphan.id), "stalled").unwrap();
    fs::copy(
        run.path.join("events-format"),
        orphan.path.join("events-format"),
    )
    .unwrap();
    fs::copy(&segment, orphan.path.join("events.0.v1")).unwrap();
    owner.kill().unwrap();
    owner.wait().unwrap();
    f.refused(&orphan.path);
    let recovered = store.inspect(&orphan.id, Some(&mark.id)).unwrap();
    assert!(recovered.event_tail_incomplete);
    assert_eq!(recovered.events, rows[..rows.len() - 1]);
    let preserved = store.keep(&orphan.id).unwrap();
    let snapshot = fs::read_to_string(preserved.join("snapshot")).unwrap();
    assert!(snapshot.contains("complete=false"));
    assert!(snapshot.contains("event_tail_incomplete=true"));
    assert_eq!(
        f.export(&preserved).lines().collect::<Vec<_>>(),
        &rows[..rows.len() - 1]
    );

    fs::rename(
        orphan.path.join("events.0.v1"),
        orphan.path.join("events.1.v1"),
    )
    .unwrap();
    f.refused(&orphan.path);
    assert!(store.inspect(&orphan.id, None).is_err());
    assert!(store.keep(&orphan.id).is_err());

    // A final unknown tag is structural corruption even on an interrupted run.
    fs::remove_file(orphan.path.join("events.1.v1")).unwrap();
    let active = orphan.path.join("events.0.v1");
    private_file(&active, &valid);
    OpenOptions::new()
        .append(true)
        .open(&active)
        .unwrap()
        .write_all(&[0xff])
        .unwrap();
    f.refused(&orphan.path);
    assert!(store.inspect(&orphan.id, None).is_err());
    assert!(store.keep(&orphan.id).is_err());
}

#[test]
fn unsupported_or_linked_format_never_falls_back_to_legacy_bytes() {
    let f = Fixture::new();
    private_file(&f.0.join("events.0.log"), b"1\t1\t1\tsophia_test count=1\n");
    let marker = f.0.join("events-format");
    private_file(&marker, b"unrecognized\n");
    f.refused(&f.0);
    let target = f.0.join("marker-target");
    fs::rename(&marker, &target).unwrap();
    symlink(&target, &marker).unwrap();
    f.refused(&f.0);
    fs::remove_file(&marker).unwrap();
    fs::hard_link(&target, &marker).unwrap();
    f.refused(&f.0);
}

#[cfg(feature = "native-session-base")]
#[test]
fn fresh_native_capture_rotates_at_the_materialized_byte_limit() {
    const CHILD: &str = "SOPHIA_TEST_ROTATE_FRESH_JOURNAL";
    // Capture is process-wide. Give the rotation workload its own writer lifetime.
    if std::env::var_os(CHILD).is_none() {
        let result = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "fresh_native_capture_rotates_at_the_materialized_byte_limit",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    }
    use std::time::{Duration, Instant};
    const LIMIT: u64 = 15 * 1024 * 1024;
    let f = Fixture::new();
    let store = Store::open(&f.0.join("sophia"), Retention::default()).unwrap();
    let run = store.begin("rotation", std::process::id(), "").unwrap();
    let capture = Capture::start(&run.path).unwrap();
    // Vary eight admitted record names so the quarter-segment share never
    // suppresses the input. These are ordinary reduced numeric fields.
    let long = " count=18446744073709551615".repeat(148);
    let records: Vec<_> = (0..8)
        .map(|i| format!("sophia_rotation_{i}{long}"))
        .collect();
    for line in &records {
        assert_eq!(
            sophia_session::diagnostics::reduced_record(line).as_ref(),
            Some(line)
        );
    }
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut offered = 0;
    while !run.path.join("events.1.v1").exists() {
        for _ in 0..64 {
            assert!(capture_line(&records[offered % records.len()]));
            offered += 1;
        }
        assert!(
            Instant::now() < deadline,
            "fresh journal did not rotate after {offered} offers"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(capture);
    let deadline = Instant::now() + Duration::from_secs(10);
    let health = loop {
        let text = fs::read_to_string(run.path.join("health")).unwrap();
        if text.contains("recording=stopped") {
            break text;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(health.contains("suppressed=0\n"));
    assert!(health.contains("storage_errors=0\n"));
    let discarded = health
        .lines()
        .find_map(|l| l.strip_prefix("discarded="))
        .unwrap()
        .parse::<usize>()
        .unwrap();
    store.finish(&run.id, Some(0)).unwrap();
    let kept = store.keep(&run.id).unwrap();
    let first = fs::read_to_string(kept.join("events.1.log")).unwrap();
    let last = fs::read_to_string(kept.join("events.0.log")).unwrap();
    assert!(first.len() as u64 <= LIMIT);
    assert!((first.len() + last.lines().next().unwrap().len() + 1) as u64 > LIMIT);
    let complete = f.export(&run.path);
    assert_eq!(complete, first + &last);
    let mut last_seq = 0;
    for row in complete.lines() {
        let (n, _) = row.split_once('\t').unwrap();
        assert_eq!(n.parse::<usize>().unwrap(), last_seq + 1);
        last_seq += 1;
    }
    assert_eq!(last_seq + discarded, offered);
}

#[test]
fn reader_accepts_a_v1_archive_without_a_native_writer() {
    let f = Fixture::new();
    private_file(&f.0.join("events-format"), b"sophia-events-v1\n");
    let line = b"sophia_live_seat schema=1 status=active";
    let frame = [&[0x10, line.len() as u8, 3, 123, 99][..], line.as_slice()].concat();
    private_file(&f.0.join("events.0.v1"), &frame);
    assert_eq!(
        f.export(&f.0).as_bytes(),
        [&b"3\t123\t99\t"[..], line, b"\n"].concat()
    );
    fs::rename(f.0.join("events.0.v1"), f.0.join("events.1.v1")).unwrap();
    f.refused(&f.0);
    fs::rename(f.0.join("events.1.v1"), f.0.join("events.0.v1")).unwrap();

    let archived = [0x10, line.len() as u8, 1, 121, 97];
    let archived = [archived.as_slice(), line.as_slice()].concat();
    private_file(&f.0.join("events.2.v1"), &archived);
    f.refused(&f.0);
    fs::remove_file(f.0.join("events.2.v1")).unwrap();
    private_file(&f.0.join("events.1.log"), b"1\t1\t1\tsophia_test count=1\n");
    f.refused(&f.0);
}
