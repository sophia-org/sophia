//! Replaces the devices a worker imports client images from.

use super::*;

impl<R: RenderDeviceDiscoveryBackend> NativeGbmRenderedScanoutBufferDiscoveryExporter<R> {
    pub fn request_image_import_device_replacement(
        &self,
        generation: u64,
        devices: Vec<std::os::fd::OwnedFd>,
    ) -> std::io::Result<()> {
        self.worker
            .as_ref()
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "renderer worker is not enabled",
                )
            })?
            .request_image_import_device_replacement(generation, devices)
    }

    pub fn poll_image_import_device_replacement(&self) -> std::io::Result<Option<u64>> {
        self.worker
            .as_ref()
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "renderer worker is not enabled",
                )
            })?
            .poll_image_import_device_replacement()
    }
}
