//! Supplied file decision and output, no launch authority or GPU.
use super::*;
use sophia_protocol::ContentGrant;

const POLICY: ShellContentAdmissionPolicy = ShellContentAdmissionPolicy::Granted {
    discrete_input: true,
};

fn bar() -> ShellComponentConfig {
    ShellComponentConfig {
        id: "bar".into(),
        role: ShellComponentRole::Bar,
        transport: Default::default(),
        executable: "/opt/release/bar".into(),
        config: None,
        gpu: ShellGpuMode::Direct,
        reservation: None,
    }
}

fn release() -> Option<Release> {
    Some(Release {
        login_owner: |_| None,
        file: "bar-sheet",
        digest: [0x42; 32],
    })
}

fn selected() -> Startup {
    let mut s = Startup::select(&[bar()], POLICY, release(), |path, digest| {
        assert_eq!(path, Path::new("/opt/release/bar-sheet"));
        assert_eq!(digest, [0x42; 32]);
        true
    });
    assert!(s.candidate.is_some());
    s.output = Some(HeadlessOutput::deterministic());
    s.lean = true;
    s
}

#[test]
fn no_production_release_and_no_substitution_of_the_recovery_program() {
    assert!(Startup::configured(&[bar()], POLICY).candidate.is_none());
    for name in ["", "/bin/tool", "../other", "nested/bar", ".", "..", "bar"] {
        let mut review = release().unwrap();
        review.file = name;
        assert!(
            Startup::select(&[bar()], POLICY, Some(review), |_, _| panic!())
                .candidate
                .is_none()
        );
    }
    let profile = bar();
    assert!(
        Startup::select(std::slice::from_ref(&profile), POLICY, release(), |_, _| {
            false
        })
        .candidate
        .is_none()
    );
    assert_eq!(profile.executable, Path::new("/opt/release/bar"));
}

#[test]
fn requires_one_direct_bar_with_discrete_input() {
    let refused = |roles: &[ShellComponentConfig], policy| {
        assert!(
            Startup::select(roles, policy, release(), |_, _| panic!())
                .candidate
                .is_none()
        );
    };
    refused(&[], POLICY);
    refused(&[bar(), bar()], POLICY);
    refused(
        &[ShellComponentConfig {
            gpu: ShellGpuMode::Denied,
            ..bar()
        }],
        POLICY,
    );
    refused(&[bar()], ShellContentAdmissionPolicy::Denied);
    refused(
        &[bar()],
        ShellContentAdmissionPolicy::Granted {
            discrete_input: false,
        },
    );
}

#[test]
fn refusal_before_launch_leaves_only_ordinary_scheduling() {
    for skip in [true, false] {
        let mut s = selected();
        let claimed = AtomicBool::new(false);
        if skip {
            s.lean = false;
        } else {
            s.output = None;
        }
        assert!(s.claim(0, &claimed).is_none());
        s.lean = true;
        s.output = Some(HeadlessOutput::deterministic());
        assert!(s.claim(0, &claimed).is_none());
        assert!(!claimed.load(Ordering::Acquire));
    }
}

#[test]
fn one_attempt_even_on_failure_and_owner_replacement() {
    let claimed = AtomicBool::new(false);
    let mut s = selected();
    assert!(s.claim(1, &claimed).is_none());
    let (file, output) = s.claim(0, &claimed).unwrap();
    assert!(claimed.load(Ordering::Acquire));
    assert_eq!(file, Path::new("/opt/release/bar-sheet"));
    s.started(0, output, None);
    assert!(s.claim(0, &claimed).is_none());
    assert!(selected().claim(0, &claimed).is_none());
}

#[test]
fn no_join_without_a_matching_scheduled_output_and_connection() {
    let mut s = selected();
    let key = ComponentConnectionKey {
        slot: 0,
        grant: ContentGrant {
            connection_epoch: 1,
            content_grant_epoch: 4,
        },
    };
    let (_, out) = s.claim(0, &AtomicBool::new(false)).unwrap();
    assert!(s.check_output(key, out).is_err());
    s.started(0, out, Some(key));
    s.check_output(key, out).unwrap();
    let mut stale = key;
    stale.grant.content_grant_epoch += 1;
    assert!(s.check_output(stale, out).is_err());
    for n in 0..3 {
        let mut changed = out;
        match n {
            0 => changed.scale += 1,
            1 => changed.size.width += 1,
            _ => changed.id = sophia_protocol::OutputId::from_raw(out.id.raw() + 1),
        }
        assert!(s.check_output(key, changed).is_err());
    }
}

#[cfg(feature = "experimental-native-frame-readback")]
#[test]
fn scheduler_spends_unauthenticated_sheet_before_reserving_and_retries_ordinary() {
    use std::{fs, time::Instant};

    let root = std::env::temp_dir().join(format!("sheet-schedule-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let config = root.join("config");
    fs::write(&config, []).unwrap();
    let roles = [
        ShellComponentConfig {
            config: Some(config.clone()),
            ..bar()
        },
        ShellComponentConfig {
            id: "menu".into(),
            role: ShellComponentRole::ApplicationLauncher,
            executable: root.join("missing-menu"),
            gpu: ShellGpuMode::Denied,
            config: Some(config.clone()),
            ..bar()
        },
    ];
    let device = LiveRenderDeviceIdentitySnapshot {
        node: root.join("renderD128"),
        device: 1,
        inode: 2,
        device_number: 3,
        physical_device: root.join("gpu"),
    };
    let mut owner = ShellComponentSession::prepare(
        &roles,
        28,
        Some(device),
        &root,
        POLICY,
        &root.join("missing-bwrap"),
    )
    .unwrap();
    // Canonicalization at prepare must fail before either ordinary launch.
    fs::remove_file(&config).unwrap();
    let missing = config.canonicalize().unwrap_err();
    owner.sheet_start = Startup::select(&roles, POLICY, release(), |_, _| true);
    owner.enable_frame_transactions(false, true).unwrap();
    let outputs = [HeadlessOutput::deterministic()];
    owner.sheet_start_outputs(&outputs);
    owner.set_presentation_available(true).unwrap();
    let now = Instant::now();
    let bar_only = |role| role == ShellComponentRole::Bar;
    #[cfg(feature = "experimental-shell-capture")]
    let now = {
        assert!(owner.start_next(now, bar_only).unwrap().is_none());
        now + std::time::Duration::from_secs(2)
    };
    let error = owner.start_next(now, bar_only).unwrap_err();
    assert_eq!(
        error.to_string(),
        "panel sheet requires fresh authentication"
    );
    assert!(CLAIMED.load(Ordering::Acquire));
    assert!(owner.sheet_start.candidate.is_none());
    assert!(owner.sheet_start.started.is_none());
    assert!(owner.processes.attempt(0).is_none());
    assert!(owner.collect().quiescent());
    assert_eq!(owner.failures[..2], [1, 0]);
    let retry = owner.retry_at[0].unwrap();

    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    for (at, slot, epoch) in [(now, 1, 1), (retry, 0, 2)] {
        let socket = root.join(&roles[slot].id).join("shell.sock");
        assert_eq!(owner.connections().socket_path(slot).unwrap(), socket);
        let error = owner.start_next(at, |_| true).unwrap_err();
        assert_eq!(error.to_string(), format!("{missing}; cleanup=None"));
        assert_eq!(owner.last_start_slot, Some(slot));
        let key = owner.processes.attempt(slot).unwrap();
        assert_eq!(key.grant.connection_epoch, epoch);
        assert_eq!(key.grant.content_grant_epoch, epoch);
        assert!(!owner.connections().sheet_selected(key));
        assert_eq!(
            owner.processes.phase(key).unwrap(),
            ComponentConnectionPhase::Revoked
        );
        assert!(!owner.process_retained(key));
        assert_eq!(owner.connections().socket_path(slot).unwrap(), socket);
        assert!(socket.exists());
        assert!(!socket.with_file_name("t533.9p").exists());
        assert_eq!(owner.settle_revocations(Some(&mut runtime)).unwrap(), 1);
    }
    assert_eq!(owner.failures[..2], [2, 1]);
    drop(owner);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn verifier_is_consumed_only_by_the_selected_attempt_and_output() {
    let mut s = selected();
    s.login_owner = Some(|key| {
        assert_eq!(key.grant.content_grant_epoch, 17);
        Some(std::os::unix::net::UnixStream::pair().unwrap().0)
    });
    let mut key = ComponentConnectionKey {
        slot: 0,
        grant: ContentGrant {
            connection_epoch: 1,
            content_grant_epoch: 17,
        },
    };
    let (_, out) = s.claim(0, &AtomicBool::new(false)).unwrap();
    assert!(s.take_verifier(key, out).is_none());
    s.started(0, out, Some(key));
    key.grant.content_grant_epoch += 1;
    assert!(s.take_verifier(key, out).is_none());
    key.grant.content_grant_epoch -= 1;
    let mut changed = out;
    changed.scale += 1;
    assert!(s.take_verifier(key, changed).is_none());
    assert!(s.take_verifier(key, out).is_some());
    assert!(s.take_verifier(key, out).is_none());
}
