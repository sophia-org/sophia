use super::*;
use crate::exchange::Observation::{Complete, Failed, Pending};
use NativeGbmScanoutBufferExportDetail::{InvalidRendererImageId, RendererImageTransferBusy};

fn rect(x: i32, y: i32, width: i32, height: i32) -> GlCompositionRect {
    GlCompositionRect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn damage_and_clip_must_meet_the_panel_on_screen() {
    let hit = |pass| {
        intersects(
            (100, 60),
            rect(-10, 0, 100, 24),
            Some(rect(20, 0, 40, 20)),
            pass,
        )
    };
    assert!(hit(None));
    assert!(hit(Some(rect(59, 19, 1, 1))));
    assert!(!hit(Some(rect(60, 0, 30, 30))));
    assert!(!hit(Some(rect(0, 0, 20, 24))));
    assert!(!hit(Some(rect(0, 20, 80, 4))));
    assert!(!intersects((100, 60), rect(-20, 0, 20, 10), None, None));
    assert!(!intersects(
        (100, 60),
        rect(i32::MAX, 0, 100, 10),
        None,
        None
    ));
}

#[test]
fn prior_pending_only_blocks_a_new_sample() {
    assert_eq!(ready(Some(Pending), true), Err(RendererImageTransferBusy));
    assert_eq!(ready(Some(Pending), false), Ok(()));
    assert_eq!(ready(Some(Complete), true), Ok(()));
    assert_eq!(ready(None, true), Ok(()));
    assert_eq!(ready(Some(Failed), true), Err(InvalidRendererImageId));
}

#[test]
fn panel_rejects_readback_and_a_second_layer() {
    assert!(admitted(0, true));
    assert!(admitted(1, false));
    assert!(!admitted(1, true));
    assert!(!admitted(2, false));
}
