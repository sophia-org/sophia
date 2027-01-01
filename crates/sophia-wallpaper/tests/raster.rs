//! PNG, JPEG, WebP and PPM wallpapers at each size, through the public call.
//! Every picture is made here, from flat blocks of color.
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use sophia_wallpaper::{Mode, Target, render};
use std::io::Cursor;

const RED: [u8; 3] = [250, 10, 20];
const GREEN: [u8; 3] = [10, 240, 30];
const BLUE: [u8; 3] = [20, 30, 230];
const WHITE: [u8; 3] = [255; 3];
/// The background. No picture uses it.
const BACK: [u8; 3] = [90, 60, 120];
const MODES: [Mode; 4] = [Mode::Exact, Mode::Fit, Mode::Fill, Mode::Stretch];
const FORMATS: [ImageFormat; 4] = [
    ImageFormat::Png,
    ImageFormat::Jpeg,
    ImageFormat::WebP,
    ImageFormat::Pnm,
];

fn target(width: u32, height: u32, mode: Mode) -> Target {
    Target {
        width,
        height,
        color: BACK,
        mode,
    }
}

fn encode(picture: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let picture = picture.into();
    if format == ImageFormat::Pnm {
        // The general PNM encoder defaults to P7. Desktop files use binary P6.
        use image::codecs::pnm::{PnmEncoder, PnmSubtype, SampleEncoding};
        let encoder =
            PnmEncoder::new(&mut bytes).with_subtype(PnmSubtype::Pixmap(SampleEncoding::Binary));
        picture.write_with_encoder(encoder).unwrap();
    } else {
        picture.write_to(&mut bytes, format).unwrap();
    }
    bytes.into_inner()
}

/// Rows of square blocks, each `side` pixels wide.
fn blocks(rows: &[&[[u8; 3]]], side: u32) -> RgbImage {
    RgbImage::from_fn(
        rows[0].len() as u32 * side,
        rows.len() as u32 * side,
        |x, y| Rgb(rows[(y / side) as usize][(x / side) as usize]),
    )
}

/// A finished picture: packed BGRA with nothing transparent.
struct Shown {
    width: u32,
    bytes: Vec<u8>,
}

impl Shown {
    fn new(data: &[u8], target: Target) -> Self {
        let bytes = render(data, target).unwrap();
        assert_eq!(
            bytes.len(),
            target.width as usize * target.height as usize * 4,
            "the rows are not tightly packed"
        );
        assert!(
            bytes.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255),
            "a pixel is not opaque"
        );
        Self {
            width: target.width,
            bytes,
        }
    }

    /// The color at a pixel, as RGB.
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let at = (y * self.width + x) as usize * 4;
        [self.bytes[at + 2], self.bytes[at + 1], self.bytes[at]]
    }

    #[track_caller]
    fn near(&self, x: u32, y: u32, color: [u8; 3], tolerance: u8) {
        let seen = self.at(x, y);
        assert!(
            seen.iter()
                .zip(color)
                .all(|(a, b)| a.abs_diff(b) <= tolerance),
            "({x}, {y}) is {seen:?}, not {color:?}"
        );
    }

    /// Every pixel has the color that `want` gives for it.
    #[track_caller]
    fn all(&self, want: impl Fn(u32, u32) -> [u8; 3]) {
        for at in 0..self.bytes.len() as u32 / 4 {
            let (x, y) = (at % self.width, at / self.width);
            self.near(x, y, want(x, y), 1);
        }
    }
}

#[test]
fn every_format_keeps_its_colors_and_orientation() {
    let rows: &[&[[u8; 3]]] = &[&[RED, GREEN, BLUE], &[WHITE, BLUE, RED]];
    let picture = blocks(rows, 16);
    for format in FORMATS {
        let data = encode(picture.clone(), format);
        for mode in MODES {
            let shown = Shown::new(&data, target(48, 32, mode));
            if format != ImageFormat::Jpeg {
                shown.all(|x, y| rows[(y / 16) as usize][(x / 16) as usize]);
                continue;
            }
            // JPEG is lossy, most of all where two colors meet.
            for (row, colors) in rows.iter().enumerate() {
                for (column, color) in colors.iter().enumerate() {
                    shown.near(column as u32 * 16 + 8, row as u32 * 16 + 8, *color, 12);
                }
            }
        }
    }
}

#[test]
fn gray_and_deep_png_are_converted() {
    let gray = image::GrayAlphaImage::from_pixel(2, 2, image::LumaA([200, 255]));
    let deep = image::ImageBuffer::from_pixel(2, 2, Rgb([0xffff_u16, 0x8080, 0]));
    for (picture, color) in [
        (DynamicImage::from(gray), [200; 3]),
        (DynamicImage::from(deep), [255, 128, 0]),
    ] {
        let data = encode(picture, ImageFormat::Png);
        Shown::new(&data, target(2, 2, Mode::Exact)).all(|_, _| color);
    }
}

#[test]
fn exact_takes_only_the_size_of_the_output() {
    for format in FORMATS {
        let data = encode(blocks(&[&[RED, BLUE]], 4), format);
        assert!(render(&data, target(8, 4, Mode::Exact)).is_ok());
        for (width, height) in [(7, 4), (9, 4), (8, 3), (8, 5), (4, 8), (16, 8)] {
            assert!(
                render(&data, target(width, height, Mode::Exact)).is_err(),
                "{format:?} at {width}x{height}"
            );
        }
    }
}

#[test]
fn fit_shows_the_whole_picture_between_equal_margins() {
    // Twice as wide as high, then twice as high as wide. Larger and smaller.
    for side in [4, 32] {
        let wide = encode(blocks(&[&[RED, RED]], side), ImageFormat::Png);
        Shown::new(&wide, target(16, 16, Mode::Fit))
            .all(|_, y| if (4..12).contains(&y) { RED } else { BACK });
        let tall = encode(blocks(&[&[RED], &[RED]], side), ImageFormat::Png);
        Shown::new(&tall, target(16, 16, Mode::Fit))
            .all(|x, _| if (4..12).contains(&x) { RED } else { BACK });
    }
}

#[test]
fn fit_keeps_both_ends_of_the_picture() {
    let data = encode(blocks(&[&[RED, GREEN, BLUE]], 8), ImageFormat::Png);
    let shown = Shown::new(&data, target(48, 48, Mode::Fit));
    for (x, color) in [(4, RED), (24, GREEN), (44, BLUE)] {
        shown.near(x, 24, color, 1);
        shown.near(x, 8, BACK, 0);
        shown.near(x, 40, BACK, 0);
    }
}

#[test]
fn fill_shows_the_middle_and_leaves_no_margin() {
    let row: &[&[[u8; 3]]] = &[&[RED, GREEN, BLUE]];
    let column: &[&[[u8; 3]]] = &[&[RED], &[GREEN], &[BLUE]];
    for rows in [row, column] {
        // At its own size, the crop is exactly the middle block.
        let data = encode(blocks(rows, 8), ImageFormat::Png);
        Shown::new(&data, target(8, 8, Mode::Fill)).all(|_, _| GREEN);
        // Larger and smaller. Pixels near the edge may blend with the parts cut off.
        for (side, out) in [(16, 32), (32, 16)] {
            let data = encode(blocks(rows, side), ImageFormat::Png);
            let shown = Shown::new(&data, target(out, out, Mode::Fill));
            for y in out / 4..out * 3 / 4 {
                for x in out / 4..out * 3 / 4 {
                    shown.near(x, y, GREEN, 1);
                }
            }
            for (x, y) in [(0, 0), (out - 1, 0), (0, out - 1), (out - 1, out - 1)] {
                assert_ne!(shown.at(x, y), BACK, "a margin at ({x}, {y})");
            }
        }
    }
}

#[test]
fn fill_cuts_the_same_amount_from_both_sides() {
    // The crop shows half of each outer block.
    let data = encode(blocks(&[&[RED, GREEN, BLUE]], 8), ImageFormat::Png);
    Shown::new(&data, target(16, 8, Mode::Fill)).all(|x, _| match x {
        0..4 => RED,
        4..12 => GREEN,
        _ => BLUE,
    });
}

#[test]
fn stretch_reaches_every_edge_and_ignores_the_shape() {
    let data = encode(
        blocks(&[&[RED, GREEN], &[BLUE, WHITE]], 32),
        ImageFormat::Png,
    );
    for (width, height) in [(256, 32), (32, 256), (32, 16)] {
        let shown = Shown::new(&data, target(width, height, Mode::Stretch));
        let (right, bottom) = (width - 1, height - 1);
        for (x, y, color) in [
            (0, 0, RED),
            (right, 0, GREEN),
            (0, bottom, BLUE),
            (right, bottom, WHITE),
        ] {
            shown.near(x, y, color, 1);
        }
        // Each color still has a quarter of the picture.
        shown.near(width / 4, height / 4, RED, 1);
        shown.near(width * 3 / 4, height / 4, GREEN, 1);
        shown.near(width / 4, height * 3 / 4, BLUE, 1);
        shown.near(width * 3 / 4, height * 3 / 4, WHITE, 1);
    }
}

#[test]
fn transparency_shows_the_background_color() {
    let half = |a: u8, b: u8| ((u32::from(a) * 128 + u32::from(b) * 127 + 127) / 255) as u8;
    let mixed = std::array::from_fn(|i| half(RED[i], BACK[i]));
    for format in [ImageFormat::Png, ImageFormat::WebP] {
        for (alpha, color) in [(0, BACK), (128, mixed), (255, RED)] {
            let pixel = Rgba([RED[0], RED[1], RED[2], alpha]);
            let data = encode(RgbaImage::from_pixel(4, 4, pixel), format);
            Shown::new(&data, target(4, 4, Mode::Exact)).all(|_, _| color);
            for mode in [Mode::Fit, Mode::Fill, Mode::Stretch] {
                for side in [2, 9] {
                    Shown::new(&data, target(side, side, mode)).all(|_, _| color);
                }
            }
        }
    }
}

#[test]
fn hidden_colors_do_not_leak_when_the_size_changes() {
    // Green is there in the file, but fully transparent.
    let picture = RgbaImage::from_fn(16, 16, |x, _| {
        if x < 8 {
            Rgba([0, 255, 0, 0])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let data = encode(picture, ImageFormat::Png);
    for mode in [Mode::Fit, Mode::Fill, Mode::Stretch] {
        for side in [5, 40] {
            let black = Target {
                color: [0; 3],
                ..target(side, side, mode)
            };
            let shown = Shown::new(&data, black);
            for x in 0..side {
                assert!(shown.at(x, side / 2)[1] <= 1, "green at {x} of {side}");
            }
        }
    }
}

#[test]
fn damaged_and_unknown_files_are_refused() {
    let picture = blocks(&[&[RED, GREEN], &[BLUE, WHITE]], 8);
    let mut files = vec![
        Vec::new(),
        b"not a picture".to_vec(),
        vec![0; 4096],
        b"GIF89a\x01\0\x01\0\0\0\0;".to_vec(),
        b"P6\n16 16\n255\n".to_vec(),
        b"P6\n0 16\n255\n".to_vec(),
    ];
    for format in FORMATS {
        // Only the start of the file, which names the format.
        files.push(encode(picture.clone(), format)[..12].to_vec());
    }
    for format in [ImageFormat::Png, ImageFormat::WebP, ImageFormat::Pnm] {
        let mut data = encode(picture.clone(), format);
        data.truncate(data.len() * 2 / 3);
        files.push(data);
    }
    let mut data = encode(picture, ImageFormat::Png);
    data[20] ^= 1; // The width no longer matches its checksum.
    files.push(data);
    for (i, data) in files.iter().enumerate() {
        for mode in MODES {
            assert!(
                render(data, target(16, 16, mode)).is_err(),
                "file {i} was accepted"
            );
        }
    }
}

#[test]
fn a_file_that_claims_a_huge_picture_is_refused() {
    // Each claims billions of pixels in a few bytes.
    let mut jpeg = encode(blocks(&[&[RED]], 8), ImageFormat::Jpeg);
    let frame = jpeg
        .windows(2)
        .position(|marker| marker == [0xff, 0xc0])
        .unwrap();
    jpeg[frame + 5..frame + 9].fill(0xff);
    let ppm = b"P6\n60000 60000\n255\n\0\0\0".to_vec();
    for data in [jpeg, ppm] {
        for mode in MODES {
            assert!(render(&data, target(16, 16, mode)).is_err());
        }
    }
}

#[test]
fn impossible_outputs_are_refused() {
    let data = encode(blocks(&[&[RED]], 4), ImageFormat::Png);
    for (width, height) in [
        (0, 4),
        (4, 0),
        (0, 0),
        (16_385, 1),
        (1, 16_385),
        (16_384, 16_384),
        (u32::MAX, u32::MAX),
    ] {
        for mode in MODES {
            assert!(
                render(&data, target(width, height, mode)).is_err(),
                "{width}x{height}"
            );
        }
    }
}

#[test]
fn very_thin_pictures_do_not_panic() {
    for (width, height) in [(4000, 1), (1, 4000)] {
        let picture = RgbImage::from_pixel(width, height, Rgb(RED));
        let data = encode(picture, ImageFormat::Png);
        for mode in [Mode::Fit, Mode::Fill, Mode::Stretch] {
            // Refusing is also fine. A picture must still be whole.
            if render(&data, target(16, 16, mode)).is_ok() {
                Shown::new(&data, target(16, 16, mode));
            }
        }
    }
}
