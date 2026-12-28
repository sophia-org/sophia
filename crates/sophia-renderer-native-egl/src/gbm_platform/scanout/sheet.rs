//! Session-created storage. No producer file, re-import, readback, capture-pool
//! insertion or descriptor send. The one writable mapping precedes lending.
use super::*;
use crate::exchange::{self, Clear, ClearOwner, Layout, Observation, Uncertain};
use glow::HasContext;
use std::mem::ManuallyDrop;
use std::{rc::Rc, sync::atomic::AtomicBool};

/// Internal renderer facts. Session must bind the selected render node and
/// its device epoch to the live grant before launch and again before lending.
#[derive(Clone, Copy)]
pub struct SheetRequest {
    pub render_device: u64,
    pub filesystem: u64,
    pub inode: u64,
    pub width: u32,
    pub height: u32,
    pub reserved_bytes: u64,
}

/// One non-Send retained view. Its fields drop before the private display.
/// No API for exporting a display destination or clearing the source twice.
pub struct NativeSheet {
    allocation: NativeCaptureAllocation,
    layout: Layout,
    display: ManuallyDrop<WorkerDisplay>,
}

impl NativeSheet {
    pub fn layout(&self) -> Layout {
        self.layout
    }
}

// Only Fresh implements Clear. No access to this wrapper in the continuation.
struct Fresh<H> {
    sheet: NativeSheet,
    fence: Option<khronos_egl::Sync>,
    reservation: ManuallyDrop<H>,
}

pub fn clear_native_sheet<H: Send + 'static>(
    device: OwnedFd,
    request: SheetRequest,
    reservation: H,
    wake: sophia_wake::Notifier,
    next: impl FnOnce(&mut NativeSheet, &AtomicBool) -> Result<(), Uncertain> + Send + 'static,
) -> std::io::Result<ClearOwner> {
    exchange::launch(
        wake,
        request.reserved_bytes,
        move || {
            let Some(display) = open(device, request) else {
                return Ok(None);
            };
            // Before creating any resource that might survive a failed cleanup,
            // keep the guard and display until a successful, explicit return.
            let reservation = ManuallyDrop::new(reservation);
            let display = ManuallyDrop::new(display);
            let Some((allocation, layout)) = allocate(&display, request) else {
                retire(display, reservation)?;
                return Ok(None);
            };
            Ok(Some(Fresh {
                sheet: NativeSheet {
                    allocation,
                    layout,
                    display,
                },
                fence: None,
                reservation,
            }))
        },
        move |fresh, stop| next(&mut fresh.sheet, stop),
    )
}

struct WorkerDisplay {
    egl: khronos_egl::DynamicInstance<khronos_egl::EGL1_5>,
    display: khronos_egl::Display,
    gbm_device: gbm::Device<OwnedFd>,
    accounting: Rc<NativeCaptureAllocationAccounting>,
}

fn retire<H>(
    worker: ManuallyDrop<WorkerDisplay>,
    reservation: ManuallyDrop<H>,
) -> Result<(), Uncertain> {
    // After dropping every allocation and context, check the owner's recorded
    // result AND this private display's teardown. No retry in a destructor.
    let clean = !worker.accounting.cleanup_failed.get()
        && worker.accounting.count.get() == 0
        && worker.accounting.graveyard.borrow().is_empty();
    let detached = worker
        .egl
        .make_current(worker.display, None, None, None)
        .is_ok();
    let ended = worker.egl.terminate(worker.display).is_ok();
    if !(clean && detached && ended) {
        return Err(Uncertain);
    }
    drop(ManuallyDrop::into_inner(worker));
    drop(ManuallyDrop::into_inner(reservation));
    Ok(())
}

fn open(device: OwnedFd, request: SheetRequest) -> Option<WorkerDisplay> {
    use gbm::AsRaw as _;
    let stat = rustix::fs::fstat(&device).ok()?;
    let SheetRequest {
        render_device,
        filesystem,
        inode,
        width,
        height,
        reserved_bytes,
    } = request;
    if render_device == 0
        || stat.st_rdev != render_device
        || stat.st_ino != inode
        || stat.st_dev != filesystem
        || rustix::fs::FileType::from_raw_mode(stat.st_mode)
            != rustix::fs::FileType::CharacterDevice
        || width == 0
        || height == 0
        || u64::from(width.checked_mul(4)?) * u64::from(height) > reserved_bytes
    {
        return None;
    }
    // New GBM device, display and context, all worker-local. Never borrow the
    // frame renderer's current context or one of its reusable allocations.
    let gbm_device = gbm::Device::new(device).ok()?;
    // SAFETY: this is a worker-private GBM device kept through termination.
    let egl =
        unsafe { khronos_egl::DynamicInstance::<khronos_egl::EGL1_5>::load_required() }.ok()?;
    let display = unsafe {
        egl.get_platform_display(
            EGL_PLATFORM_GBM_KHR,
            gbm_device.as_raw() as khronos_egl::NativeDisplayType,
            &[khronos_egl::ATTRIB_NONE],
        )
    }
    .ok()?;
    egl.initialize(display).ok()?;
    Some(WorkerDisplay {
        egl,
        display,
        gbm_device,
        accounting: Rc::default(),
    })
}

fn allocate(
    display: &WorkerDisplay,
    request: SheetRequest,
) -> Option<(NativeCaptureAllocation, Layout)> {
    let SheetRequest {
        width,
        height,
        reserved_bytes,
        ..
    } = request;
    let format = gbm::Format::Xrgb8888;
    let attrs = xrgb_window_config_attributes();
    let config = choose_scanout_config_for_format(&display.egl, display.display, attrs, format)?;
    let accounting = display.accounting.clone();
    let execution =
        NativeCaptureExecution::new(display.display, config, Rc::default(), accounting.clone())
            .ok()?;
    let key = NativeCaptureAllocationKey {
        width,
        height,
        format,
        modifiers: vec![gbm::Modifier::Linear],
        usage: gbm::BufferObjectFlags::RENDERING,
        config_attributes: attrs,
    };
    let allocation = NativeCaptureAllocation::new(
        &display.gbm_device,
        key,
        1,
        Rc::new(execution),
        accounting,
        reserved_bytes,
    )
    .ok()?;
    let bo = &allocation.buffer;
    let layout = Layout {
        width,
        height,
        pitch: bo.pitch(),
        bytes: allocation.bytes,
    };
    if !layout.fits(reserved_bytes)
        || bo.plane_count() != 1
        || bo.plane_offsets()[0] != 0
        || bo.plane_pitches()[0] != layout.pitch
        || bo.modifier() != Some(0)
        || bo.format() != format as u32
        || allocation.texture.is_none()
        || allocation.framebuffer.is_none()
        || allocation.image.is_none()
    {
        return None;
    }
    Some((allocation, layout))
}

impl<H> Clear for Fresh<H> {
    fn retire(self) -> Result<(), Uncertain> {
        let NativeSheet {
            allocation,
            display,
            ..
        } = self.sheet;
        drop(allocation);
        retire(display, self.reservation)
    }
    fn layout(&self) -> Layout {
        self.sheet.layout
    }
    fn submit_clear(&mut self) -> Result<u64, Uncertain> {
        let a = &self.sheet.allocation;
        let fd = a
            .buffer
            .plane_fds
            .as_ref()
            .and_then(|fds| fds[0].as_ref())
            .ok_or(Uncertain)?;
        // SAFETY: exactly the dedicated linear BO above, retained and still
        // private. No GPU use, outstanding mapping or loan exists. An FBO
        // clear alone cannot initialize padding or the unused end of the BO.
        let bytes = unsafe {
            exchange::initialize::whole(fd.as_fd(), self.layout(), |end| {
                crate::native_dmabuf_cpu_write_access(fd, end)
            })
        }?;
        let e = &a.execution;
        e.make_current().map_err(|_| Uncertain)?;
        // SAFETY: this worker owns the current, unshared context and the
        // complete framebuffer attached to the retained view. No CPU readback.
        let sync = unsafe {
            e.gl.bind_framebuffer(glow::FRAMEBUFFER, a.framebuffer);
            e.gl.disable(glow::SCISSOR_TEST);
            e.gl.color_mask(true, true, true, true);
            e.gl.clear_color(0., 0., 0., 0.);
            e.gl.clear(glow::COLOR_BUFFER_BIT);
            e.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if e.gl.get_error() != glow::NO_ERROR {
                return Err(Uncertain);
            }
            let sync = e
                .egl
                .create_sync(
                    e.display,
                    khronos_egl::SYNC_FENCE as u32,
                    &[khronos_egl::ATTRIB_NONE],
                )
                .map_err(|_| Uncertain)?;
            e.gl.flush();
            if e.gl.get_error() != glow::NO_ERROR {
                return Err(Uncertain);
            }
            sync
        };
        self.fence = Some(sync);
        Ok(bytes)
    }

    fn inspect(&mut self) -> Observation {
        let Some(fence) = self.fence else {
            return Observation::Failed;
        };
        let e = &self.sheet.allocation.execution;
        // SAFETY: the exact fence was inserted and flushed above. Its display
        // remains owned by this worker through the last successful observation.
        match unsafe { e.egl.client_wait_sync(e.display, fence, 0, 0) } {
            Ok(khronos_egl::TIMEOUT_EXPIRED) => Observation::Pending,
            Ok(khronos_egl::CONDITION_SATISFIED) => {
                // SAFETY: unique sync, still live, destroyed once after success.
                if unsafe { e.egl.destroy_sync(e.display, fence) }.is_err() {
                    return Observation::Failed;
                }
                self.fence = None;
                Observation::Complete
            }
            _ => Observation::Failed,
        }
    }
}
