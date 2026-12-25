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
