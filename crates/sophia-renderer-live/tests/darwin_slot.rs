#![cfg(target_os = "macos")]

use sophia_engine::CompositorRgb8;
use sophia_protocol::{Rect, Size};
use sophia_renderer_live::{
    DarwinSlotError, LiveCpuCompositionElementRef as Element,
    compose_live_cpu_display_list_frame as reference, compose_opaque_solids_into as fill,
};

fn solid(x: i32, y: i32, width: i32, height: i32, red: u8, opacity: u8) -> Element<'static> {
    Element::Solid {
        geometry: Rect {
            x,
            y,
            width,
            height,
        },
        color: CompositorRgb8 {
            red,
            green: 43,
            blue: 11,
        },
        opacity,
    }
}

#[test]
fn odd_extents_clipping_and_previous_slot_contents_match_reference() {
    for (width, height) in [(1, 1), (7, 3), (53, 41), (640, 360)] {
        let size = Size { width, height };
        let n = (width * height * 4) as usize;
        let mut bytes = vec![0x5a; n + 2];
        for step in 0..32 {
            let list = [
                solid(-2, -1, width + 4, height + 2, step as u8, 255),
                solid(step - 14, 1 - step, 23, 36, 177, 255),
                solid(width - 2, height - 1, i32::MAX, 4, 125, 255),
                solid(i32::MIN, 0, 1, height, 230, 255),
                solid(2, 1, 0, 3, 0, 255),
                solid(0, 0, 1, 1, 77, 255),
            ];
            fill(size, &list, &mut bytes[1..=n]).unwrap();
            let expected = reference(size, &list, None).unwrap().frame.bytes;
            assert_eq!(&bytes[1..=n], expected.as_slice());
            assert_eq!((bytes[0], bytes[n + 1]), (0x5a, 0x5a));
        }
    }
}

#[test]
fn incomplete_or_nonopaque_input_leaves_slot_untouched() {
    let size = Size {
        width: 2,
        height: 2,
    };
    let base = solid(0, 0, 2, 2, 1, 255);
    let mut b = [0x5a; 16];
    for list in [
        &[][..],
        &[solid(1, 0, 2, 2, 1, 255)],
        &[base, solid(0, 0, 2, 1, 2, 254)],
    ] {
        assert_eq!(
            fill(size, list, &mut b),
            Err(DarwinSlotError::UnsupportedScene)
        );
        assert_eq!(b, [0x5a; 16]);
    }
    for n in [0, 15, 17] {
        let mut slot = vec![0x5a; n];
        assert_eq!(
            fill(size, &[base], &mut slot),
            Err(DarwinSlotError::InvalidExtent)
        );
        assert!(slot.iter().all(|v| *v == 0x5a));
    }
    for width in [-1, 0, i32::MAX] {
        assert_eq!(
            fill(
                Size {
                    width,
                    height: i32::MAX
                },
                &[base],
                &mut b
            ),
            Err(DarwinSlotError::InvalidExtent)
        );
        assert_eq!(b, [0x5a; 16]);
    }
}
