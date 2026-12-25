use super::*;
use std::io::Read;

#[test]
fn notice_needs_every_retired_mirror_and_loses_authority_on_change() {
    let mut outputs = outputs();
    for output in &mut outputs {
        output.size = Size {
            width: 800,
            height: 480,
        };
    }
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(&outputs);
    let notice = || {
        LiveSessionNotice::new(vec!["Control requested".into(), "Pause to stop".into()]).unwrap()
    };
    for change in 0..6 {
        let requested = notice();
        runtime
            .set_session_notice_on(Some(requested.clone()), &scene, &mut target)
            .unwrap();
        for out in outputs {
            target.install(out.id).unwrap();
            target.prepare(out.id);
        }
        assert!(runtime.presented_session_notice_on(&target).is_none());
        target.flip(outputs[0].id, 0);
        target.flip(outputs[0].id, 1);
        target.flip(outputs[1].id, 0);
        assert!(runtime.presented_session_notice_on(&target).is_none());
        target.flip(outputs[1].id, 1);
        let receipt = runtime.presented_session_notice_on(&target).unwrap();
        assert!(receipt.confirms(&requested));
        assert!(!receipt.confirms(&notice()));
        let coverage = receipt.track();
        assert!(!coverage.lost());
        let receipt = runtime.presented_session_notice_on(&target).unwrap();
        assert!(receipt.continues(&coverage));
        if change == 4 {
            // Loss before any owner reply or active grant has a socket watch.
            target.recovering.insert(outputs[0].id);
            runtime.publish_presented_input_layers(&target);
            target.recovering.clear();
            assert!(coverage.lost());
            assert!(runtime.presented_session_notice_on(&target).is_none());
            continue;
        }
        let mut watch = receipt.watch().unwrap();
        watch.set_nonblocking(true).unwrap();
        assert_eq!(
            watch.read(&mut [0]).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        match change {
            0 => target.heads[1].target.target_generation += 1,
            1 => target.frame_service_available = false,
            2 => {
                target.recovering.insert(outputs[1].id);
            }
            3 => {
                target.heads[0].presented = Some(crate::LiveProductionScanoutContent::Cpu {
                    frame: target.heads[0].presented.unwrap().frame(),
                    checksum: 0,
                });
            }
            // Lock must be last because it excludes all future notices.
            5 => {
                runtime
                    .set_session_lock_on(Some(cover(1)), &scene, Some(&mut target))
                    .unwrap();
            }
            _ => unreachable!(),
        }
        runtime.publish_presented_input_layers(&target);
        assert_eq!(watch.read(&mut [0]).unwrap(), 0);
        assert!(coverage.lost());
        target.frame_service_available = true;
        target.recovering.clear();
        assert!(runtime.presented_session_notice_on(&target).is_none());
    }
    target.teardown();
}

#[test]
fn no_notice_on_clipped_or_locked_desktop() {
    let (_, mut runtime, scene, mut target) = desktop();
    let notice = LiveSessionNotice::new(vec!["Text too long for 64 pixels".into()]).unwrap();
    assert!(
        runtime
            .set_session_notice_on(Some(notice.clone()), &scene, &mut target)
            .is_err()
    );
    assert!(runtime.presented_session_notice_on(&target).is_none());
    assert!(LiveSessionNotice::new(vec!["confusing\ntext".into()]).is_none());
    assert!(LiveSessionNotice::new(vec!["x".into(); 25]).is_none());
    runtime
        .set_session_lock_on::<MirroredTarget>(Some(cover(2)), &scene, None)
        .unwrap();
    assert!(
        runtime
            .set_session_notice_on(Some(notice), &scene, &mut target)
            .is_err()
    );
    assert!(only_the_cover(
        &output_list(&runtime, outputs()[0].id),
        outputs()[0].id,
        2
    ));
    target.teardown();
}

#[test]
fn loss_is_seen_while_a_forked_child_holds_the_watch() {
    // A copy of another test's socket would keep it open, so the copying
    // runs in a process of its own.
    let module = module_path!().split_once("::").unwrap().1;
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "--ignored",
            "--nocapture",
            &format!("{module}::duplicated_watch_child"),
        ])
        .status()
        .unwrap();
    assert!(status.success());
}

/// Fork copies every descriptor, and close-on-exec closes them only at exec.
/// The duplicate stands in for a child caught between the two.
#[test]
#[ignore = "child process of loss_is_seen_while_a_forked_child_holds_the_watch"]
fn duplicated_watch_child() {
    use rustix::process::{PidfdFlags, PidfdGetfdFlags, getpid, pidfd_getfd, pidfd_open};
    use std::io::Write;
    use std::os::{fd::AsRawFd, unix::net::UnixStream};

    let sockets = || -> BTreeSet<i32> {
        std::fs::read_dir("/proc/self/fd")
            .unwrap()
            .flatten()
            .filter(|entry| {
                std::fs::read_link(entry.path())
                    .is_ok_and(|link| link.to_string_lossy().starts_with("socket:"))
            })
            .map(|entry| entry.file_name().to_str().unwrap().parse().unwrap())
            .collect()
    };
    let outputs = outputs().map(|mut output| {
        output.size = Size {
            width: 800,
            height: 480,
        };
        output
    });
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(&outputs);
    let notice = LiveSessionNotice::new(vec!["Stop".into()]).unwrap();
    runtime
        .set_session_notice_on(Some(notice), &scene, &mut target)
        .unwrap();
    for out in outputs {
        target.install(out.id).unwrap();
        target.prepare(out.id);
        target.flip(out.id, 0);
        target.flip(out.id, 1);
    }
    let before = sockets();
    let receipt = runtime.presented_session_notice_on(&target).unwrap();
    let mut watch = receipt.watch().unwrap();
    watch.set_nonblocking(true).unwrap();
    let opened: Vec<_> = sockets()
        .difference(&before)
        .copied()
        .filter(|fd| *fd != watch.as_raw_fd())
        .collect();
    let [owner] = opened[..] else {
        panic!("expected only the presenter's end, found {opened:?}");
    };
    let this = pidfd_open(getpid(), PidfdFlags::empty()).unwrap();
    let mut held = UnixStream::from(pidfd_getfd(&this, owner, PidfdGetfdFlags::empty()).unwrap());
    // Prove the copy is the presenter's end, then leave the channel idle.
    held.write_all(&[7]).unwrap();
    let mut byte = [0];
    assert_eq!(watch.read(&mut byte).unwrap(), 1);
    assert_eq!(byte, [7]);
    assert_eq!(
        watch.read(&mut byte).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );

    runtime
        .set_session_notice_on(None, &scene, &mut target)
        .unwrap();
    let seen = watch.read(&mut byte).map_err(|error| error.kind());
    drop(held);
    // Without the copy the loss is always seen.
    assert_eq!(watch.read(&mut byte).unwrap(), 0);
    target.teardown();
    assert_eq!(seen, Ok(0), "display loss hidden by the held copy");
}
