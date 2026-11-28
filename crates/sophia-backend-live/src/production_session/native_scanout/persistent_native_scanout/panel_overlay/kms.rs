use crate::{
    LibdrmNativeKmsSelectionDevice, LibdrmNativePrimaryPlaneSelection as Selection,
    LibdrmNativeValidationFramebuffer as Framebuffer, RealAtomicScanoutCard as Card,
};
use drm::buffer::DrmFourcc;
use drm::control::{
    AtomicCommitFlags, Device, PlaneType, atomic::AtomicModeReq, framebuffer, plane,
};
use sophia_protocol::Rect;
use std::io;

fn set_plane(
    card: &Card,
    req: &mut AtomicModeReq,
    handle: plane::Handle,
    crtc: u32,
    fb: framebuffer::Handle,
    r: Rect,
) -> io::Result<()> {
    let properties = card.get_properties(handle)?.as_hashmap(card)?;
    for (key, value) in [
        ("FB_ID", u64::from(u32::from(fb))),
        ("CRTC_ID", u64::from(crtc)),
        ("SRC_X", 0),
        ("SRC_Y", 0),
        ("SRC_W", (r.width as u64) << 16),
        ("SRC_H", (r.height as u64) << 16),
        ("CRTC_X", r.x as u64),
        ("CRTC_Y", r.y as u64),
        ("CRTC_W", r.width as u64),
        ("CRTC_H", r.height as u64),
    ] {
        let prop = properties
            .get(key)
            .ok_or_else(|| io::Error::other(format!("plane lacks {key}")))?;
        req.add_raw_property(handle.into(), prop.handle(), value);
    }
    Ok(())
}

pub(super) fn validate(card: &Card, selection: Selection, panel: Rect) -> io::Result<u32> {
    let background = Rect {
        x: 0,
        y: 0,
        width: selection.size.width,
        height: selection.size.height,
    };
    let base = Framebuffer::allocate(card, background.width as u32, background.height as u32)?;
    let result = (|| {
        let strip = Framebuffer::allocate(card, panel.width as u32, panel.height as u32)?;
        let result = (|| {
            // TEST_ONLY validates plane state without reading framebuffer pixels.
            let mut req = AtomicModeReq::new();
            set_plane(
                card,
                &mut req,
                selection.plane,
                selection.crtc.into(),
                base.framebuffer(),
                background,
            )?;
            card.atomic_commit(AtomicCommitFlags::TEST_ONLY, req.clone())
                .map_err(|e| io::Error::other(format!("primary control: {e}")))?;
            let resources = card.resource_handles()?;
            let mut last = None;
            for handle in Device::plane_handles(card)? {
                let p = card.get_plane(handle)?;
                if card.plane_type(handle)? != Some(PlaneType::Overlay)
                    || p.crtc().is_some()
                    || !resources
                        .filter_crtcs(p.possible_crtcs())
                        .contains(&selection.crtc)
                    || !p.formats().contains(&(DrmFourcc::Xrgb8888 as u32))
                {
                    continue;
                }
                let mut candidate = req.clone();
                set_plane(
                    card,
                    &mut candidate,
                    handle,
                    selection.crtc.into(),
                    strip.framebuffer(),
                    panel,
                )?;
                match card.atomic_commit(AtomicCommitFlags::TEST_ONLY, candidate) {
                    Ok(()) => return Ok(u32::from(handle)),
                    Err(e) => last = Some(e),
                }
            }
            Err(last.unwrap_or_else(|| io::Error::other("no compatible unbound overlay")))
        })();
        strip.release(card)?;
        result
    })();
    base.release(card)?;
    result
}
