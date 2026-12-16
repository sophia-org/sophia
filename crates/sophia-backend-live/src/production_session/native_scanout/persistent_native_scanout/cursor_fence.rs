//! A cursor-only commit owns its CRTC until the returned sync file signals.
//! It never enters the primary flip reader or advances a presentation clock.
use super::*;
use rustix::event::{PollFd, PollFlags, Timespec};
use std::os::fd::{AsFd, OwnedFd};

pub(super) struct CursorFlight {
    fence: Option<OwnedFd>,
    pub(super) started: Instant,
    pub(super) placement: Option<crate::LibdrmNativeCursorPlacement>,
}

impl CursorFlight {
    pub(super) fn descriptor(&self) -> Option<std::os::fd::BorrowedFd<'_>> {
        self.fence.as_ref().map(AsFd::as_fd)
    }

    pub(super) fn ready(&self) -> std::io::Result<bool> {
        let fd = self.fence.as_ref().ok_or_else(|| {
            std::io::Error::other("cursor commit accepted without its required fence")
        })?;
        let mut poll = [PollFd::new(fd, PollFlags::IN)];
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        match rustix::event::poll(&mut poll, Some(&timeout)) {
            Err(rustix::io::Errno::INTR) => {}
            result => {
                result?;
            }
        }
        let flags = poll[0].revents();
        if flags.intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL) {
            return Err(std::io::Error::other("invalid cursor completion fence"));
        }
        if flags.contains(PollFlags::IN) {
            return Ok(true);
        }
        if self.started.elapsed() >= LIVE_PRODUCTION_PAGE_FLIP_HARD_STALL {
            return Err(std::io::Error::other("cursor completion fence stalled"));
        }
        Ok(false)
    }
}

pub(super) fn submit<D: crate::LibdrmNativeAtomicCommitDevice>(
    device: &D,
    head: &mut LiveProductionNativeHead,
    request: crate::LibdrmNativeAtomicCommitRequest,
    property: ::drm::control::property::Handle,
    placement: Option<crate::LibdrmNativeCursorPlacement>,
) -> std::io::Result<crate::LibdrmNativeAtomicCommitSubmitStatus> {
    use crate::LibdrmNativeAtomicCommitSubmitStatus as Status;
    if head.cursor_flight.is_some() {
        return Ok(Status::WouldBlock);
    }
    let (flags, request) = request.into_native();
    let flags = flags | ::drm::control::AtomicCommitFlags::NONBLOCK;
    let started = Instant::now();
    match device.submit_atomic_commit_with_out_fence(
        flags,
        request,
        head.selection.crtc_handle(),
        property,
    ) {
        Ok(fence) => {
            // Even an invalid return after acceptance must retain ownership.
            let missing = fence.is_none();
            head.cursor_flight = Some(CursorFlight {
                started,
                placement,
                fence,
            });
            if missing {
                return Err(std::io::Error::other(
                    "cursor commit accepted without its required fence",
                ));
            }
            Ok(Status::Submitted)
        }
        Err(e)
            if e.kind() == std::io::ErrorKind::WouldBlock
                || e.raw_os_error() == Some(rustix::io::Errno::BUSY.raw_os_error()) =>
        {
            Ok(Status::WouldBlock)
        }
        Err(_) => Ok(Status::Rejected),
    }
}

impl LiveProductionNativeScanout {
    pub(super) fn poll_cursor_fences(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        for index in 0..self.heads.len() {
            let Some(flight) = self.heads[index].cursor_flight.as_ref() else {
                continue;
            };
            if !flight.ready()? {
                continue;
            }
            let placement = flight.placement;
            self.heads[index].cursor_flight = None;
            self.settle_atomic_cursor(index, placement, false);
        }
        if !self.heads.iter().any(|h| h.cursor_flight.is_some()) {
            #[cfg(feature = "seat-control")]
            if let Some(asset) = self.deferred_cursor_asset.take() {
                self.replace_hardware_cursor_asset(asset)?;
            }
            if self.cursor_fallback_pending {
                self.fallback_pending_atomic_cursor_to_legacy()?;
                self.cursor_fallback_pending = false;
            }
        }
        Ok(())
    }
}
