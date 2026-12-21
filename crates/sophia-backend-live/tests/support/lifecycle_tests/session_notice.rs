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
