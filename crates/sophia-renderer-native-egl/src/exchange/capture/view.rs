//! A renderer-private import view. Weak entries on the lane cannot keep a
//! destination descriptor alive after worker retirement. Each view keeps the
//! matching generation busy, including while travelling to an output worker.
use super::{Job, Picture, ReadFence, Reading, Slot, Uncertain, Worker};
use crate::{NativeDmaBufPlane, NativeMultiPlaneDmaBufFrame, exchange::Layout};
use std::{
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

struct Plane {
    fd: OwnedFd,
    layout: Layout,
}

pub(crate) struct Targets([Arc<Plane>; 2]);

impl Targets {
    // Only the two pre-validated worker destinations enter this table.
    pub(crate) fn new(a: (BorrowedFd<'_>, Layout), b: (BorrowedFd<'_>, Layout)) -> Option<Self> {
        fn keep((fd, layout): (BorrowedFd<'_>, Layout)) -> Option<Arc<Plane>> {
            if !layout.fits(layout.bytes) {
                return None;
            }
            Some(Arc::new(Plane {
                fd: fd.try_clone_to_owned().ok()?,
                layout,
            }))
        }
        if (a.1.width, a.1.height) != (b.1.width, b.1.height) {
            return None;
        }
        Some(Self([keep(a)?, keep(b)?]))
    }
    fn get(&self, job: Job) -> Arc<Plane> {
        self.0[match job.slot {
            Slot::A => 0,
            Slot::B => 1,
        }]
        .clone()
    }
}

impl Worker {
    pub(crate) fn bind_targets(&self, targets: &Arc<Targets>) -> bool {
        self.readers.targets.set(Arc::downgrade(targets)).is_ok()
    }
}

/// One visibility epoch. Revocation is permanent, including on queued views.
#[derive(Clone)]
pub struct Visibility(Arc<AtomicBool>);
impl Default for Visibility {
    fn default() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }
}
impl Visibility {
    pub fn revoke(&self) {
        self.0.store(false, Ordering::Release);
    }
    pub fn visible(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
pub struct PanelView {
    // Close this reference before releasing the worker's generation hold.
    plane: Arc<Plane>,
    picture: Picture,
    visibility: Visibility,
}

impl std::fmt::Debug for PanelView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PanelView")
            .field(&self.picture.job())
            .finish()
    }
}

// The lifetime keeps a plane borrow inside the armed read, even for a
// renderer holding both the picture and the destination view.
pub(crate) struct Sample<'a>(&'a Picture);

impl Picture {
    pub fn panel_view(&self, visibility: &Visibility) -> Option<PanelView> {
        if !visibility.visible() || self.failed() {
            return None;
        }
        let targets = self.targets()?.upgrade()?;
        Some(PanelView {
            plane: targets.get(self.job()),
            picture: self.clone(),
            visibility: visibility.clone(),
        })
    }

    #[allow(dead_code, reason = "native composition caller follows")]
    pub(crate) fn sample<F: ReadFence>(
        &self,
        issue: impl FnOnce(Sample<'_>) -> Result<F, Uncertain>,
    ) -> Result<Reading<F>, Uncertain> {
        self.read(|| issue(Sample(self)))
    }
}

impl PanelView {
    pub fn visible(&self) -> bool {
        self.visibility.visible() && !self.picture.failed()
    }
    pub fn size(&self) -> (u32, u32) {
        (self.plane.layout.width, self.plane.layout.height)
    }
    #[allow(dead_code, reason = "native composition caller follows")]
    pub(crate) fn picture(&self) -> &Picture {
        &self.picture
    }

    #[allow(dead_code, reason = "native composition caller follows")]
    pub(crate) fn plane<'a>(
        &'a self,
        sample: &'a Sample<'_>,
    ) -> Option<NativeMultiPlaneDmaBufFrame<'a>> {
        if !self.visible() || self.picture() != sample.0 {
            return None;
        }
        let layout = self.plane.layout;
        let plane = NativeDmaBufPlane {
            fd: self.plane.fd.as_fd(),
            offset: 0,
            stride: layout.pitch,
        };
        Some(NativeMultiPlaneDmaBufFrame {
            width: layout.width,
            height: layout.height,
            format: u32::from_le_bytes(*b"XR24"),
            modifier: 0,
            plane_count: 1,
            planes: [Some(plane), None, None, None],
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/support/panel_view.rs"]
mod tests;
