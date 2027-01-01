#![cfg(test)]

use super::*;
const HEADER_MAX: usize = 4096;
const CHUNK: usize = 60 * 1024;
use sophia_engine::{BackgroundPixels, CompositorRgb8};
use sophia_protocol::Size;
use sophia_runtime::image_budget::ImageBudget;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "sophia-background-ppm-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, bytes: &[u8]) -> PathBuf {
        let path = self.0.join("image.ppm");
        fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn size(width: i32, height: i32) -> Size {
    Size { width, height }
}

fn load_path(path: &Path, size: Size) -> Result<Vec<u8>, &'static str> {
    // Room for this image and nothing else.
    let charge = size.width as u64 * size.height as u64 * 4;
    let budget = ImageBudget::new(charge);
    let reservation = LiveBackgroundImage::reserve(&budget, size).unwrap();
    let result = load(path, reservation, WallpaperMode::Exact, [0; 3]);
    let color = CompositorRgb8 {
        red: 1,
        green: 2,
        blue: 3,
    };
    // A loaded image keeps its charge. A refusal gives all of it back, so the
    // solid fallback fits.
    assert_eq!(budget.used(), if result.is_ok() { charge } else { 0 });
    assert_eq!(
        LiveBackgroundImage::solid(&budget, color).is_err(),
        result.is_ok()
    );
    let bytes = result.map(|image| {
        assert_eq!(image.size(), size);
        image.bytes().to_vec()
    });
    assert_eq!(budget.used(), 0);
    bytes
}

fn load_bytes(bytes: &[u8], size: Size) -> Result<Vec<u8>, &'static str> {
    load_path(&Folder::new().file(bytes), size)
}

fn with_samples(header: &[u8], samples: &[u8]) -> Vec<u8> {
    [header, samples].concat()
}

#[test]
fn converts_rgb_to_opaque_bgra() {
    let file = with_samples(b"P6\n2 1\n255\n", &[1, 2, 3, 250, 251, 252]);
    assert_eq!(
        load_bytes(&file, size(2, 1)).unwrap(),
        [3, 2, 1, 255, 252, 251, 250, 255]
    );
}

#[test]
fn keeps_every_sample_across_read_boundaries() {
    // More than two chunks, and neither the header nor a row ends on one.
    let (width, height) = (211, 233);
    let samples: Vec<u8> = (0..width * height * 3).map(|i| (i % 251) as u8).collect();
    assert!(samples.len() > 2 * CHUNK);
    let file = with_samples(format!("P6 {width} {height} 255\n").as_bytes(), &samples);
    let expected: Vec<u8> = samples
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[r, g, b]| [b, g, r, 255])
        .collect();
    assert!(load_bytes(&file, size(width, height)).unwrap() == expected);
}

#[test]
fn accepts_comments_and_each_kind_of_whitespace() {
    for header in [
        &b"P6 1 1 255 "[..],
        b"P6\t1\r1\n255\r",
        b"P6#made by hand\n1 1 255\n",
        b"P6\n# one\n# 9 9 9\n1 # width\n1#height\r255\n",
        b"P6\n1 1\n255# the line end of this comment starts the samples\n",
        b"P6 0001 1 0255\n",
    ] {
        let file = with_samples(header, &[7, 8, 9]);
        assert_eq!(
            load_bytes(&file, size(1, 1)),
            Ok(vec![9, 8, 7, 255]),
            "{}",
            String::from_utf8_lossy(header)
        );
    }
}

#[test]
fn first_samples_may_look_like_whitespace_or_a_comment() {
    for first in *b" \t\r\n#0" {
        let file = with_samples(b"P6\n1 1\n255\n", &[first, first, b'\n']);
        assert_eq!(
            load_bytes(&file, size(1, 1)),
            Ok(vec![b'\n', first, first, 255])
        );
    }
}

#[test]
fn refuses_other_formats_and_broken_headers() {
    for header in [
        &b"P3\n1 1\n255\n"[..],
        b"P5\n1 1\n255\n",
        b"\x89PNG\r\n\x1a\n",
        b" P6\n1 1\n255\n",
        b"P61 1 255\n",
        b"P6\n1 1\n254\n",
        b"P6\n1 1\n65535\n",
        b"P6\n-1 1\n255\n",
        b"P6\n1x1\n255\n",
        b"P6\n1 1\n255x",
        b"P6\n4294967296 1\n255\n",
    ] {
        let file = with_samples(header, &[7, 8, 9]);
        assert_eq!(
            load_bytes(&file, size(1, 1)),
            Err(if header.starts_with(b"P6") {
                "ppm-format"
            } else if header.starts_with(b"\x89PNG") {
                "image-decode"
            } else {
                "image-format"
            }),
            "{}",
            String::from_utf8_lossy(header)
        );
    }
}

#[test]
fn header_may_fill_4096_bytes_and_no_more() {
    let padded = |length: usize| {
        let mut header = b"P6\n#".to_vec();
        header.resize(length - 9, b'x');
        header.extend_from_slice(b"\n1 1 255\n");
        assert_eq!(header.len(), length);
        with_samples(&header, &[7, 8, 9])
    };
    assert_eq!(
        load_bytes(&padded(HEADER_MAX), size(1, 1)),
        Ok(vec![9, 8, 7, 255])
    );
    assert_eq!(
        load_bytes(&padded(HEADER_MAX + 1), size(1, 1)),
        Err("ppm-header-too-long")
    );
}

#[test]
fn refuses_other_dimensions() {
    let file = with_samples(b"P6\n2 1\n255\n", &[0; 6]);
    // The last one has the same byte count.
    for other in [size(1, 1), size(3, 1), size(2, 2), size(1, 2)] {
        assert_eq!(load_bytes(&file, other), Err("ppm-size"));
    }
    let huge = b"P6\n4294967295 4294967295\n255\n";
    assert_eq!(load_bytes(huge, size(1, 1)), Err("ppm-size"));
}

#[test]
fn refuses_truncated_and_trailing_data() {
    let whole = with_samples(b"P6\n2 1\n255\n", &[1, 2, 3, 4, 5, 6]);
    assert!(load_bytes(&whole, size(2, 1)).is_ok());
    // Two bytes or more still have the magic number.
    for length in 2..whole.len() {
        assert_eq!(
            load_bytes(&whole[..length], size(2, 1)),
            Err("ppm-truncated"),
            "{length} bytes"
        );
    }
    let second_image = [&whole[..], &whole[..]].concat();
    for file in [with_samples(&whole, b"\n"), second_image] {
        assert_eq!(load_bytes(&file, size(2, 1)), Err("ppm-trailing-data"));
    }
}

#[test]
fn opens_only_regular_files_and_never_waits() {
    let folder = Folder::new();
    let file = folder.file(&with_samples(b"P6\n1 1\n255\n", &[7, 8, 9]));
    let link = folder.0.join("link.ppm");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let fifo = folder.0.join("fifo.ppm");
    rustix::fs::mkfifoat(rustix::fs::CWD, &fifo, rustix::fs::Mode::RUSR).unwrap();

    let one = size(1, 1);
    assert!(load_path(&file, one).is_ok());
    assert_eq!(load_path(&link, one), Err("ppm-open"));
    assert_eq!(load_path(&folder.0.join("absent"), one), Err("ppm-open"));
    assert_eq!(load_path(&folder.0, one), Err("ppm-not-regular"));
    // No writer ever opens this FIFO, so a blocking open would hang here.
    assert_eq!(load_path(&fifo, one), Err("ppm-not-regular"));
}

#[test]
fn a_smaller_reservation_refuses_and_refunds() {
    let folder = Folder::new();
    let file = folder.file(&with_samples(b"P6\n2 1\n255\n", &[0; 6]));
    let budget = ImageBudget::new(4);
    let reservation = LiveBackgroundImage::reserve(&budget, size(1, 1)).unwrap();
    assert_eq!(
        load(&file, reservation, WallpaperMode::Exact, [0; 3]).err(),
        Some("ppm-size")
    );
    assert_eq!(budget.used(), 0);
}
