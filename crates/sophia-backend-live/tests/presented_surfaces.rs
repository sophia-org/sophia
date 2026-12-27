#![cfg(all(feature = "libdrm-events", feature = "gbm-probe"))]

//! Which windows the heads of an output show, as themselves or as previews.
use sophia_backend_live::presented_surfaces;
use sophia_engine::{
    CompositorDisplayCommand, CompositorDisplayList, CompositorSurfaceInstance, HeadlessOutput,
    OutputFrameDamageSnapshot, OutputFrameSurfaceState, output_frame_damage_snapshot,
};
use sophia_protocol::{BufferSource, Rect, Size, SurfaceId};

const AREA: Rect = Rect {
    x: 0,
    y: 0,
    width: 8,
    height: 8,
};

fn frame(window: Option<u32>, preview: Option<u32>) -> OutputFrameDamageSnapshot {
    let output = HeadlessOutput::deterministic();
    let commands = Vec::new();
    let list = CompositorDisplayList {
        output: output.id,
        commands,
    };
    let mut frame = output_frame_damage_snapshot(output, list, &[], None).unwrap();
    frame
        .surfaces
        .extend(window.map(|index| OutputFrameSurfaceState {
            surface: SurfaceId::new(index, 1),
            committed_generation: 1,
            logical_geometry: AREA,
            geometry: AREA,
            buffer: BufferSource::CpuBuffer { handle: 1 },
            source_size: Size {
                width: 8,
                height: 8,
            },
        }));
    let preview = preview.map(|index| {
        CompositorDisplayCommand::SurfaceInstance(CompositorSurfaceInstance {
            owner_epoch: 1,
            id: 1,
            generation: 1,
            source: SurfaceId::new(index, 1),
            source_generation: 1,
            destination: AREA,
            clip: AREA,
            opacity_millis: 1_000,
        })
    });
    frame.compositor_display_list.commands.extend(preview);
    frame
}

#[test]
fn windows_and_previews_of_every_head_count() {
    let (one, two) = (frame(Some(1), Some(2)), frame(Some(3), None));
    let shown = presented_surfaces(&[Some(&one), Some(&two)]).unwrap();
    let wanted = [1, 2, 3].map(|index| SurfaceId::new(index, 1));
    assert_eq!(shown, wanted.into());
    let empty = frame(None, None);
    assert_eq!(presented_surfaces(&[Some(&empty)]), Some([].into()));
}

#[test]
fn a_head_that_is_not_known_leaves_all_unknown() {
    let one = frame(Some(1), None);
    assert_eq!(presented_surfaces(&[Some(&one), None]), None);
    assert_eq!(presented_surfaces(&[]), None);
}
