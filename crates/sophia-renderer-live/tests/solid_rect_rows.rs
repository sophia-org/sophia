use sophia_engine::CompositorRgb8;
use sophia_protocol::{Rect, Region, Size};
use sophia_renderer_live::{
    LiveCpuCompositionElementRef as Element, LiveCpuFrameMetricsMode,
    compose_live_cpu_display_list_frame_with_metrics_reusing_damage as compose,
};
use std::sync::Arc;

const BASE: CompositorRgb8 = CompositorRgb8 {
    red: 233,
    green: 161,
    blue: 17,
};
const INK: CompositorRgb8 = CompositorRgb8 {
    red: 1,
    green: 255,
    blue: 127,
};

fn solid(geometry: Rect, color: CompositorRgb8, opacity: u8) -> Element<'static> {
    Element::Solid {
        geometry,
        color,
        opacity,
    }
}

fn expected(alpha: u8) -> [u8; 4] {
    // The renderer rounds each contribution independently before adding.
    let scale = |value: u8, amount: u8| (u32::from(value) * u32::from(amount) + 127) / 255;
    let mix = |src, dst| (scale(src, alpha) + scale(dst, 255 - alpha)) as u8;
    [
        mix(INK.blue, BASE.blue),
        mix(INK.green, BASE.green),
        mix(INK.red, BASE.red),
        255,
    ]
}

#[test]
fn clipped_rows_match_separate_channel_rounding_for_every_alpha() {
    for width in [1, 2, 3, 15, 16, 17, 63, 64, 65, 257] {
        let size = Size { width, height: 5 };
        let full = Rect {
            x: 0,
            y: 0,
            width,
            height: 5,
        };
        let clipped = Rect {
            x: -3,
            y: 1,
            width: width + 5,
            height: 3,
        };
        for alpha in 0..=255 {
            let elements = [solid(full, BASE, 255), solid(clipped, INK, alpha)];
            let frame = compose(
                size,
                &elements,
                None,
                LiveCpuFrameMetricsMode::DamageScopedEvidence,
                None,
                None,
            )
            .unwrap()
            .frame;
            assert_eq!(frame.bytes.len(), width as usize * 5 * 4);
            for (y, row) in frame.bytes.chunks_exact(frame.stride as usize).enumerate() {
                let pixel = expected(if (1..4).contains(&y) { alpha } else { 0 });
                assert!(
                    row.chunks_exact(4).all(|p| p == pixel),
                    "{width} {alpha} {y}"
                );
            }
        }
    }
}

#[test]
fn damage_preserves_uncovered_pixels_and_the_previous_lease() {
    let size = Size {
        width: 21,
        height: 6,
    };
    let full = Rect {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    };
    let elements = [
        solid(full, BASE, 255),
        solid(
            Rect {
                x: 4,
                y: -1,
                ..full
            },
            INK,
            160,
        ),
    ];
    let damage = Region {
        rects: vec![
            Rect {
                x: -1,
                y: 2,
                width: 10,
                height: 3,
            },
            Rect {
                x: 7,
                y: 3,
                width: 17,
                height: 3,
            },
        ],
    };
    let previous = Arc::new(vec![43; 21 * 6 * 4]);
    let frame = compose(
        size,
        &elements,
        None,
        LiveCpuFrameMetricsMode::DamageScopedEvidence,
        Some(Arc::clone(&previous)),
        Some(&damage),
    )
    .unwrap()
    .frame;
    assert!(previous.iter().all(|b| *b == 43));
    for (index, actual) in frame.bytes.chunks_exact(4).enumerate() {
        let (x, y) = (index % 21, index / 21);
        let touched = (x < 9 && (2..5).contains(&y)) || (x >= 7 && y >= 3);
        let want = if touched {
            expected(if x >= 4 && y < 5 { 160 } else { 0 })
        } else {
            [43; 4]
        };
        assert_eq!(actual, want, "column {x}, row {y}");
    }
}

#[test]
fn horizontal_damage_union_preserves_holes_and_counts_each_layer_once() {
    let size = Size {
        width: 15,
        height: 5,
    };
    let full = Rect {
        x: 0,
        y: 0,
        width: 15,
        height: 5,
    };
    let elements = [solid(full, BASE, 255), solid(full, INK, 160)];
    let rect = |x, width| Rect {
        x,
        y: 1,
        width,
        height: 3,
    };
    let left = rect(-5, 8);
    let right = rect(11, i32::MAX);
    for mut rects in [
        vec![left, right, left, rect(1, 4)],
        vec![rect(1, 4), rect(5, 2), left, right],
        vec![left, rect(9, 2), right, rect(4, 4)],
        vec![left, right, rect(9, 0), rect(i32::MAX, 8)],
        vec![
            left,
            rect(1, 9),
            rect(3, 4),
            right,
            rect(5, 2),
            left,
            right,
            left,
        ],
        vec![left; 9],
    ] {
        for _ in 0..2 {
            let previous = Arc::new(vec![43; 15 * 5 * 4]);
            let damage = Region {
                rects: rects.clone(),
            };
            let report = compose(
                size,
                &elements,
                None,
                LiveCpuFrameMetricsMode::ExactPixels,
                Some(previous.clone()),
                Some(&damage),
            )
            .unwrap();
            assert_eq!(report.layers_composed, 2);
            assert!(previous.iter().all(|b| *b == 43));
            for (index, actual) in report.frame.bytes.chunks_exact(4).enumerate() {
                let x = (index % 15) as i64;
                let y = index / 15;
                let covered = (1..4).contains(&y)
                    && rects
                        .iter()
                        .any(|r| x >= i64::from(r.x) && x < i64::from(r.x) + i64::from(r.width));
                let want = if covered { expected(160) } else { [43; 4] };
                assert_eq!(actual, want, "{x} {y} {rects:?}");
            }
            rects.reverse();
        }
    }
}

#[test]
fn translucent_first_layer_clears_only_covered_pixels() {
    let size = Size {
        width: 9,
        height: 3,
    };
    let full = Rect {
        x: 0,
        y: 0,
        width: 9,
        height: 3,
    };
    let damage = Region {
        rects: vec![
            Rect {
                x: 1,
                y: 1,
                width: 3,
                height: 1,
            },
            Rect {
                x: 3,
                y: 1,
                width: 4,
                height: 1,
            },
        ],
    };
    for (rect, alpha) in [
        (full, 160),
        (
            Rect {
                x: 3,
                width: 2,
                ..full
            },
            255,
        ),
        (full, 255),
    ] {
        let elements = [solid(rect, INK, alpha)];
        let mode = LiveCpuFrameMetricsMode::ExactPixels;
        let fresh = compose(size, &elements, None, mode, None, None).unwrap();
        let partial = compose(
            size,
            &elements,
            None,
            mode,
            Some(Arc::new(vec![43; 9 * 3 * 4])),
            Some(&damage),
        )
        .unwrap();
        for (i, actual) in partial.frame.bytes.chunks_exact(4).enumerate() {
            if (10..16).contains(&i) {
                assert_eq!(actual, &fresh.frame.bytes[i * 4..i * 4 + 4]);
            } else {
                assert_eq!(actual, [43; 4]);
            }
        }
    }
}

#[test]
fn repaint_with_a_weak_observer_still_updates_the_requested_bytes() {
    let size = Size {
        width: 5,
        height: 1,
    };
    let full = Rect {
        x: 0,
        y: 0,
        width: 5,
        height: 1,
    };
    let elements = [solid(full, BASE, 255), solid(full, INK, 120)];
    for width in [1, 2] {
        let damage = Region {
            rects: vec![
                Rect {
                    x: 1,
                    width,
                    ..full
                },
                Rect {
                    x: 2,
                    width,
                    ..full
                },
            ],
        };
        let reusable = Arc::new(vec![43; 20]);
        let observer = Arc::downgrade(&reusable);
        let report = compose(
            size,
            &elements,
            None,
            LiveCpuFrameMetricsMode::ExactPixels,
            Some(reusable),
            Some(&damage),
        )
        .unwrap();
        for (i, pixel) in report.frame.bytes.chunks_exact(4).enumerate() {
            let want = if (1..2 + width).contains(&(i as i32)) {
                expected(120)
            } else {
                [43; 4]
            };
            assert_eq!(pixel, want);
        }
        assert_eq!(report.layers_composed, 2);
        assert!(observer.upgrade().is_none());
    }
}

#[test]
fn full_redraw_keeps_a_retained_frame_intact() {
    let size = Size {
        width: 2,
        height: 1,
    };
    let full = Rect {
        x: 0,
        y: 0,
        width: 2,
        height: 1,
    };
    let previous = Arc::new(vec![43; 8]);
    let report = compose(
        size,
        &[solid(full, INK, 255)],
        None,
        LiveCpuFrameMetricsMode::ExactPixels,
        Some(previous.clone()),
        None,
    )
    .unwrap();
    assert_eq!(previous.as_slice(), [43; 8]);
    assert!(
        report
            .frame
            .bytes
            .chunks_exact(4)
            .all(|p| p == expected(255))
    );
}

#[test]
fn empty_damage_keeps_the_same_allocation() {
    let size = Size {
        width: 2,
        height: 1,
    };
    let previous = Arc::new(vec![43; 8]);
    let report = compose(
        size,
        &[],
        None,
        LiveCpuFrameMetricsMode::ExactPixels,
        Some(previous.clone()),
        Some(&Region::empty()),
    )
    .unwrap();
    assert!(Arc::ptr_eq(&previous, &report.frame.bytes));
}
