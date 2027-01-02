use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sophia_runtime::{TraceLevel, init_tracing_with_layer};
use sophia_session::diagnostics::{Capture, DIAGNOSTIC_RECORD_MAX_BYTES, Retention, Store};

#[path = "../src/scanout_diagnostics.rs"]
mod scanout_diagnostics;

const TEST_NAME: &str = "scanout_records_reach_capture_independently_of_console_logging";
const CHILD_MODE: &str = "SOPHIA_SCANOUT_DIAGNOSTICS_TEST_CHILD";
const CHILD_STORE: &str = "SOPHIA_SCANOUT_DIAGNOSTICS_TEST_STORE";
const EXPORTER_TARGET: &str = "sophia_scanout_evidence";
const ATOMIC_REJECTED: &str = "sophia_live_atomic_test schema=1 output=2 scene_generation=10 status=Rejected errno=22 request_scope=PageFlip nonblocking=true allow_modeset=false";
const ATOMIC_ACCEPTED: &str = "sophia_live_atomic_test schema=1 output=2 scene_generation=11 status=Submitted errno=none request_scope=PageFlip nonblocking=true allow_modeset=false";
const LAYOUT_TESTED: &str = "sophia_live_layout_probe schema=1 output=2 scene_generation=10 source_image=41 status=Tested original_status=Rejected alternative_status=Submitted original_errno=22 alternative_errno=none format=875713112 original_modifier=144115188757872388 alternative_modifier=0";
const SHELL_BINDING: &str = "sophia_shell_native_binding schema=1 connection_epoch=1 content_grant_epoch=2 output=3 candidate_generation=4 native_owner=5 native_frame=6 head=7 target_generation=8 heads=1";
const SHELL_COMPLETION: &str = "sophia_shell_native_completion schema=1 output=3 native_owner=5 native_frame=6 heads=1 monotonic_usec=12345 timestamp_source=kernel missing_kernel_timestamp=0";
const FORMATTER_MARKER: &str = "unrelated formatter output remains visible";
const PRESENT_TIMING: &str = "sophia_x_present_timing schema=1 request_transaction=7 execution_transaction=19 accepted_monotonic_usec=123 ready_monotonic_usec=456 clock=hardware";
const PRESENT_WRITTEN: &str = "sophia_x_present_delivery schema=1 client=2 transaction=0 sequence=7 window_token=11 subscription_token=12 pixmap_token=13 serial=4 kind=idle status=written";
const WORKER_SOFT_STALL: &str =
    "sophia_renderer_worker schema=3 status=soft_stall output=2 request=17 age_ms=104";
const WORKER_HARD_STALL: &str = "sophia_renderer_worker schema=3 status=hard_stall output=2 request=17 age_ms=1043 abandon_after_ms=10000";
const WORKER_RECOVERED: &str =
    "sophia_renderer_worker schema=3 status=stall_recovered output=2 request=17 age_ms=2210";
const WORKER_FAILED: &str =
    "sophia_renderer_worker schema=3 status=failed output=2 request=17 detail=PendingFrameMissing";
const WORKER_MISROUTED: &str =
    "sophia_renderer_worker schema=3 status=result_misrouted output=2 observed=3 request=17";
const PRESENT_DEFER: &str = "sophia_live_present_defer schema=1 status=output_busy defers=8 transaction=1650791 output=1 in_flight=true cleanup_pending=false pending_frame=true";
const NATIVE_STALL: &str = "sophia_native_stall schema=1 head=2 output=1 age_ms=501 retirements=551 ledger_pending=false completion_fence=Signaled completion_mode=OutFenceAuthoritative";
const RESOLUTION_REFUSED: &str = "sophia_live_output_resolution schema=1 phase=runtime status=refused reason=hardware transition=3 notice=4 attempt=2";
const ADJUSTMENT: &str =
    "sophia_live_output_adjustment schema=1 phase=startup reason=MirrorUnavailable head=2 output=1";

const PREPARE_IMPORT: &str = "sophia_live_scanout_prepare schema=1 status=refused output=2 head=2 stage=Import reason=BufferImportFailed errno=95";
const PREPARE_DONOR: &str = "sophia_live_scanout_prepare schema=1 status=refused output=2 head=2 stage=DonorFrame reason=DonorNotLinear";
const PREPARE_RENDERER: &str = "sophia_live_scanout_prepare schema=1 status=refused output=2 head=2 stage=Renderer reason=RendererExportFailed detail=GbmSurfaceUnavailable";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "sophia-scanout-diagnostics-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct MustNotFormat;

impl fmt::Debug for MustNotFormat {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        panic!("the diagnostic layer must not format private fields or unrelated events")
    }
}

fn child_command(mode: &str, filter: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", TEST_NAME, "--nocapture", "--test-threads=1"])
        .env(CHILD_MODE, mode)
        .env("RUST_LOG", filter);
    command
}

fn capture_child(path: &Path) {
    init_tracing_with_layer(TraceLevel::Info, scanout_diagnostics::layer()).unwrap();
    let store = Store::open(path, Retention::default()).unwrap();
    let record = store.begin("scanout-test", std::process::id(), "").unwrap();
    let capture = Capture::start(&record.path).unwrap();

    tracing::info!(target: EXPORTER_TARGET, "{}", ATOMIC_REJECTED);
    tracing::info!(target: EXPORTER_TARGET, private = ?MustNotFormat, "{}", ATOMIC_ACCEPTED);
    tracing::info!(
        target: EXPORTER_TARGET,
        "{} cookie=private-cookie title=private-title path=/private/account",
        LAYOUT_TESTED
    );

    tracing::info!(target: EXPORTER_TARGET, "{} payload=private", SHELL_BINDING);
    tracing::info!(target: EXPORTER_TARGET, "{}", SHELL_COMPLETION);

    // Rare worker and present-deferral evidence persists at warn and info even
    // though console logging is off. Fields outside a status's scope, private
    // fields and repeated keys are dropped from an admitted record.
    tracing::warn!(target: EXPORTER_TARGET, "{}", WORKER_SOFT_STALL);
    tracing::warn!(
        target: EXPORTER_TARGET,
        "{} detail=WorkerStalled path=/private/account",
        WORKER_HARD_STALL
    );
    tracing::warn!(target: EXPORTER_TARGET, "{}", WORKER_RECOVERED);
    tracing::warn!(target: EXPORTER_TARGET, "{} age_ms=5 title=private-title", WORKER_FAILED);
    tracing::warn!(target: EXPORTER_TARGET, "{} output=9", WORKER_MISROUTED);
    tracing::info!(target: EXPORTER_TARGET, "{}", PRESENT_DEFER);
    tracing::error!(target: EXPORTER_TARGET, "{} path=/private/account", NATIVE_STALL);
    // Output resolution keeps its bounded fields; connector, error and
    // profile text never cross, and an unknown status or reason is refused.
    tracing::warn!(
        target: EXPORTER_TARGET,
        "{} error=private connector=DP-1 profile=desktop",
        RESOLUTION_REFUSED
    );
    tracing::info!(target: EXPORTER_TARGET, "{} connector=HDMI-A-1", ADJUSTMENT);
    tracing::info!(
        target: EXPORTER_TARGET,
        "sophia_live_output_resolution schema=1 phase=runtime status=probing attempt=1"
    );
    tracing::info!(
        target: EXPORTER_TARGET,
        "sophia_live_output_adjustment schema=1 phase=runtime reason=mode head=1"
    );
    tracing::info!(target: "another_backend", "{}", RESOLUTION_REFUSED);
    // Why a screen got no picture: the step, the reason and the error number.
    tracing::warn!(target: EXPORTER_TARGET, "{} path=/private/account", PREPARE_IMPORT);
    tracing::warn!(target: EXPORTER_TARGET, "{}", PREPARE_DONOR);
    tracing::warn!(target: EXPORTER_TARGET, "{}", PREPARE_RENDERER);
    tracing::warn!(target: "another_backend", "{}", PREPARE_IMPORT);
    // An unknown reason or status drops the record. Bad values are left out,
    // and the stage is the reason's own.
    for malformed in [
        "sophia_live_scanout_prepare schema=1 status=refused output=2 head=2 stage=Import reason=/private/account errno=95",
        "sophia_live_scanout_prepare schema=1 status=refused output=2 head=2 stage=Import errno=95",
        "sophia_live_scanout_prepare schema=1 status=private reason=BufferImportFailed",
        "sophia_live_scanout_prepare_extra schema=1 status=refused reason=BufferImportFailed",
        "sophia_live_scanout_prepare schema=1 status=refused output=DVI-I-1 head=2 stage=private reason=InvalidBuffer detail=private errno=private",
    ] {
        tracing::warn!(target: EXPORTER_TARGET, "{}", malformed);
    }
    // A detail that is not exactly a compiler-owned variant name is dropped.
    tracing::warn!(
        target: EXPORTER_TARGET,
        "sophia_renderer_worker schema=3 status=failed output=2 request=18 detail=NotAVariant"
    );
    tracing::warn!(
        target: EXPORTER_TARGET,
        "sophia_renderer_worker schema=3 status=failed output=2 request=19 detail=Some(Exported)"
    );
    // Statuses outside the rare set, request chatter and other targets are
    // refused whole.
    tracing::warn!(
        target: EXPORTER_TARGET,
        "sophia_renderer_worker schema=3 status=startup_failed reason=image_import_devices error=private"
    );
    tracing::debug!(
        target: EXPORTER_TARGET,
        "sophia_renderer_worker schema=2 status=request_submitted request=20 requests=20"
    );
    tracing::debug!(
        "sophia_renderer_worker schema=2 status=request_received request=20 expected=20 age_ms=3"
    );
    tracing::warn!(target: "another_backend", "{}", WORKER_HARD_STALL);
    tracing::info!(target: "sophia_application_evidence", "{}", PRESENT_DEFER);
    tracing::info!(
        target: EXPORTER_TARGET,
        "sophia_live_present_defer schema=1 status=output_idle defers=1 transaction=1 output=1"
    );

    tracing::debug!(target: "sophia_application_evidence", "{} title=secret xid=123", PRESENT_WRITTEN);
    tracing::debug!(target: EXPORTER_TARGET, "{}", PRESENT_WRITTEN);
    tracing::debug!(target: "sophia_application_evidence", "{} title=secret xid=123", PRESENT_TIMING);
    tracing::debug!(target: EXPORTER_TARGET, "{}", PRESENT_TIMING);
    tracing::debug!(target: "sophia_application_evidence", "{}", SHELL_COMPLETION);
    tracing::info!(target: "another_backend", "{}", SHELL_COMPLETION);
    tracing::info!(target: EXPORTER_TARGET, "sophia_shell_native_completion_extra native_frame=6");

    // Both target identity and the complete record token are required.
    tracing::info!(target: "another_backend", "{}", ATOMIC_REJECTED);
    tracing::info!(
        target: EXPORTER_TARGET,
        "sophia_live_direct_scanout schema=1 status=exported scene_generation=20"
    );
    tracing::info!(
        target: EXPORTER_TARGET,
        "sophia_live_atomic_test_extra schema=1 status=Rejected errno=22"
    );
    tracing::info!(
        target: EXPORTER_TARGET,
        "sophia_live_layout_probe_extra schema=1 status=Tested"
    );
    tracing::info!(target: EXPORTER_TARGET, "prefix {}", LAYOUT_TESTED);
    tracing::info!(target: EXPORTER_TARGET, private = ?MustNotFormat);
    {
        let span = tracing::info_span!(
            target: EXPORTER_TARGET,
            "sophia_live_layout_probe",
            private = ?MustNotFormat
        );
        let _entered = span.enter();
    }
    tracing::debug!(target: "unrelated_debug_target", private = ?MustNotFormat);
    assert!(
        !tracing::enabled!(target: "unrelated_debug_target", tracing::Level::DEBUG),
        "the evidence layer must not enable unrelated debug callsites"
    );

    // The limit applies to the original message, before private fields shrink.
    let prefix =
        "sophia_live_atomic_test schema=1 scene_generation=12 status=Submitted errno=none payload=";
    let suffix = " output=2";
    let boundary = format!(
        "{prefix}{}{suffix}",
        "x".repeat(DIAGNOSTIC_RECORD_MAX_BYTES - prefix.len() - suffix.len())
    );
    assert_eq!(boundary.len(), DIAGNOSTIC_RECORD_MAX_BYTES);
    tracing::info!(target: EXPORTER_TARGET, "{}", boundary);

    let prefix =
        "sophia_live_atomic_test schema=1 scene_generation=13 status=Rejected errno=22 payload=";
    let oversized = format!(
        "{prefix}{}",
        "y".repeat(DIAGNOSTIC_RECORD_MAX_BYTES + 1 - prefix.len())
    );
    assert_eq!(oversized.len(), DIAGNOSTIC_RECORD_MAX_BYTES + 1);
    tracing::info!(target: EXPORTER_TARGET, "{}", oversized);

    let oversized_unicode = format!("{prefix}{}", "🦀".repeat(DIAGNOSTIC_RECORD_MAX_BYTES / 4));
    tracing::info!(target: EXPORTER_TARGET, "{}", oversized_unicode);

    drop(capture);
    wait_for_stopped_capture(&record.path);
}

fn wait_for_stopped_capture(path: &Path) {
    // Drop bounds recovery latency, not durable completion. Keep this child
    // alive until the worker publishes its actual synchronized health record.
    let started = Instant::now();
    loop {
        let health = fs::read_to_string(path.join("health"));
        if health
            .as_ref()
            .is_ok_and(|text| text.lines().any(|line| line == "recording=stopped"))
        {
            return;
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "capture did not stop before child exit: pid={} path={} elapsed={:?} last_health={health:?}",
            std::process::id(),
            path.display(),
            started.elapsed(),
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn scanout_records_reach_capture_independently_of_console_logging() {
    match std::env::var(CHILD_MODE).as_deref() {
        Ok("capture") => {
            capture_child(&PathBuf::from(std::env::var_os(CHILD_STORE).unwrap()));
            return;
        }
        Ok("discard") => {
            init_tracing_with_layer(TraceLevel::Info, scanout_diagnostics::layer()).unwrap();
            assert!(tracing::enabled!(target: "console_probe", tracing::Level::INFO));
            tracing::info!(target: "console_probe", field = ?MustNotFormat);
            return;
        }
        Ok(mode @ ("quiet" | "verbose")) => {
            let level = if mode == "verbose" {
                TraceLevel::Debug
            } else {
                TraceLevel::Info
            };
            init_tracing_with_layer(level, scanout_diagnostics::layer()).unwrap();
            tracing::debug!(target: "verbose_pointer_route", "route probe");
            tracing::debug!(target: "other", "other probe");
            return;
        }
        Ok("formatter") => {
            init_tracing_with_layer(TraceLevel::Info, scanout_diagnostics::layer()).unwrap();
            tracing::info!(target: "unrelated_formatter_target", "{}", FORMATTER_MARKER);
            return;
        }
        Err(std::env::VarError::NotPresent) => {}
        mode => panic!("unexpected subprocess mode: {mode:?}"),
    }

    for mode in ["quiet", "verbose"] {
        let output = child_command(mode, "debug").output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("other probe"), "{stdout}");
        assert_eq!(
            stdout.contains("route probe"),
            mode == "verbose",
            "{stdout}"
        );
    }

    let fixture = Fixture::new();
    let output = child_command("capture", "off")
        .env(CHILD_STORE, &fixture.0)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "capture subprocess failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let store = Store::open(&fixture.0, Retention::default()).unwrap();
    let record = store.select(Some("latest")).unwrap();
    let inspection = store.inspect(&record.id, None).unwrap();
    let records = inspection
        .events
        .iter()
        .map(|line| {
            line.split_once("sophia_")
                .map(|(_, record)| format!("sophia_{record}"))
                .unwrap_or_else(|| panic!("unexpected captured record: {line}"))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        records,
        [
            ATOMIC_REJECTED,
            ATOMIC_ACCEPTED,
            LAYOUT_TESTED,
            SHELL_BINDING,
            SHELL_COMPLETION,
            WORKER_SOFT_STALL,
            WORKER_HARD_STALL,
            WORKER_RECOVERED,
            WORKER_FAILED,
            WORKER_MISROUTED,
            PRESENT_DEFER,
            NATIVE_STALL,
            RESOLUTION_REFUSED,
            ADJUSTMENT,
            PREPARE_IMPORT,
            PREPARE_DONOR,
            PREPARE_RENDERER,
            "sophia_live_scanout_prepare schema=1 status=refused head=2 stage=Buffer reason=InvalidBuffer",
            "sophia_renderer_worker schema=3 status=failed output=2 request=18",
            "sophia_renderer_worker schema=3 status=failed output=2 request=19",
            PRESENT_WRITTEN,
            PRESENT_TIMING,
            "sophia_live_atomic_test schema=1 scene_generation=12 status=Submitted errno=none output=2",
        ],
        "only approved messages should persist, once each and without private fields"
    );
    assert!(inspection.health.contains("recording=stopped\n"));
    assert!(inspection.health.contains("storage_errors=0\n"));
    assert!(
        inspection.health.lines().any(|line| line == "discarded=2"),
        "both oversized events must contribute to drop accounting: {}",
        inspection.health
    );

    #[cfg(target_os = "linux")]
    {
        let discarded = child_command("discard", "info")
            .env("SOPHIA_SESSION_CONSOLE_DISCARDED", "1")
            .stdout(Stdio::null())
            .output()
            .unwrap();
        assert!(
            discarded.status.success(),
            "{}",
            String::from_utf8_lossy(&discarded.stderr)
        );
    }

    let output = child_command("formatter", "info")
        .env("SOPHIA_SESSION_CONSOLE_DISCARDED", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "formatter subprocess failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(FORMATTER_MARKER),
        "the diagnostic layer must not veto ordinary console output"
    );
}

#[cfg(all(feature = "native-session-base", target_os = "linux"))]
#[test]
fn typed_panel_and_text_capture_persist_the_same_fields() {
    use sophia_backend_live::NativePanelEvidence;

    const TEST: &str = "typed_panel_and_text_capture_persist_the_same_fields";
    if let Some(mode) = std::env::var_os(CHILD_MODE) {
        let direct = mode == "managed";
        init_tracing_with_layer(TraceLevel::Info, scanout_diagnostics::layer()).unwrap();
        let store = Store::open(
            &PathBuf::from(std::env::var_os(CHILD_STORE).unwrap()),
            Retention::default(),
        )
        .unwrap();
        let record = store.begin("panel-test", std::process::id(), "").unwrap();
        let capture = Capture::start(&record.path).unwrap();
        scanout_diagnostics::install_native_panel_capture().unwrap();
        let binding = NativePanelEvidence::Binding {
            connection_epoch: u64::MAX,
            content_grant_epoch: 0,
            output: 3,
            candidate_generation: 4,
            native_owner: 5,
            native_frame: 6,
            head: 7,
            target_generation: 8,
            heads: 2,
            mode_refresh_millihz: 59940,
        };
        let mut expected = Vec::new();
        let mut emit = |evidence: &NativePanelEvidence| {
            let line = evidence.to_string();
            assert_eq!(
                sophia_session::diagnostics::reduced_record(&line).as_ref(),
                Some(&line)
            );
            expected.push(line);
            let captured = evidence.captured();
            assert_eq!(captured, direct);
            if !captured {
                tracing::info!(target: EXPORTER_TARGET, "{evidence}");
            }
        };
        emit(&binding);
        for bits in 0..8 {
            emit(&NativePanelEvidence::Completion {
                output: 2,
                native_owner: 5,
                native_frame: 6,
                heads: 2,
                monotonic_usec: u64::MAX,
                kernel_timestamp: bits & 1 != 0,
                missing_kernel_timestamp: bits & 2 != 0,
                drm_timestamp_monotonic: bits & 4 != 0,
            });
        }
        tracing::subscriber::with_default(tracing_subscriber::registry(), || {
            assert!(!binding.captured(), "scoped subscriber owns this event");
        });
        drop(capture);
        wait_for_stopped_capture(&record.path);
        let journal = sophia_session::diagnostics::event_text(&record.path).unwrap();
        let messages: Vec<_> = journal
            .lines()
            .map(|line| line.splitn(4, '\t').nth(3).unwrap())
            .collect();
        assert_eq!(messages, expected);
        return;
    }
    for mode in ["managed", "visible"] {
        let fixture = Fixture::new();
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST, "--nocapture"])
            .env(CHILD_MODE, mode)
            .env(CHILD_STORE, &fixture.0)
            .env("SOPHIA_SESSION_CONSOLE_DISCARDED", "1")
            .env("RUST_LOG", "info")
            .stdout(if mode == "managed" {
                Stdio::null()
            } else {
                Stdio::piped()
            })
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        if mode == "visible" {
            let console = String::from_utf8(out.stdout).unwrap();
            assert_eq!(
                console
                    .matches("sophia_shell_native_binding schema=1")
                    .count(),
                1
            );
            assert_eq!(
                console
                    .matches("sophia_shell_native_completion schema=1")
                    .count(),
                8
            );
        }
    }
}
