//! Open a single regular file off the owner thread. The portable renderer
//! has no access to the filesystem or display.
use rustix::fs::OFlags;
use sophia_backend_live::{LiveBackgroundImage, LiveBackgroundReservation};
use sophia_runtime::CpuPixelValidation;
use std::{fs::OpenOptions, os::unix::fs::OpenOptionsExt, path::Path, sync::Arc};

use sophia_config::WallpaperMode;
use sophia_wallpaper::{Mode, Target};

/// Runs on the bounded worker. The reservation supplies the only allowed size.
/// An error drops the reservation, which refunds it.
pub(super) fn load(
    path: &Path,
    reservation: LiveBackgroundReservation,
    mode: WallpaperMode,
    color: [u8; 3],
) -> Result<Arc<LiveBackgroundImage>, &'static str> {
    let size = reservation.size();
    // NONBLOCK keeps a FIFO from holding the worker before the type check.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|_| "ppm-open")?;
    let metadata = file.metadata().map_err(|_| "ppm-read")?;
    if !metadata.is_file() {
        return Err("ppm-not-regular");
    }
    let target = Target {
        width: size.width.try_into().map_err(|_| "target-size")?,
        height: size.height.try_into().map_err(|_| "target-size")?,
        mode: match mode {
            WallpaperMode::Exact => Mode::Exact,
            WallpaperMode::Fit => Mode::Fit,
            WallpaperMode::Fill => Mode::Fill,
            WallpaperMode::Stretch => Mode::Stretch,
        },
        color,
    };
    let pixels = sophia_wallpaper::render_from(file, metadata.len(), target)?;
    let mut check =
        CpuPixelValidation::from_owned(pixels.into_boxed_slice()).map_err(|_| "ppm-pixels")?;
    while !check.step().map_err(|_| "ppm-pixels")? {}
    reservation
        .finish(check.finish().map_err(|_| "ppm-pixels")?)
        .map_err(|_| "ppm-reservation")
}

#[path = "../../../tests/support/background_ppm.rs"]
mod tests;
