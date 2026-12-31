//! The session's trusted Bubblewrap choice (t301): parsed once from the
//! session's own arguments and carried into every protection domain it
//! starts. A stand-in Bubblewrap that reports an old version proves which
//! executable a launch actually ran, without starting any role.
use super::session_config_tests::isolated_session_config;
use super::*;
use std::path::{Path, PathBuf};

use super::lock_provider_factotum as factotum;

struct StandIn {
    directory: PathBuf,
}

impl StandIn {
    fn new(label: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "sophia-bubblewrap-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let script = directory.join("bwrap");
        std::fs::write(&script, "#!/bin/sh\necho 'bubblewrap 0.0.1'\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { directory }
    }

    fn path(&self) -> PathBuf {
        self.directory.join("bwrap")
    }

    /// The refusal only the stand-in can cause.
    fn ran(&self, error: &dyn std::fmt::Display) -> bool {
        error.to_string().contains("bubblewrap 0.0.1")
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn the_session_bubblewrap_is_the_default_or_an_explicit_executable() {
    let config = isolated_session_config(&[]).unwrap();
    assert_eq!(
        config.bubblewrap,
        Path::new(sophia_runtime::DEFAULT_BUBBLEWRAP_PATH)
    );
    assert_eq!(
        config.service_launcher,
        service_provider::Launcher::Bubblewrap(config.bubblewrap)
    );
    let stand_in = StandIn::new("parse");
    let plain = stand_in.directory.join("plain");
    std::fs::write(&plain, b"").unwrap();
    std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
    for (path, refusal) in [
        (PathBuf::from("bwrap"), "requires an absolute path"),
        (stand_in.directory.join("missing"), "cannot inspect"),
        (stand_in.directory.clone(), "is not an executable file"),
        (plain, "is not an executable file"),
    ] {
        let error = isolated_session_config(&[format!("--bubblewrap={}", path.display())])
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains(refusal), "{}: {error}", path.display());
    }
    let config =
        isolated_session_config(&[format!("--bubblewrap={}", stand_in.path().display())]).unwrap();
    assert_eq!(config.bubblewrap, stand_in.path());
    assert_eq!(
        config.service_launcher,
        service_provider::Launcher::Bubblewrap(stand_in.path())
    );
}

#[test]
fn the_window_manager_domain_names_the_session_bubblewrap() {
    let stand_in = StandIn::new("wm");
    let config = isolated_session_config(&[
        "--wm-process=/usr/bin/true".to_owned(),
        "--wm-interface=sophia_wm_v1".to_owned(),
        format!("--bubblewrap={}", stand_in.path().display()),
    ])
    .unwrap();
    let spec = public_policy_launch_spec(
        &config,
        "/usr/bin/true",
        Path::new("/run/user/1000/sophia/policy/endpoint/wm.sock"),
        Path::new("/run/user/1000/sophia/policy/checkpoint/policy.checkpoint"),
        Path::new("/run/user/1000/sophia/policy/policy.profile.kdl"),
        false,
    )
    .unwrap();
    assert_eq!(
        spec.protection_domain.unwrap().bubblewrap_executable(),
        stand_in.path()
    );
}

#[test]
fn the_metadata_broker_and_lock_provider_launch_the_session_bubblewrap() {
    let stand_in = StandIn::new("roles");
    let config =
        isolated_session_config(&[format!("--bubblewrap={}", stand_in.path().display())]).unwrap();
    let error = LiveMetadataBroker::start_selected(&config, LiveMetadataBroker::start)
        .err()
        .unwrap();
    assert!(stand_in.ran(&error), "{error}");

    // The lock launch now finishes asynchronously. This marker is produced
    // only by its selected version probe, before any sandboxed peer starts.
    std::fs::write(
        stand_in.path(),
        "#!/bin/sh\necho lock-probe > \"$0.ran\"\necho 'bubblewrap 0.0.1'\n",
    )
    .unwrap();
    let mut auth = factotum::Fixture::new();

    let wake = sophia_wake::Wake::new().unwrap();
    let directory = stand_in.directory.join("lock");
    // The service starts at once; the process is launched later, by a poll.
    let mut provider = lock_provider::LockProvider::start(
        &sophia_config::LockProviderConfig {
            executable: PathBuf::from("/usr/bin/true"),
            config: None,
            gpu: sophia_config::ShellGpuMode::Denied,
        },
        &directory,
        lock_provider::Launcher::Bubblewrap(&stand_in.path()),
        None,
        crate::session_lock_object::session_lock_object(
            crate::session_lock::SessionLockPhase::Unlocked,
            None,
        ),
        crate::session_lock_object::session_lock_file_limits(None),
        Vec::new(),
        wake.notifier(),
        crate::launch_authentication::LaunchPolicy {
            principal: 1,
            namespace: 2,
            audience: 1,
            role: sophia_runtime::ProtectionDomainRole::LockProvider,
        },
        auth.coordinator.endpoint(),
    )
    .unwrap();
    let marker = stand_in.directory.join("bwrap.ran");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    // The shell creates the marker before echo writes it: wait for its line.
    while !std::fs::read_to_string(&marker).is_ok_and(|text| !text.is_empty()) {
        assert!(
            std::time::Instant::now() < deadline,
            "lock provider did not run Session's Bubblewrap"
        );
        auth.tick();
        provider.poll(std::time::Instant::now(), &mut auth.coordinator);
    }
    assert_eq!(std::fs::read_to_string(marker).unwrap(), "lock-probe\n");
}

/// Every production Bubblewrap domain in this crate names the session's
/// Bubblewrap. A new domain that forgets it would silently run the default.
/// The GPU content proof is a standalone proof command with no session, so it
/// keeps the default and is listed by name.
#[test]
fn every_session_protection_domain_names_the_session_bubblewrap() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    let mut pending = vec![source.clone()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    let mut constructions = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (offset, _) in text.match_indices("ProtectionDomainSpec::bubblewrap(") {
            let statement = &text[offset..];
            let statement = &statement[..statement.find(';').unwrap()];
            let relative = file.strip_prefix(&source).unwrap().display().to_string();
            constructions.push((relative, statement.contains(".bubblewrap_path(")));
        }
    }
    constructions.sort();
    assert_eq!(
        constructions,
        [
            ("live_session/assistant.rs".to_owned(), true),
            ("live_session/lock_provider.rs".to_owned(), true),
            ("live_session/metadata_broker.rs".to_owned(), true),
            (
                "live_session/metadata_shell/component_launch.rs".to_owned(),
                true
            ),
            (
                "live_session/metadata_shell/gpu_content_proof.rs".to_owned(),
                false
            ),
            ("live_session/remote_login/agent.rs".to_owned(), true),
            (
                "live_session/service_provider/transport.rs".to_owned(),
                true
            ),
            ("live_session/wm/public_policy.rs".to_owned(), true),
            (
                "live_session/wm/public_policy/output_service.rs".to_owned(),
                true
            ),
            ("namespace_launch/selection.rs".to_owned(), true),
        ]
    );
    // The broker reads the choice from the config. The service launcher holds
    // the parsed choice. Three other callers receive the path in run.rs.
    for (file, forwards) in [
        ("live_session/run.rs", 3),
        ("live_session/metadata_broker.rs", 1),
        ("live_session/component_lifecycle.rs", 1),
        ("live_session/lock_provider.rs", 1),
        ("live_session/wm/public_policy.rs", 1),
        ("live_session/wm/public_policy/output_service.rs", 1),
    ] {
        let text = std::fs::read_to_string(source.join(file)).unwrap();
        assert_eq!(
            text.matches("&config.bubblewrap").count(),
            forwards,
            "{file}"
        );
    }
    let run = std::fs::read_to_string(source.join("live_session/run.rs")).unwrap();
    assert_eq!(run.matches("&config.service_launcher").count(), 1);
}
