use super::*;

/// A replacement's supervised PID can name two executable images in sequence.
/// Hold the first until the restart has installed its worker, then let the
/// second negotiate. Capture has one sink per process.
#[test]
fn a_replacement_records_the_program_that_negotiated() {
    use crate::diagnostics::{Capture, Retention, Store};
    use sha2::{Digest, Sha256};
    use sophia_runtime::{ProcessLaunchSpec, SupervisorCommand};
    use std::{fs, process::Command, thread};

    const CHILD: &str = "SOPHIA_TEST_REPLACEMENT_IDENTITY";
    if std::env::var_os(CHILD).is_none() {
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", thread::current().name().unwrap(), "--nocapture"])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let mut fixture = ReloadFixture::new();
    let root = &fixture.source.directory;
    let store = Store::open(&root.join("diagnostics"), Retention::default()).unwrap();
    let record = store.begin("test", std::process::id(), "").unwrap();
    let _capture = Capture::start(&record.path).unwrap();
    let gate = root.join("launch");
    let image = fs::canonicalize("/bin/sleep").unwrap();
    let expected = format!("{:x}", Sha256::digest(fs::read(&image).unwrap()));
    let wm = &mut fixture.wm;
    let process = SupervisedProcessKind::WindowManager;
    let spec = ProcessLaunchSpec::new("/bin/sh")
        .arg("-c")
        .arg(r#"while [ ! -e "$1" ]; do /bin/sleep 0.01; done; exec /bin/sleep 20"#)
        .arg("launcher")
        .arg(&gate);
    wm.supervisor = ProcessSupervisor::new(process, spec);
    wm.supervisor
        .apply(SupervisorCommand::StartProcess {
            process,
            delay: Duration::ZERO,
        })
        .unwrap();
    let pid = wm.supervisor.peer_id().unwrap();
    let mut public = wm.public.take().unwrap();
    let _ = public.reducer.disconnect(public.connection_epoch);
    let (worker, _commands, events) = policy_transport_worker::worker_capture::capturing_worker();
    let output = sophia_engine::HeadlessOutput::deterministic();
    let mut layout = PersistentLiveLayout::default();
    wm.finish_public_restart(public, worker, 2, &mut layout, output)
        .unwrap();
    fs::write(gate, b"").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while fs::read_link(format!("/proc/{pid}/exe")).as_deref().ok() != Some(image.as_path()) {
        assert!(Instant::now() < deadline, "launcher never changed image");
        thread::sleep(Duration::from_millis(10));
    }
    events.try_send(PolicyTransportEvent::Negotiated).unwrap();
    wm.poll_public_request(&mut layout, output, false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let log = fs::read_to_string(record.path.join("identity.log")).unwrap_or_default();
        if let Some(line) = log
            .lines()
            .find(|line| line.contains("role=wm epoch=2 ") && line.ends_with("status=complete"))
        {
            assert!(line.contains(&format!("digest={expected} ")), "{line}");
            break;
        }
        assert!(Instant::now() < deadline, "missing replacement identity");
        thread::sleep(Duration::from_millis(10));
    }
    wm.supervisor.terminate().unwrap();
}
