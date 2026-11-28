//! One-frame live overlay qualification. The ordinary renderer supplies the fallback primary.
use crate::{
    LibdrmNativeCursorPlacement as Placement, LibdrmNativeCursorPlanePropertyHandles as Properties,
    LibdrmNativePrimaryPlaneSelection as Selection,
    LibdrmNativeValidationFramebuffer as Framebuffer, LiveNativeFrameIdentity,
    RealAtomicScanoutCard as Card,
};
use drm::{
    buffer::Buffer,
    control::{
        Device, atomic::AtomicModeReq, crtc, dumbbuffer::DumbBuffer, framebuffer, plane, property,
    },
};
use sophia_protocol::Rect;
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Debug)]
pub(crate) struct Plane {
    pub(crate) primary: plane::Handle,
    pub(crate) crtc: crtc::Handle,
    overlay: plane::Handle,
    props: Properties,
    active: AtomicBool,
}

impl Plane {
    pub(crate) fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    fn set(&self, req: &mut AtomicModeReq, placement: Option<Placement>) {
        crate::add_cursor_plane_properties(req, self.overlay, self.crtc, self.props, placement);
    }
    pub(crate) fn remove_from(&self, req: &mut AtomicModeReq) {
        self.set(req, None);
    }
    pub(crate) fn removed(&self) {
        self.active.store(false, Ordering::Release);
    }
}

#[derive(Default, Debug)]
pub(crate) struct Trial {
    pub(crate) plane: Option<Arc<Plane>>,
    pub(crate) pending: Option<PanelBuffers>,
}

#[derive(Debug)]
pub(crate) enum Flip {
    Show {
        plane: Arc<Plane>,
        primary: framebuffer::Handle,
        panel: Placement,
        frame: u64,
    },
    Remove {
        plane: Arc<Plane>,
        frame: Option<u64>,
    },
}

impl Flip {
    pub(crate) fn commit<T>(
        &self,
        req: AtomicModeReq,
        primary_fb: property::Handle,
        mut submit: impl FnMut(AtomicModeReq) -> io::Result<T>,
    ) -> io::Result<T> {
        match self {
            Self::Show {
                plane,
                primary,
                panel,
                frame,
            } => {
                let mut candidate = req.clone();
                candidate.add_property(
                    plane.primary,
                    primary_fb,
                    property::Value::Framebuffer(Some(*primary)),
                );
                plane.set(&mut candidate, Some(*panel));
                match submit(candidate) {
                    Ok(receipt) => {
                        plane.active.store(true, Ordering::Release);
                        tracing::info!("sophia_panel_flip outcome=submitted frame={frame}");
                        Ok(receipt)
                    }
                    Err(e) => {
                        tracing::warn!("sophia_panel_flip outcome=refused frame={frame} error={e}");
                        submit(req)
                    }
                }
            }
            Self::Remove { plane, frame } => {
                let mut replacement = req;
                plane.remove_from(&mut replacement);
                let receipt = submit(replacement)?;
                plane.removed();
                tracing::info!(
                    "sophia_panel_flip outcome=removal_submitted frame={}",
                    frame.unwrap_or(0)
                );
                Ok(receipt)
            }
        }
    }
}

// The same DRM file owns AddFB, mappings and retirement. Partial construction also releases both objects.
#[derive(Debug)]
struct OwnedFramebuffer {
    card: Arc<Card>,
    fb: Option<Framebuffer<DumbBuffer>>,
}

impl OwnedFramebuffer {
    fn new(card: &Arc<Card>, width: u32, height: u32) -> io::Result<Self> {
        let fb = Framebuffer::allocate(card.as_ref(), width, height)?;
        Ok(Self {
            card: card.clone(),
            fb: Some(fb),
        })
    }

    fn fill(&mut self, image: Option<(&[u8], usize)>) -> io::Result<()> {
        let fb = self.fb.as_mut().expect("owned framebuffer");
        let size = fb.size();
        let buffer = fb.buffer_mut();
        let pitch = buffer.pitch() as usize;
        let row = size.width as usize * 4;
        let height = size.height as usize;
        let mut map = self.card.map_dumb_buffer(buffer)?;
        if pitch < row || map.len() / pitch < height {
            return Err(io::Error::other("short mapped XR24 framebuffer"));
        }
        if let Some((bytes, stride)) = image {
            if stride < row || bytes.len() / stride < height {
                return Err(io::Error::other("short panel source"));
            }
            for (dst, src) in map
                .chunks_exact_mut(pitch)
                .zip(bytes.chunks_exact(stride))
                .take(height)
            {
                dst[..row].copy_from_slice(&src[..row]);
            }
        } else {
            map.fill(0);
        }
        Ok(())
    }
    fn id(&self) -> framebuffer::Handle {
        self.fb.as_ref().expect("owned framebuffer").framebuffer()
    }
}

impl Drop for OwnedFramebuffer {
    fn drop(&mut self) {
        if let Some(fb) = self.fb.take()
            && let Err(e) = fb.release(self.card.as_ref())
        {
            tracing::error!("sophia_panel_flip outcome=release_failed error={e}");
        }
    }
}

#[derive(Debug)]
pub(crate) struct PanelBuffers {
    pub(crate) plane: Arc<Plane>,
    pub(crate) identity: LiveNativeFrameIdentity,
    black: OwnedFramebuffer,
    strip: OwnedFramebuffer,
    rect: Rect,
}

impl PanelBuffers {
    pub(crate) fn allocate(
        card: &Card,
        selected: Selection,
        id: u32,
        identity: LiveNativeFrameIdentity,
        rect: Rect,
        bytes: &[u8],
        stride: usize,
    ) -> io::Result<Self> {
        let overlay =
            drm::control::from_u32(id).ok_or_else(|| io::Error::other("zero overlay ID"))?;
        let plane = card.get_plane(overlay)?;
        if plane.crtc().is_some() || plane.framebuffer().is_some() {
            return Err(io::Error::other("overlay already in use"));
        }
        let props = crate::discover_cursor_plane_properties(card, overlay)
            .ok_or_else(|| io::Error::other("overlay lacks placement properties"))?;
        let card = Arc::new(card.try_clone()?);
        let mut black = OwnedFramebuffer::new(
            &card,
            selected.size.width as u32,
            selected.size.height as u32,
        )?;
        black.fill(None)?;
        let mut strip = OwnedFramebuffer::new(&card, rect.width as u32, rect.height as u32)?;
        strip.fill(Some((bytes, stride)))?;
        Ok(Self {
            plane: Arc::new(Plane {
                crtc: selected.crtc,
                primary: selected.plane,
                overlay,
                props,
                active: AtomicBool::new(false),
            }),
            identity,
            black,
            strip,
            rect,
        })
    }
    pub(crate) fn attach(&self) -> Flip {
        Flip::Show {
            plane: self.plane.clone(),
            primary: self.black.id(),
            frame: self.identity.frame(),
            panel: Placement {
                framebuffer: self.strip.id(),
                x: self.rect.x,
                y: self.rect.y,
                width: self.rect.width as u32,
                height: self.rect.height as u32,
            },
        }
    }
    // Teardown without a successor must leave the black primary covering the head.
    pub(crate) fn hide_before_release(&self) -> io::Result<()> {
        if self.plane.active() {
            let card = &self.black.card;
            let actual = card.get_plane(self.plane.overlay)?;
            if actual.framebuffer() == Some(self.strip.id())
                && actual.crtc() == Some(self.plane.crtc)
            {
                let mut request = AtomicModeReq::new();
                self.plane.remove_from(&mut request);
                card.atomic_commit(drm::control::AtomicCommitFlags::empty(), request)?;
            }
            self.plane.removed();
        }
        Ok(())
    }
    pub(crate) fn readback(&self, phase: &str) {
        let card = &self.black.card;
        let observed = card.get_plane(self.plane.overlay).and_then(|overlay| {
            let primary = card.get_plane(self.plane.primary)?;
            Ok((overlay.crtc(), overlay.framebuffer(), primary.framebuffer()))
        });
        let (attached, detached) = match observed {
            Ok((crtc, overlay, primary)) => (
                crtc == Some(self.plane.crtc)
                    && overlay == Some(self.strip.id())
                    && primary == Some(self.black.id()),
                crtc.is_none()
                    && overlay.is_none()
                    && primary.is_some()
                    && primary != Some(self.black.id()),
            ),
            Err(_) => (false, false),
        };
        tracing::info!(
            "sophia_panel_flip outcome=readback phase={phase} frame={} attached={attached} detached={detached}",
            self.identity.frame()
        );
    }
}
impl Drop for PanelBuffers {
    fn drop(&mut self) {
        if let Err(e) = self.hide_before_release() {
            tracing::error!("sophia_panel_flip outcome=teardown_failed error={e}");
        }
        self.readback("retirement");
    }
}

pub(crate) struct TopologyReplacement<'a> {
    pub(crate) card: &'a Card,
    pub(crate) plane: &'a Plane,
}

impl crate::LibdrmNativeAtomicCommitDevice for TopologyReplacement<'_> {
    fn submit_atomic_commit(
        &self,
        flags: drm::control::AtomicCommitFlags,
        mut req: AtomicModeReq,
    ) -> io::Result<()> {
        self.plane.remove_from(&mut req);
        self.card.atomic_commit(flags, req)?;
        self.plane.removed();
        Ok(())
    }
}

#[path = "../../tests/support/panel_flip.rs"]
mod tests;
