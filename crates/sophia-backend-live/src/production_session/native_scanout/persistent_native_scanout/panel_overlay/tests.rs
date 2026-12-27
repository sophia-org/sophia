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
    let panel = |opacity| Panel {
        rect,
        bytes: &bytes,
        stride: 8,
        opacity,
    };
    assert!(!panel(None).is_opaque());
    bytes[11] = 255;
    assert!(
        Panel {
            rect,
            bytes: &bytes,
            stride: 8,
            opacity: None
        }
        .is_opaque()
    );
}

#[test]
fn tight_argb_uses_the_accepted_resources_opacity_while_xrgb_ignores_alpha() {
    use drm::buffer::DrmFourcc;
    use sophia_protocol::{
        ContentGrant, ContentLimits, ContentResourceBegin, ContentResourceId, TransactionId,
    };
    use sophia_runtime::{ContentResourceStore, CpuPixelValidation};

    let size = Size {
        width: 1,
        height: 1,
    };
    let grant = ContentGrant {
        connection_epoch: 1,
        content_grant_epoch: 1,
    };
    let resource = ContentResourceId {
        id: 1,
        generation: 1,
    };
    for alpha in [0, 254, 255] {
        let mut store = ContentResourceStore::new(ContentLimits::prototype(grant)).unwrap();
        let description = ContentResourceBegin {
            grant,
            resource,
            width_px: 1,
            height_px: 1,
            rendered_scale_numerator: 1,
            rendered_scale_denominator: 1,
            pixel_format: 1,
            chunk_count: 1,
            total_bytes: 4,
        };
        store
            .begin_isb(TransactionId::from_raw(1), description, 0)
            .unwrap();
        let mut scan = CpuPixelValidation::from_owned(Box::new([0, 0, 0, alpha])).unwrap();
        assert!(scan.step().unwrap());
        store
            .complete_isb(grant, resource, &mut Some(scan.finish()), 1)
            .unwrap();
        let lease = store
            .lease(grant, resource)
            .unwrap()
            .into_cpu()
            .ok()
            .expect("accepted CPU lease");
        for (format, expected) in [
            (DrmFourcc::Argb8888, alpha == 255),
            (DrmFourcc::Xrgb8888, true),
        ] {
            let layers = [Layer::Cpu {
                buffer: sophia_renderer_live::LiveSharedCpuBufferSource {
                    pixel_version: lease.pixel_version().map(Into::into),
                    handle: 1,
                    size,
                    stride: 4,
                    format: format as u32,
                    generation: 1,
                    bytes: LiveCpuPixelStorage::Content(lease.clone()),
                },
                placement: LiveCompositionPlacement {
                    target: Rect {
                        x: 0,
                        y: 0,
                        width: 1,
                        height: 1,
                    },
                    clip: None,
                    transform: Transform::IDENTITY,
                    alpha: 1.0,
                    sampling: sophia_engine::HeadSamplingClass::Exact,
                },
            }];
            let panel = admit(&layers, size).unwrap();
            assert_eq!(panel.opacity, Some(expected));
            assert_eq!(panel.is_opaque(), expected);
        }
    }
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

#[test]
fn panel_admission_requires_the_addressed_cards_sole_head_and_no_mirror() {
    let mut allocator = sophia_engine::RenderHeadAllocator::new();
    let left = allocator.mint();
    let right = allocator.mint();
    for (target, other) in [(left, right), (right, left)] {
        assert!(independent_panel_head(&[target], target, false));
        assert!(!independent_panel_head(&[other], target, false));
        assert!(!independent_panel_head(&[target, other], target, false));
        assert!(!independent_panel_head(&[target], target, true));
        assert!(!independent_panel_head(&[], target, false));
    }
}
