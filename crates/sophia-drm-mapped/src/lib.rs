//! A private linear XR24 dumb framebuffer with one writable CPU mapping.
use drm::{
    buffer::{Buffer, DrmFourcc},
    control::{Device, dumbbuffer::DumbBuffer, framebuffer},
};
use std::{io, os::fd::AsFd, sync::Arc};

#[derive(Debug)]
pub struct MappedFramebuffer<D: Device> {
    device: Arc<D>,
    buffer: DumbBuffer,
    fb: framebuffer::Handle,
    mapping: Option<memmap2::MmapMut>,
}
impl<D: Device> MappedFramebuffer<D> {
    pub fn new(device: Arc<D>, width: u32, height: u32) -> io::Result<Self> {
        let buffer = device.create_dumb_buffer((width, height), DrmFourcc::Xrgb8888, 32)?;
        let result = (|| {
            let pitch = buffer.pitch() as usize;
            let len = pitch
                .checked_mul(height as usize)
                .filter(|_| u64::from(width) * 4 <= pitch as u64)
                .ok_or(io::ErrorKind::InvalidData)?;
            let offset =
                drm_ffi::mode::dumbbuffer::map(device.as_fd(), buffer.handle().into(), 0, 0)?
                    .offset;
            // SAFETY: this GEM object was freshly allocated on our device. The mapping
            // covers its returned stride and height, and is unmapped before BO destruction.
            let map = unsafe {
                memmap2::MmapOptions::new()
                    .offset(offset)
                    .len(len)
                    .map_mut(device.as_fd().as_raw_fd())?
            };
            let fb = device.add_framebuffer(&buffer, 24, 32)?;
            Ok((fb, map))
        })();
        let (fb, map) = match result {
            Ok(pair) => pair,
            Err(e) => {
                device.destroy_dumb_buffer(buffer)?;
                return Err(e);
            }
        };
        Ok(Self {
            device,
            buffer,
            fb,
            mapping: Some(map),
        })
    }
    pub fn id(&self) -> framebuffer::Handle {
        self.fb
    }
    pub fn buffer(&self) -> &DumbBuffer {
        &self.buffer
    }
    pub fn pixels(&mut self) -> &mut [u8] {
        self.mapping.as_mut().expect("mapping lives until drop")
    }
}
use std::os::fd::AsRawFd;
impl<D: Device> Drop for MappedFramebuffer<D> {
    fn drop(&mut self) {
        drop(self.mapping.take());
        if let Err(e) = self.device.destroy_framebuffer(self.fb) {
            tracing::error!("mapped framebuffer removal failed: {e}");
        }
        if let Err(e) = self.device.destroy_dumb_buffer(self.buffer) {
            tracing::error!("mapped dumb buffer destruction failed: {e}");
        }
    }
}
