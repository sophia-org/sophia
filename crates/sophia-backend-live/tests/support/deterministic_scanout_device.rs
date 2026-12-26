//! A KMS device that answers every request with one fixed output and accepts
//! every commit: the device boundary of the combined accept controls (G3-4).

use crate::prelude::*;

#[derive(Debug)]
pub(super) struct DeterministicPrimaryPlaneScanoutDevice {
    selection: DeterministicKmsSelectionDevice,
    properties: DeterministicPropertyLookupDevice,
    resources: DeterministicPrimaryPlaneResourceDevice,
}

impl DeterministicPrimaryPlaneScanoutDevice {
    pub(super) fn ready() -> Self {
        Self {
            selection: DeterministicKmsSelectionDevice::ready(),
            properties: DeterministicPropertyLookupDevice::ready(),
            resources: DeterministicPrimaryPlaneResourceDevice,
        }
    }

    /// G3-5d d-2b2: `ready` with its one connector mode at `size`, so a
    /// fixture whose output is not the deterministic size can match it.
    pub(super) fn sized(size: Size) -> Self {
        Self {
            selection: DeterministicKmsSelectionDevice { size },
            ..Self::ready()
        }
    }
}

impl LibdrmNativeKmsSelectionDevice for DeterministicPrimaryPlaneScanoutDevice {
    fn connector_handles(&self) -> std::io::Result<Vec<drm::control::connector::Handle>> {
        self.selection.connector_handles()
    }

    fn crtc_handles(&self) -> std::io::Result<Vec<drm::control::crtc::Handle>> {
        self.selection.crtc_handles()
    }

    fn connector_snapshot(
        &self,
        connector: drm::control::connector::Handle,
    ) -> std::io::Result<LibdrmNativeConnectorSnapshot> {
        self.selection.connector_snapshot(connector)
    }

    fn encoder_snapshot(
        &self,
        encoder: drm::control::encoder::Handle,
    ) -> std::io::Result<LibdrmNativeEncoderSnapshot> {
        self.selection.encoder_snapshot(encoder)
    }

    fn plane_handles(&self) -> std::io::Result<Vec<drm::control::plane::Handle>> {
        self.selection.plane_handles()
    }

    fn plane_snapshot(
        &self,
        plane: drm::control::plane::Handle,
    ) -> std::io::Result<LibdrmNativePlaneSnapshot> {
        self.selection.plane_snapshot(plane)
    }

    fn plane_type(
        &self,
        plane: drm::control::plane::Handle,
    ) -> std::io::Result<Option<drm::control::PlaneType>> {
        self.selection.plane_type(plane)
    }
}

impl LibdrmNativePropertyLookupDevice for DeterministicPrimaryPlaneScanoutDevice {
    fn connector_property_handles(
        &self,
        connector: drm::control::connector::Handle,
    ) -> std::io::Result<LibdrmNativePropertyHandleSet> {
        self.properties.connector_property_handles(connector)
    }

    fn crtc_property_handles(
        &self,
        crtc: drm::control::crtc::Handle,
    ) -> std::io::Result<LibdrmNativePropertyHandleSet> {
        self.properties.crtc_property_handles(crtc)
    }

    fn plane_property_handles(
        &self,
        plane: drm::control::plane::Handle,
    ) -> std::io::Result<LibdrmNativePropertyHandleSet> {
        self.properties.plane_property_handles(plane)
    }
}

impl LibdrmNativePrimaryPlaneResourceDevice for DeterministicPrimaryPlaneScanoutDevice {
    fn create_mode_blob_for_selection(
        &self,
        selection: LibdrmNativePrimaryPlaneSelection,
    ) -> std::io::Result<u64> {
        self.resources.create_mode_blob_for_selection(selection)
    }

    fn create_mode_blob(&self, mode: drm::control::Mode) -> std::io::Result<u64> {
        self.resources.create_mode_blob(mode)
    }

    fn add_scanout_framebuffer_with_modifiers<B>(
        &self,
        buffer: &B,
    ) -> std::io::Result<drm::control::framebuffer::Handle>
    where
        B: drm::buffer::PlanarBuffer + ?Sized,
    {
        self.resources
            .add_scanout_framebuffer_with_modifiers(buffer)
    }

    fn add_scanout_framebuffer_without_modifiers<B>(
        &self,
        buffer: &B,
    ) -> std::io::Result<drm::control::framebuffer::Handle>
    where
        B: drm::buffer::PlanarBuffer + ?Sized,
    {
        self.resources
            .add_scanout_framebuffer_without_modifiers(buffer)
    }

    fn add_legacy_scanout_framebuffer<B>(
        &self,
        buffer: &B,
        depth: u32,
        bpp: u32,
    ) -> std::io::Result<drm::control::framebuffer::Handle>
    where
        B: drm::buffer::Buffer + ?Sized,
    {
        self.resources
            .add_legacy_scanout_framebuffer(buffer, depth, bpp)
    }

    fn destroy_scanout_framebuffer(
        &self,
        framebuffer: drm::control::framebuffer::Handle,
    ) -> std::io::Result<()> {
        self.resources.destroy_scanout_framebuffer(framebuffer)
    }

    fn destroy_mode_blob(&self, mode_blob: u64) -> std::io::Result<()> {
        self.resources.destroy_mode_blob(mode_blob)
    }
}

impl LibdrmNativeAtomicCommitDevice for DeterministicPrimaryPlaneScanoutDevice {
    fn submit_atomic_commit(
        &self,
        _flags: drm::control::AtomicCommitFlags,
        _request: drm::control::atomic::AtomicModeReq,
    ) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
struct DeterministicKmsSelectionDevice {
    size: Size,
}

impl DeterministicKmsSelectionDevice {
    fn ready() -> Self {
        Self {
            size: HeadlessOutput::deterministic().size,
        }
    }
}

impl LibdrmNativeKmsSelectionDevice for DeterministicKmsSelectionDevice {
    fn connector_handles(&self) -> std::io::Result<Vec<drm::control::connector::Handle>> {
        Ok(vec![connector_handle()])
    }

    fn crtc_handles(&self) -> std::io::Result<Vec<drm::control::crtc::Handle>> {
        Ok(vec![crtc_handle()])
    }

    fn connector_snapshot(
        &self,
        _connector: drm::control::connector::Handle,
    ) -> std::io::Result<LibdrmNativeConnectorSnapshot> {
        Ok(LibdrmNativeConnectorSnapshot::new(
            true,
            Some(encoder_handle()),
            [encoder_handle()],
            Some(self.size),
        ))
    }

    fn encoder_snapshot(
        &self,
        _encoder: drm::control::encoder::Handle,
    ) -> std::io::Result<LibdrmNativeEncoderSnapshot> {
        Ok(LibdrmNativeEncoderSnapshot::new(
            Some(crtc_handle()),
            [crtc_handle()],
        ))
    }

    fn plane_handles(&self) -> std::io::Result<Vec<drm::control::plane::Handle>> {
        Ok(vec![plane_handle()])
    }

    fn plane_snapshot(
        &self,
        _plane: drm::control::plane::Handle,
    ) -> std::io::Result<LibdrmNativePlaneSnapshot> {
        Ok(LibdrmNativePlaneSnapshot::new([crtc_handle()]))
    }

    fn plane_type(
        &self,
        _plane: drm::control::plane::Handle,
    ) -> std::io::Result<Option<drm::control::PlaneType>> {
        Ok(Some(drm::control::PlaneType::Primary))
    }
}

#[derive(Debug)]
struct DeterministicPropertyLookupDevice;

impl DeterministicPropertyLookupDevice {
    fn ready() -> Self {
        Self
    }
}

impl LibdrmNativePropertyLookupDevice for DeterministicPropertyLookupDevice {
    fn connector_property_handles(
        &self,
        _connector: drm::control::connector::Handle,
    ) -> std::io::Result<LibdrmNativePropertyHandleSet> {
        Ok(LibdrmNativePropertyHandleSet::new([(
            "CRTC_ID",
            property_handle(101),
        )]))
    }

    fn crtc_property_handles(
        &self,
        _crtc: drm::control::crtc::Handle,
    ) -> std::io::Result<LibdrmNativePropertyHandleSet> {
        Ok(LibdrmNativePropertyHandleSet::new([
            ("MODE_ID", property_handle(102)),
            ("ACTIVE", property_handle(103)),
        ]))
    }

    fn plane_property_handles(
        &self,
        _plane: drm::control::plane::Handle,
    ) -> std::io::Result<LibdrmNativePropertyHandleSet> {
        Ok(LibdrmNativePropertyHandleSet::new([
            ("FB_ID", property_handle(104)),
            ("CRTC_ID", property_handle(105)),
            ("SRC_X", property_handle(106)),
            ("SRC_Y", property_handle(107)),
            ("SRC_W", property_handle(108)),
            ("SRC_H", property_handle(109)),
            ("CRTC_X", property_handle(110)),
            ("CRTC_Y", property_handle(111)),
            ("CRTC_W", property_handle(112)),
            ("CRTC_H", property_handle(113)),
            ("IN_FORMATS", property_handle(114)),
        ]))
    }
}

#[derive(Debug)]
struct DeterministicPrimaryPlaneResourceDevice;

impl LibdrmNativePrimaryPlaneResourceDevice for DeterministicPrimaryPlaneResourceDevice {
    fn create_mode_blob_for_selection(
        &self,
        _selection: LibdrmNativePrimaryPlaneSelection,
    ) -> std::io::Result<u64> {
        Ok(15)
    }

    fn create_mode_blob(&self, _mode: drm::control::Mode) -> std::io::Result<u64> {
        Ok(15)
    }

    fn add_scanout_framebuffer_with_modifiers<B>(
        &self,
        _buffer: &B,
    ) -> std::io::Result<drm::control::framebuffer::Handle>
    where
        B: drm::buffer::PlanarBuffer + ?Sized,
    {
        Ok(framebuffer_handle())
    }

    fn add_scanout_framebuffer_without_modifiers<B>(
        &self,
        _buffer: &B,
    ) -> std::io::Result<drm::control::framebuffer::Handle>
    where
        B: drm::buffer::PlanarBuffer + ?Sized,
    {
        Ok(framebuffer_handle())
    }

    fn add_legacy_scanout_framebuffer<B>(
        &self,
        _buffer: &B,
        _depth: u32,
        _bpp: u32,
    ) -> std::io::Result<drm::control::framebuffer::Handle>
    where
        B: drm::buffer::Buffer + ?Sized,
    {
        Ok(framebuffer_handle())
    }

    fn destroy_scanout_framebuffer(
        &self,
        _framebuffer: drm::control::framebuffer::Handle,
    ) -> std::io::Result<()> {
        Ok(())
    }

    fn destroy_mode_blob(&self, _mode_blob: u64) -> std::io::Result<()> {
        Ok(())
    }
}

fn property_handle(raw: u32) -> drm::control::property::Handle {
    drm::control::from_u32(raw).expect("deterministic property handle should be nonzero")
}

fn connector_handle() -> drm::control::connector::Handle {
    drm::control::from_u32(11).expect("deterministic connector handle should be nonzero")
}

fn crtc_handle() -> drm::control::crtc::Handle {
    drm::control::from_u32(12).expect("deterministic crtc handle should be nonzero")
}

fn encoder_handle() -> drm::control::encoder::Handle {
    drm::control::from_u32(16).expect("deterministic encoder handle should be nonzero")
}

fn plane_handle() -> drm::control::plane::Handle {
    drm::control::from_u32(13).expect("deterministic plane handle should be nonzero")
}

fn framebuffer_handle() -> drm::control::framebuffer::Handle {
    drm::control::from_u32(14).expect("deterministic framebuffer handle should be nonzero")
}
