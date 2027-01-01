#![cfg(test)]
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
        services: Vec::new(),
        service_actions: Vec::new(),
        pointer: Default::default(),
        each_output: false,
        preferred_output: None,
        executable: "/opt/release/bar".into(),
        config: None,
        gpu: ShellGpuMode::Direct,
        reservation: None,
    }
}

fn release() -> Option<Release> {
    Some(Release {
        file: "bar-sheet",
        digest: [0x42; 32],
    })
}

fn owner() -> Option<UnixStream> {
    Some(UnixStream::pair().unwrap().0)
}

fn selected() -> Startup {
    paired().0
}

fn paired() -> (Startup, UnixStream) {
    let (verifier, peer) = UnixStream::pair().unwrap();
    let mut s = Startup::select(
        &[bar()],
        POLICY,
        release(),
        Some(verifier),
        |path, digest| {
            assert_eq!(path, Path::new("/opt/release/bar-sheet"));
            assert_eq!(digest, [0x42; 32]);
            true
        },
    );
    assert!(s.selected.is_some());
    s.output = Some(HeadlessOutput::deterministic());
    s.lean = true;
    (s, peer)
}

#[test]
fn no_production_release_and_no_substitution_of_the_recovery_program() {
    assert!(Startup::configured(&[bar()], POLICY).selected.is_none());
    for name in ["", "/bin/tool", "../other", "nested/bar", ".", "..", "bar"] {
        let mut review = release().unwrap();
        review.file = name;
        assert!(
            Startup::select(&[bar()], POLICY, Some(review), owner(), |_, _| panic!())
                .selected
                .is_none()
        );
    }
    let profile = bar();
    assert!(
        Startup::select(
            std::slice::from_ref(&profile),
            POLICY,
            release(),
            owner(),
            |_, _| false
        )
        .selected
        .is_none()
    );
    assert_eq!(profile.executable, Path::new("/opt/release/bar"));
}

#[test]
fn requires_one_direct_bar_with_discrete_input() {
    let refused = |roles: &[ShellComponentConfig], policy| {
        assert!(
            Startup::select(roles, policy, release(), owner(), |_, _| panic!())
                .selected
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
        let (mut s, peer) = paired();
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
        closed(peer);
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
    let (mut next, peer) = paired();
    assert!(next.claim(0, &claimed).is_none());
    closed(peer);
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
    let mut owner =
        ShellComponentSession::prepare(&roles, 28, Some(device), &root, POLICY).unwrap();
    // Canonicalization at prepare must fail before either ordinary launch.
    fs::remove_file(&config).unwrap();
    let missing = config.canonicalize().unwrap_err();
    let (verifier, peer) = UnixStream::pair().unwrap();
    owner.sheet_start = Startup::select(&roles, POLICY, release(), Some(verifier), |_, _| true);
    owner.enable_frame_transactions(false, true).unwrap();
    // The native owner pauses repeatedly before its first WM topology is ready.
    for _ in 0..2 {
        owner.set_presentation_available(false).unwrap();
        assert!(
            owner.sheet_start.selected.is_some(),
            "lost the unbound candidate at startup"
        );
        assert!(owner.processes.attempt(0).is_none());
    }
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
    assert!(owner.sheet_start.selected.is_none());
    closed(peer);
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

    // Stop also covers a launch that has no ready bar service yet.
    let (mut pending, peer) = paired();
    let (_, out) = pending.claim(0, &AtomicBool::new(false)).unwrap();
    pending.started(0, out, Some(key()));
    owner.sheet_start = pending;
    owner.stop_sheet(key());
    closed(peer);
    let (pending, peer) = paired();
    owner.sheet_start = pending;
    owner.request_shutdown().unwrap();
    closed(peer);
    drop(owner);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn verifier_is_consumed_only_by_the_selected_attempt_and_output() {
    use std::os::fd::AsRawFd;
    let (mut s, peer) = paired();
    let original = s.selected.as_ref().unwrap().verifier.as_raw_fd();
    let claimed = AtomicBool::new(false);
    assert!(s.claim(1, &claimed).is_none());
    let (_, out) = s.claim(0, &claimed).unwrap();
    let k = key();
    assert!(s.take_verifier(k, out).is_none());
    s.started(0, out, Some(k));
    assert!(s.claim(1, &claimed).is_none());
    for n in 0..3 {
        let mut wrong = k;
        match n {
            0 => wrong.slot += 1,
            1 => wrong.grant.connection_epoch += 1,
            _ => wrong.grant.content_grant_epoch += 1,
        }
        assert!(s.take_verifier(wrong, out).is_none());
        s.stop(wrong);
    }
    let mut changed = out;
    changed.scale += 1;
    assert!(s.take_verifier(k, changed).is_none());
    let received = s.take_verifier(k, out).unwrap();
    assert_eq!(received.as_raw_fd(), original);
    assert!(s.take_verifier(k, out).is_none());
    drop(received);
    closed(peer);
}

fn closed(mut peer: UnixStream) {
    use std::io::Read;
    // A child that another test forks holds a copy of our end until it execs.
    peer.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    assert_eq!(peer.read(&mut [0]).unwrap(), 0);
}

#[test]
fn neither_review_nor_channel_alone_selects_a_sheet() {
    let mut s = Startup::select(&[bar()], POLICY, release(), None, |_, _| true);
    s.lean = true;
    s.output = Some(HeadlessOutput::deterministic());
    assert!(s.claim(0, &AtomicBool::new(false)).is_none());
    let (verifier, peer) = UnixStream::pair().unwrap();
    let s = Startup::select(&[bar()], POLICY, None, Some(verifier), |_, _| panic!());
    assert!(s.selected.is_none());
    closed(peer);
}

#[test]
fn stop_and_shutdown_close_before_handoff() {
    let (mut s, peer) = paired();
    s.cancel();
    closed(peer);
    let (mut s, peer) = paired();
    let (_, out) = s.claim(0, &AtomicBool::new(false)).unwrap();
    s.started(0, out, Some(key()));
    s.stop(key());
    closed(peer);
    assert!(s.take_verifier(key(), out).is_none());
}

fn key() -> ComponentConnectionKey {
    ComponentConnectionKey {
        slot: 0,
        grant: ContentGrant {
            connection_epoch: 1,
            content_grant_epoch: 17,
        },
    }
}

#[test]
fn launch_cannot_relabel_a_selected_output_or_slot() {
    for wrong_slot in [false, true] {
        let (mut s, peer) = paired();
        let (_, mut out) = s.claim(0, &AtomicBool::new(false)).unwrap();
        let mut k = key();
        if wrong_slot {
            k.slot += 1;
        } else {
            out.scale += 1;
        }
        s.started(0, out, Some(k));
        assert!(s.check_output(k, out).is_err());
        closed(peer);
    }
}

#[test]
fn ordinary_retry_cannot_keep_the_prior_binding() {
    let (mut s, peer) = paired();
    let (_, out) = s.claim(0, &AtomicBool::new(false)).unwrap();
    s.started(0, out, Some(key()));
    assert!(s.claim(0, &AtomicBool::new(false)).is_none());
    assert!(s.check_output(key(), out).is_err());
    closed(peer);
}

#[test]
fn launch_failure_cannot_be_rebound() {
    let (mut s, peer) = paired();
    let (_, out) = s.claim(0, &AtomicBool::new(false)).unwrap();
    s.started(0, out, None);
    s.started(0, out, Some(key()));
    assert!(s.check_output(key(), out).is_err());
    closed(peer);
}

#[test]
fn approval_is_an_exact_build_time_digest() {
    let hex = "42".repeat(32);
    assert_eq!(
        reviewed_release("bar-sheet", &hex).unwrap().digest,
        [0x42; 32]
    );
    for bad in [
        "",
        &hex[2..],
        &format!("00{hex}"),
        &"44+4".repeat(16),
        &"é".repeat(32),
    ] {
        assert!(reviewed_release("bar-sheet", bad).is_none());
    }
}

#[test]
fn selected_owner_observes_the_peer_both_epochs_and_device_before_debit() {
    use std::io::Read;
    let (socket, mut owner) = UnixStream::pair().unwrap();
    let key = ComponentConnectionKey {
        slot: 0,
        grant: ContentGrant {
            connection_epoch: 3,
            content_grant_epoch: 5,
        },
    };
    identify(&socket, key, (2, 101), (226, 128)).unwrap();
    let mut received = [0; 52];
    owner.read_exact(&mut received).unwrap();
    assert_eq!(&received[..4], b"SES1");
    for (word, n) in received[4..]
        .as_chunks::<8>()
        .0
        .iter()
        .zip([2u64, 101, 3, 5, 226, 128])
    {
        assert_eq!(*word, n.to_le_bytes());
    }
    drop(owner);
    assert!(identify(&socket, key, (2, 101), (226, 128)).is_err());
}

#[test]
fn only_the_initial_wait_may_keep_the_unbound_owner() {
    let (mut waiting, peer) = paired();
    waiting.output = None;
    waiting.unavailable(false);
    assert!(waiting.selected.is_some());
    waiting.unavailable(true);
    closed(peer);

    let (mut assigned, peer) = paired();
    assigned.unavailable(false);
    closed(peer);

    let (mut started, peer) = paired();
    let (_, output) = started.claim(0, &AtomicBool::new(false)).unwrap();
    started.started(0, output, Some(key()));
    started.unavailable(false);
    closed(peer);
    assert!(started.take_verifier(key(), output).is_none());
}
