use super::super::ComposedCursor;
use crate::{LiveOwnedMixedCompositionFrame, LiveOwnedMixedCompositionLayer};
use sophia_engine::{CompositorRgb8, SessionLockCover, SessionLockEpoch};
use sophia_engine::{CursorAsset, DirectScanoutVerdict};
use sophia_protocol::{OutputId, Rect, Size};
use sophia_renderer_live::LiveSharedCpuBufferSource;
use std::time::Instant;

fn frame() -> LiveOwnedMixedCompositionFrame {
    let output = sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(2),
        size: Size {
            width: 1920,
            height: 1080,
        },
        scale: 1,
    };
    LiveOwnedMixedCompositionFrame {
        output_damage_snapshot: Some(sophia_engine::OutputFrameDamageSnapshot {
            damage_history: Default::default(),
            output,
            surfaces: vec![],
            compositor_display_list: sophia_engine::CompositorDamageList::empty(output.id),
            software_cursor: None,
        }),
        direct_scanout: DirectScanoutVerdict::Eligible,
        ..Default::default()
    }
}

fn tick(cursor: &mut ComposedCursor) -> LiveOwnedMixedCompositionFrame {
    let mut next = frame();
    cursor.compose(&mut next).unwrap();
    cursor.admitted();
    next
}

fn raster(frame: &LiveOwnedMixedCompositionFrame) -> &LiveSharedCpuBufferSource {
    let [LiveOwnedMixedCompositionLayer::Cpu { buffer, .. }] = frame.layers.as_slice() else {
        panic!("expected exactly one cursor");
    };
    assert_eq!(frame.direct_scanout, DirectScanoutVerdict::ComposedCursor);
    buffer
}

#[test]
fn display_cursor_moves_coalesce_without_copying_pixels_and_hide_damages_the_old_place() {
    let mut cursor = ComposedCursor::default();
    let asset = sophia_engine::x11_core_left_ptr_cursor(1);
    assert!(tick(&mut cursor).layers.is_empty());
    cursor.place(Some((20, 10)), &asset);
    let first = tick(&mut cursor);
    cursor.place(Some((20, 10)), &asset);
    assert!(cursor.pending_since.is_none());
    for x in 21..=100 {
        cursor.place(Some((x, 10)), &asset);
    }
    let last = tick(&mut cursor);
    assert_eq!(cursor.coalesced, 79);
    assert_eq!(cursor.admitted, 2);
    assert_eq!(
        raster(&first).bytes.as_slice().as_ptr(),
        asset.pixels().as_ptr()
    );
    assert_eq!(raster(&first).pixel_version, raster(&last).pixel_version);
    assert_eq!(raster(&last).bytes.as_slice(), asset.pixels());
    let start = first.output_damage_snapshot.unwrap();
    let end = last.output_damage_snapshot.unwrap();
    let damage = sophia_engine::output_frame_damage(Some(&start), &end).unwrap();
    assert_eq!(
        damage.rects,
        [
            start.software_cursor.unwrap().geometry,
            end.software_cursor.unwrap().geometry
        ]
    );
    assert_eq!(damage.rects[1].x, 100);
    cursor.place(None, &asset);
    let hidden = tick(&mut cursor);
    assert!(hidden.layers.is_empty());
    let erased =
        sophia_engine::output_frame_damage(Some(&end), &hidden.output_damage_snapshot.unwrap())
            .unwrap();
    assert_eq!(erased.rects, [damage.rects[1]]);
}

#[test]
fn display_cursor_repaints_a_new_shape_at_rest_and_clips_without_stretching() {
    let mut cursor = ComposedCursor::default();
    let first = CursorAsset::new(8, 8, 3, 3, 1, vec![255; 256]).unwrap();
    let next = CursorAsset::new(8, 8, 3, 3, 1, [0, 0, 255, 255].repeat(64)).unwrap();
    cursor.place(Some((-3, -3)), &first);
    let before = tick(&mut cursor);
    cursor.place(Some((-3, -3)), &next);
    let after = tick(&mut cursor);
    assert_ne!(raster(&before).pixel_version, raster(&after).pixel_version);
    let LiveOwnedMixedCompositionLayer::Cpu { placement, .. } = &after.layers[0] else {
        unreachable!()
    };
    assert_eq!(
        placement.target,
        Rect {
            x: -3,
            y: -3,
            width: 8,
            height: 8
        }
    );
    let clip = Rect {
        x: 0,
        y: 0,
        width: 5,
        height: 5,
    };
    assert_eq!(placement.clip, Some(clip));
    let damage = sophia_engine::output_frame_damage(
        before.output_damage_snapshot.as_ref(),
        after.output_damage_snapshot.as_ref().unwrap(),
    )
    .unwrap();
    assert!(damage.rects.contains(&clip));
    cursor.place(Some((1919, 1079)), &first);
    let edge = tick(&mut cursor);
    assert_eq!(
        edge.output_damage_snapshot
            .unwrap()
            .software_cursor
            .unwrap()
            .geometry,
        Rect {
            x: 1919,
            y: 1079,
            width: 1,
            height: 1
        }
    );
}

#[test]
fn display_cursor_cannot_leak_onto_the_first_lock_cover() {
    let mut cursor = ComposedCursor::default();
    cursor.place(Some((75, 50)), &sophia_engine::x11_core_left_ptr_cursor(1));
    let mut locked = frame();
    let snapshot = locked.output_damage_snapshot.as_mut().unwrap();
    let output = snapshot.output.id;
    let cover = SessionLockCover::fill(
        SessionLockEpoch::FIRST,
        CompositorRgb8 {
            red: 0,
            green: 0,
            blue: 0,
        },
    );
    snapshot.compositor_display_list = cover
        .display_list(
            output,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
        )
        .into();
    cursor.compose(&mut locked).unwrap();
    assert!(locked.layers.is_empty());
    assert_eq!(
        sophia_engine::presented_session_lock(output, &[locked.output_damage_snapshot.as_ref()]),
        Some(SessionLockEpoch::FIRST)
    );
    assert_eq!(tick(&mut cursor).layers.len(), 1);
}

#[test]
fn display_cursor_motion_cost_is_bounded_by_the_two_footprints() {
    // 1,000 input positions over 60 simulated admissions. Include a full
    // history step for every frame. This measures CPU planning only.
    let mut cursor = ComposedCursor::default();
    let asset = sophia_engine::x11_core_left_ptr_cursor(1);
    cursor.place(Some((0, 8)), &asset);
    let mut last = tick(&mut cursor).output_damage_snapshot.unwrap();
    let start = Instant::now();
    let mut pixels = 0;
    for step in 0..60 {
        for position in (step * 1000 / 60 + 1)..=((step + 1) * 1000 / 60) {
            cursor.place(Some((position, 8)), &asset);
        }
        let snapshot = tick(&mut cursor).output_damage_snapshot.unwrap();
        let damage = sophia_engine::output_frame_damage(Some(&last), &snapshot).unwrap();
        pixels += damage.rects.iter().map(|r| r.width * r.height).sum::<i32>();
        last = snapshot;
    }
    let elapsed = start.elapsed();
    assert_eq!(cursor.admitted, 61);
    assert_eq!(cursor.coalesced, 940);
    assert!(pixels > 0 && pixels <= 60 * 2 * (asset.width() * asset.height()) as i32);
    eprintln!("1000 moves, 60 frames, damaged pixels={pixels}, CPU planning elapsed={elapsed:?}");
}
