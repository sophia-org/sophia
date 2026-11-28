#![cfg(test)]

use super::*;

#[test]
fn overlay_checks_visible_alpha_and_ignores_stride_padding() {
    let rect = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 2,
    };
    let mut bytes = [0; 16];
    bytes[3] = 255;
    let panel = |has_alpha| Panel {
        rect,
        bytes: &bytes,
        stride: 8,
        has_alpha,
    };
    assert!(!panel(true).is_opaque());
    assert!(panel(false).is_opaque());
    bytes[11] = 255;
    assert!(
        Panel {
            rect,
            bytes: &bytes,
            stride: 8,
            has_alpha: true
        }
        .is_opaque()
    );
}

#[test]
fn overlay_requires_exact_visible_placement() {
    let size = Size {
        width: 10,
        height: 2,
    };
    let output = Size {
        width: 16,
        height: 4,
    };
    let rect = Rect {
        x: 1,
        y: 2,
        width: 10,
        height: 2,
    };
    let mut placement = LiveCompositionPlacement {
        target: rect,
        clip: Some(rect),
        transform: Transform::IDENTITY,
        alpha: 1.0,
        sampling: sophia_engine::HeadSamplingClass::Exact,
    };
    assert!(placement_matches(size, placement, output));
    placement.clip = Some(Rect { width: 9, ..rect });
    assert!(!placement_matches(size, placement, output));
    placement.clip = None;
    placement.target.x = i32::MAX;
    assert!(!placement_matches(size, placement, output));
}

#[test]
fn single_cpu_layer_on_clear_reaches_the_same_custody_check_as_on_solid() {
    let size = Size {
        width: 1,
        height: 1,
    };
    let rect = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    let cpu = || Layer::Cpu {
        buffer: sophia_renderer_live::LiveSharedCpuBufferSource {
            pixel_version: None,
            handle: 1,
            size,
            stride: 4,
            format: drm::buffer::DrmFourcc::Xrgb8888 as u32,
            generation: 1,
            bytes: std::sync::Arc::new(vec![0; 4]).into(),
        },
        placement: LiveCompositionPlacement {
            target: rect,
            clip: None,
            transform: Transform::IDENTITY,
            alpha: 1.0,
            sampling: sophia_engine::HeadSamplingClass::Exact,
        },
    };
    let solid = |geometry| Layer::Solid {
        geometry,
        color: sophia_engine::CompositorRgb8 {
            red: 0,
            green: 0,
            blue: 0,
        },
    };
    assert_eq!(admit(&[cpu()], size).err(), Some("custody"));
    assert_eq!(admit(&[solid(rect), cpu()], size).err(), Some("custody"));
    assert_eq!(
        admit(&[solid(Rect { x: 1, ..rect }), cpu()], size).err(),
        Some("background")
    );
    assert_eq!(admit(&[cpu(), cpu()], size).err(), Some("layers"));
}
