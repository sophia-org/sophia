//! A production-shaped CPU renderer. No reports directory or arguments
//! accompany the child. Its frame demand proves it saw SourceReleased.
use super::*;
use sophia_protocol::lock_files::{LockCandidateOutcome, LockCandidateStatus};
use sophia_runtime::lock_files::LockInbound;

fn selection(directory: &Directory, executable: PathBuf) -> sophia_config::LockProviderConfig {
    let config = directory.0.join("provider.kdl");
    std::fs::write(&config, b"sample").unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o644)).unwrap();
    sophia_config::LockProviderConfig {
        executable,
        config: Some(config),
        gpu: ShellGpuMode::Denied,
    }
}

#[test]
fn direct_lock_never_silently_substitutes_a_cpu_grant_for_a_render_node() {
    let directory = Directory::new("grant");
    let mut selection = selection(&directory, "/bin/false".into());
    selection.gpu = ShellGpuMode::Direct;
    let auth = factotum::Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let error = LockProvider::start(
        &selection,
        &directory.0.join("endpoint"),
        Launcher::Direct,
        None,
        locked(),
        limits(),
        Vec::new(),
        wake.notifier(),
        policy(),
        auth.coordinator.endpoint(),
    )
    .err()
    .unwrap();
    assert!(
        error.to_string().contains("requires CPU rendering"),
        "{error}"
    );
}

#[derive(Clone, Copy)]
enum Picture {
    SdkPattern,
    Solid,
}

fn frame(
    provider: &mut LockProvider,
    auth: &mut factotum::Fixture,
    epoch: u64,
    picture: Picture,
) -> sophia_runtime::SharedPixels {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut connected = false;
    let mut ready = false;
    let mut requested = false;
    loop {
        assert!(
            Instant::now() < deadline,
            "epoch {epoch}: connected={connected} resource={ready} demand={requested}"
        );
        for event in step(provider, auth) {
            match event {
                LockFileServiceEvent::Connected {
                    connection_epoch, ..
                } => {
                    assert_eq!(connection_epoch, epoch);
                    assert!(!connected);
                    connected = true;
                }
                LockFileServiceEvent::Inbound {
                    connection_epoch,
                    inbound,
                } => {
                    assert_eq!(connection_epoch, epoch);
                    match inbound {
                        LockInbound::ResourceReady {
                            resource,
                            width_px,
                            height_px,
                            pixels,
                        } => {
                            assert!(connected && !ready);
                            match picture {
                                Picture::SdkPattern => assert_eq!(
                                    (resource.id, width_px, height_px, pixels.len()),
                                    (7, 4, 4, 64)
                                ),
                                Picture::Solid => assert_eq!(
                                    (width_px, height_px, pixels.len()),
                                    (128, 96, 128 * 96 * 4)
                                ),
                            }
                            ready = true;
                        }
                        LockInbound::Demand(demand) => {
                            assert!(ready && !requested);
                            requested = true;
                            provider
                                .service
                                .command(LockFileServiceCommand::Permit {
                                    allocation_id: demand.allocation_id,
                                    demand_id: demand.demand_id,
                                    expires_after: Duration::from_millis(250),
                                })
                                .unwrap();
                        }
                        LockInbound::Candidate { candidate, pixels } => {
                            assert!(requested && provider.authorized);
                            assert_eq!(candidate.lock_epoch, 4);
                            provider
                                .service
                                .command(LockFileServiceCommand::Outcome(LockCandidateOutcome {
                                    transaction: candidate.transaction,
                                    lock_epoch: candidate.lock_epoch,
                                    output_id: candidate.output_id,
                                    allocation_id: candidate.allocation_id,
                                    candidate_generation: candidate.candidate_generation,
                                    status: LockCandidateStatus::Presented,
                                    reason: 0,
                                }))
                                .unwrap();
                            return pixels;
                        }
                        _ => {}
                    }
                }
                LockFileServiceEvent::Failed { message }
                | LockFileServiceEvent::ConnectionRejected { message } => panic!("{message}"),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "requires a Linux ISB peer built from lock_authentication_peer.c with SOPHIA_TEST_C_SDK"]
fn direct_lock_replaces_the_revoked_renderer_and_retains_its_sealed_frame() {
    replacement(Launcher::Direct, "direct", Picture::SdkPattern);
}

#[test]
#[ignore = "supply SOPHIA_TEST_LOCK_RENDERER and SOPHIA_TEST_LOCK_RENDERER_CONFIG for a solid #13579b CPU frame"]
fn direct_cpu_renderer_replaces_its_worker_and_preserves_the_frame() {
    replacement(Launcher::Direct, "worker", Picture::Solid);
}

#[test]
#[ignore = "requires the same prebuilt Linux ISB peer and Bubblewrap"]
fn bubblewrap_control_replaces_the_revoked_renderer_and_retains_its_sealed_frame() {
    replacement(
        Launcher::Bubblewrap(Path::new(sophia_runtime::DEFAULT_BUBBLEWRAP_PATH)),
        "control",
        Picture::SdkPattern,
    );
}

fn check_worker(provider: &LockProvider, epoch: u64) {
    let child = provider.supervisor.as_ref().unwrap();
    let pid = child.child_id().unwrap();
    assert_eq!(child.peer_id(), Some(pid));
    let tasks = std::fs::read_dir(format!("/proc/{pid}/task"))
        .unwrap()
        .try_fold(0, |n, task| task.map(|_| n + 1))
        .unwrap();
    assert!(tasks >= 2, "renderer has no worker");
    println!("cpu renderer epoch={epoch} pid={pid} tasks={tasks} frame=128x96");
}

fn replacement(launcher: Launcher<'_>, label: &str, picture: Picture) {
    let direct = matches!(launcher, Launcher::Direct);
    let directory = Directory::new(label);
    let mut object = locked();
    let mut bounds = limits();
    let (selection, expected) = match picture {
        Picture::SdkPattern => {
            let executable =
                std::env::var_os("SOPHIA_TEST_LOCK_PEER").expect("set SOPHIA_TEST_LOCK_PEER");
            let pixels: Vec<u8> = (0..64u32)
                .map(|i| if i % 4 == 3 { 255 } else { (i * 31 + 7) as u8 })
                .collect();
            (selection(&directory, executable.into()), pixels)
        }
        Picture::Solid => {
            let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
            let selected = sophia_config::LockProviderConfig {
                executable: path("SOPHIA_TEST_LOCK_RENDERER"),
                config: Some(path("SOPHIA_TEST_LOCK_RENDERER_CONFIG")),
                gpu: ShellGpuMode::Denied,
            };
            object.allocations[0].pixel_width = 128;
            object.allocations[0].pixel_height = 96;
            bounds.max_width_px = 128;
            bounds.max_height_px = 96;
            bounds.max_resource_bytes = 128 * 96 * 4;
            (selected, [0x9b, 0x57, 0x13, 0xff].repeat(128 * 96))
        }
    };
    let mut auth = factotum::Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let mut provider = LockProvider::start(
        &selection,
        &directory.0.join("endpoint"),
        launcher,
        None,
        object,
        bounds,
        Vec::new(),
        wake.notifier(),
        policy(),
        auth.coordinator.endpoint(),
    )
    .unwrap();
    let first = frame(&mut provider, &mut auth, 1, picture);
    assert_eq!(first.as_ref(), expected.as_slice());
    if matches!(picture, Picture::Solid) {
        check_worker(&provider, 1);
    }
    let previous = provider.registration.unwrap();
    assert_eq!(auth.coordinator.phase(previous), Some(Phase::Active));
    let child = provider.supervisor.as_ref().unwrap();
    let pid = child.child_id().unwrap();
    assert_eq!(child.peer_id().unwrap() == pid, direct);
    let pidfd = rustix::process::pidfd_open(
        rustix::process::Pid::from_raw(pid as i32).unwrap(),
        rustix::process::PidfdFlags::empty(),
    )
    .unwrap();
    let mut fds = [rustix::event::PollFd::new(
        &pidfd,
        rustix::event::PollFlags::IN,
    )];
    assert_eq!(
        rustix::event::poll(&mut fds, Some(&rustix::event::Timespec::default())).unwrap(),
        0,
        "renderer exited before revocation"
    );

    // The worker must revoke admission without another owner poll. The
    // original child detects loss through its existing authenticated stream.
    auth._authenticator
        .as_ref()
        .unwrap()
        .launch_service()
        .current()
        .unwrap()
        .ingress
        .invalidate();
    assert_eq!(
        rustix::event::poll(
            &mut fds,
            Some(&rustix::event::Timespec {
                tv_sec: 5,
                tv_nsec: 0
            })
        )
        .unwrap(),
        1
    );
    if matches!(picture, Picture::Solid) {
        // A renderer can report a lost authenticated connection as an error.
        // Consume just this known exit after the first frame and revocation.
        auth.tick();
        let events = provider.poll(Instant::now(), &mut auth.coordinator);
        assert!(events.iter().all(|event| matches!(
            event,
            LockFileServiceEvent::Retired { .. } | LockFileServiceEvent::Disconnected { .. }
        )));
        let status = provider
            .supervisor
            .as_mut()
            .unwrap()
            .take_exit_status()
            .unwrap();
        assert!(matches!(status.code(), Some(0 | 1)), "{status}");
        println!("revoked cpu renderer pid={pid} status={status}");
    }
    let second = frame(&mut provider, &mut auth, 2, picture);
    if matches!(picture, Picture::Solid) {
        check_worker(&provider, 2);
    }
    assert!(provider.take_replacement());
    assert_ne!(provider.registration, Some(previous));
    assert_eq!(auth.coordinator.phase(previous), None);
    assert_ne!(provider.supervisor.as_ref().unwrap().child_id(), Some(pid));
    assert_eq!(first.as_ref(), expected.as_slice());
    assert_eq!(second.as_ref(), first.as_ref());
}
