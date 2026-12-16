use crate::diagnostics::{Capture, Retention, Store, reduced_record};
use crate::output::content_frame::{ContentFrame, Phase, emit};
use crate::{SessionOutput, install_session_output};
use sophia_protocol::ContentGrant;
use sophia_runtime::ContentMemoryUsage;
use std::{fs, path::PathBuf, process::Command, sync::Mutex};

const MODE: &str = "SOPHIA_TEST_CONTENT_FRAME_OUTPUT";
const PREPARED: &str = "sophia_live_shell_content schema=1 status=prepared output=2 candidate_generation=18446744073709551615 staging_bytes=0 resident_bytes=17 retiring_bytes=29 backing_bytes=18446744073709551615";
const PRESENTED: &str = "sophia_live_shell_content schema=1 status=presented output=2 candidate_generation=18446744073709551615 presentation_epoch=18446744073709551615 staging_bytes=0 resident_bytes=17 retiring_bytes=29 backing_bytes=18446744073709551615 connection_epoch=0 content_grant_epoch=18446744073709551615";
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn emit_pair() {
    for phase in [
        Phase::Prepared,
        Phase::Presented {
            epoch: u64::MAX,
            grant: ContentGrant {
                connection_epoch: 0,
                content_grant_epoch: u64::MAX,
            },
        },
    ] {
        emit(|| ContentFrame {
            output: 2,
            generation: u64::MAX,
            usage: ContentMemoryUsage {
                staging: 0,
                resident: 17,
                retiring: 29,
                reserved_resident: 999,
                backing: u64::MAX,
            },
            phase,
        });
    }
}

#[test]
fn content_frame_records_follow_the_installed_output_owner() {
    let Some(mode) = std::env::var_os(MODE) else {
        let name = std::thread::current().name().unwrap().to_owned();
        for mode in ["capture", "callback", "off"] {
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name, "--nocapture"])
                .env(MODE, mode)
                .status()
                .unwrap();
            assert!(status.success(), "{mode}");
        }
        return;
    };
    if mode == "off" {
        install_session_output(
            SessionOutput::new(|_| panic!(), |_| panic!()).with_content_frame_capture(),
        )
        .unwrap();
        sophia_backend_live::NativePanelEvidence::disable().unwrap();
        emit(|| panic!("off mode must skip content memory snapshots"));
        return;
    }
    let direct = mode == "capture";
    let output = SessionOutput::new(|s| LINES.lock().unwrap().push(s.to_owned()), |_| panic!());
    install_session_output(if direct {
        output.with_content_frame_capture()
    } else {
        output
    })
    .unwrap();
    for line in [PREPARED, PRESENTED] {
        assert_eq!(reduced_record(line).as_deref(), Some(line));
    }
    emit_pair();
    assert_eq!(
        std::mem::take(&mut *LINES.lock().unwrap()),
        [PREPARED, PRESENTED]
    );
    let parent: PathBuf =
        std::env::temp_dir().join(format!("content-frame-output-{}", std::process::id()));
    let store = Store::open(&parent, Retention::default()).unwrap();
    let record = store.begin("test", std::process::id(), "").unwrap();
    let capture = Capture::start(&record.path).unwrap();
    emit_pair();
    drop(capture);
    let lines = std::mem::take(&mut *LINES.lock().unwrap());
    if direct {
        assert!(lines.is_empty());
        let journal = crate::diagnostics::event_text(&record.path).unwrap();
        let rows: Vec<_> = journal
            .lines()
            .map(|s| s.splitn(4, '\t').nth(3).unwrap())
            .collect();
        assert_eq!(rows, [PREPARED, PRESENTED]);
    } else {
        assert_eq!(lines, [PREPARED, PRESENTED]);
        assert!(!record.path.join("events.0.log").exists());
        assert!(
            crate::diagnostics::event_text(&record.path)
                .unwrap()
                .is_empty()
        );
    }
    fs::remove_dir_all(parent).unwrap();
}
