//! Copy only from the retained source view, into two worker-private targets.
//! One charged handoff before Online. No authority to display a receipt here.
use super::*;
use crate::exchange::{
    Observation,
    capture::{self, Capture, Lane, Slot},
    copy_check,
};
use glow::HasContext;
use rustix::event::{PollFd, PollFlags, Timespec, poll};

/// Remaining lower bounds after Session applies role and renderer budgets.
/// The caller transfers a reservation covering all three actual allocations.
pub struct CopyBudget {
    pub per_target: u64,
    pub total: u64,
}

pub fn start_native_copy<H: exchange::Reservation>(
    _attempt: exchange::Attempt,
    request: SheetRequest,
    budget: CopyBudget,
    reservation: H,
    wake: sophia_wake::Notifier,
    admit: impl FnOnce(Layout, Instant) -> Option<exchange::handoff::Endpoint> + Send + 'static,
) -> std::io::Result<Lane> {
    if !copy_check::funded(
        request.reserved_bytes,
        budget.per_target,
        budget.total,
        &reservation,
    ) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    capture::launch(wake.clone(), move |worker| {
        clear_native_sheet(
            request,
            budget.total,
            reservation,
            wake,
            move |ready, stop| {
                let Some(until) = worker.opening_deadline() else {
                    worker.refuse();
                    return Ok(());
                };
                let active = || !stop.load(Ordering::Acquire) && Instant::now() < until;
                if !active() || !ready.0.sheet.prepare_targets(budget) || !active() {
                    worker.refuse();
                    return Ok(());
                }
                // Keep only weak links in the lane. Local descriptors drop
                // before device teardown, on every refusal and normal exit.
                let Some(targets) = ready.0.sheet.views().map(std::sync::Arc::new) else {
                    worker.refuse();
                    return Ok(());
                };
                if !worker.bind_targets(&targets) || !active() {
                    worker.refuse();
                    return Ok(());
                }
                let Some(endpoint) = admit(ready.0.sheet.layout(), until) else {
                    worker.refuse();
                    return Ok(());
                };
                let Some(sheet) = ready.lend(endpoint, stop, until) else {
                    worker.refuse();
                    return Ok(());
                };
                if !active() {
                    worker.refuse();
                    return Ok(());
                }
                worker.run(
                    &mut Copies {
                        sheet,
                        bound: None,
                        fence: None,
                    },
                    stop,
                )
            },
        )
    })
}

fn identity(a: &NativeCaptureAllocation) -> Option<(u64, u64)> {
    let fd = a.buffer.plane_fds.as_ref()?[0].as_ref()?;
    let stat = rustix::fs::fstat(fd).ok()?;
    Some((stat.st_dev, stat.st_ino))
}

impl NativeSheet {
    fn prepare_targets(&mut self, budget: CopyBudget) -> bool {
        for index in 0..2 {
            let Some(target) = self.target(index, &budget) else {
                return false;
            };
            let Some(id) = identity(&target) else {
                return false;
            };
            if identity(&self.allocation).is_none_or(|source| source == id)
                || self
                    .targets
                    .iter()
                    .flatten()
                    .any(|other| identity(other).is_none_or(|prior| prior == id))
            {
                return false;
            }
            self.targets[index] = Some(target);
        }
        true
    }

    fn views(&self) -> Option<capture::Targets> {
        let target = |index: usize| {
            let dest = self.targets[index].as_ref()?;
            let fd = dest.buffer.plane_fds.as_ref()?[0].as_ref()?.as_fd();
            Some((
                fd,
                Layout {
                    pitch: dest.buffer.pitch(),
                    bytes: dest.bytes,
                    ..self.layout
                },
            ))
        };
        capture::Targets::new(target(0)?, target(1)?)
    }

    fn target(&self, index: usize, budget: &CopyBudget) -> Option<NativeCaptureAllocation> {
        let source = &self.allocation;
        let accounting = &source.accounting;
        let ceiling = copy_check::ceiling(accounting.bytes.get(), budget.per_target, budget.total)?;
        // Use the exact original XRGB8888 plane contract and same private
        // context. Never infer a layout from a subsequently shared object.
        let target = NativeCaptureAllocation::new(
            &self.display.gbm_device,
            source.key.clone(),
            2 + index as u64,
            source.execution.clone(),
            accounting.clone(),
            ceiling,
        )
        .ok()?;
        let bo = &target.buffer;
        if bo.modifier() != Some(0)
            || bo.plane_count() != 1
            || bo.plane_offsets()[0] != 0
            || bo.plane_pitches()[0] != bo.pitch()
            || bo.format() != gbm::Format::Xrgb8888 as u32
            || target.framebuffer.is_none()
            || target.image.is_none()
            || !(Layout {
                pitch: bo.pitch(),
                bytes: target.bytes,
                ..self.layout
            })
            .fits(budget.per_target)
        {
            return None;
        }
        Some(target)
    }
}

struct Copies<'a> {
    sheet: &'a NativeSheet,
    bound: Option<Slot>,
    fence: Option<khronos_egl::Sync>,
}
impl Capture for Copies<'_> {
    fn writable(&mut self, slot: Slot) -> Result<bool, Uncertain> {
        if self.fence.is_some() {
            return Err(Uncertain);
        }
        let source = &self.sheet.allocation;
        if self.bound != Some(slot) {
            let index = match slot {
                Slot::A => 0,
                Slot::B => 1,
            };
            let target = self.sheet.targets[index].as_ref().ok_or(Uncertain)?;
            let e = &source.execution;
            e.make_current().map_err(|_| Uncertain)?;
            // SAFETY: two distinct complete FBOs in this worker's one context.
            // No source sample or blit until the following poll has returned.
            unsafe {
                e.gl.bind_framebuffer(glow::READ_FRAMEBUFFER, source.framebuffer);
                e.gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target.framebuffer);
                e.gl.disable(glow::SCISSOR_TEST);
                e.gl.disable(glow::FRAMEBUFFER_SRGB);
                if e.gl.get_error() != glow::NO_ERROR {
                    return Err(Uncertain);
                }
            }
            self.bound = Some(slot);
        }
        let fd = source
            .buffer
            .plane_fds
            .as_ref()
            .and_then(|fds| fds[0].as_ref())
            .ok_or(Uncertain)?;
        let mut look = [PollFd::new(fd, PollFlags::OUT)];
        match poll(&mut look, Some(&Timespec::default())) {
            Ok(_) => copy_check::writable(look[0].revents()),
            Err(rustix::io::Errno::INTR) => Ok(false),
            Err(_) => Err(Uncertain),
        }
    }

    fn submit(&mut self, slot: Slot) -> Result<(), Uncertain> {
        // Between writable and this method the worker checks only withdrawal
        // and age. Another submission can race the snapshot on a shared GPU.
        if self.bound.take() != Some(slot) || self.fence.is_some() {
            return Err(Uncertain);
        }
        let e = &self.sheet.allocation.execution;
        let w = self.sheet.layout.width as i32;
        let h = self.sheet.layout.height as i32;
        // SAFETY: worker-local current context and retained framebuffer pair.
        // Same exact extent, opaque XRGB, full overwrite without sampling edges.
        unsafe {
            e.gl.blit_framebuffer(
                0,
                0,
                w,
                h,
                0,
                0,
                w,
                h,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            if e.gl.get_error() != glow::NO_ERROR {
                return Err(Uncertain);
            }
            self.fence = Some(
                e.egl
                    .create_sync(
                        e.display,
                        khronos_egl::SYNC_FENCE as u32,
                        &[khronos_egl::ATTRIB_NONE],
                    )
                    .map_err(|_| Uncertain)?,
            );
            e.gl.flush();
            if e.gl.get_error() != glow::NO_ERROR {
                return Err(Uncertain);
            }
        }
        Ok(())
    }

    fn inspect_copy(&mut self) -> Observation {
        let Some(sync) = self.fence else {
            return Observation::Failed;
        };
        let e = &self.sheet.allocation.execution;
        // SAFETY: sole outstanding sync, installed directly after this blit.
        // The worker retains both images and the display until proof.
        let result = unsafe { e.egl.client_wait_sync(e.display, sync, 0, 0) };
        let status = copy_check::completed(result.ok());
        if status == Observation::Complete {
            // SAFETY: exact live fence, reclaimed once after success.
            if unsafe { e.egl.destroy_sync(e.display, sync) }.is_err() {
                return Observation::Failed;
            }
            self.fence = None;
        }
        status
    }
}
