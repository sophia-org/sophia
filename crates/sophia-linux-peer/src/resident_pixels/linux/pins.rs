//! One disabled ring for the complete, fixed panel set. No submission,
//! completion, ring mapping, shared pointer, file export or enable operation.
//! Only registration calls. No ring operations on the read or paint path.
use super::{ResidentPixels, io};
use linux_raw_sys::io_uring::{
    IORING_SETUP_R_DISABLED, io_uring_params, io_uring_register_op::*, io_uring_rsrc_update2,
};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Setup diagnostics stay with the local owner. No address or path is exported.
#[derive(Debug)]
pub struct PinFailure {
    pub stage: &'static str,
    pub error: io::Error,
}

fn at(stage: &'static str) -> impl FnOnce(io::Error) -> PinFailure {
    move |error| PinFailure { stage, error }
}

struct Table {
    ring: OwnedFd,
    owner: u32,
    live: AtomicUsize,
}

// Each destination owns exactly one index for its entire lifetime.
pub(super) struct Slot {
    table: Arc<Table>,
    index: u32,
}

fn result(rc: libc::c_long, expected: libc::c_long) -> io::Result<()> {
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else if rc != expected {
        Err(io::Error::other("incomplete panel registration operation"))
    } else {
        Ok(())
    }
}

impl Table {
    fn new(count: usize) -> Result<Self, PinFailure> {
        // This experimental profile requires ordinary, unprivileged support.
        if std::fs::read_to_string("/proc/sys/kernel/io_uring_disabled")
            .map_err(at("policy_read"))?
            .trim()
            != "0"
        {
            return Err(at("policy_disabled")(io::ErrorKind::Unsupported.into()));
        }
        // SAFETY: this UAPI structure contains integer fields only.
        let mut params: io_uring_params = unsafe { std::mem::zeroed() };
        params.flags = IORING_SETUP_R_DISABLED;
        // SAFETY: the kernel has a live, initialized in/out parameter block.
        let fd = unsafe { libc::syscall(libc::SYS_io_uring_setup, 1u32, &raw mut params) };
        if fd < 0 {
            return Err(at("setup")(io::Error::last_os_error()));
        }
        // SAFETY: successful setup transfers one fresh close-on-exec fd.
        let ring = unsafe { OwnedFd::from_raw_fd(fd as i32) };
        // SAFETY: no third argument for F_GETFD. The owner retains this fd.
        let flags = unsafe { libc::fcntl(ring.as_raw_fd(), libc::F_GETFD) };
        if flags < 0 {
            return Err(at("fd_flags")(io::Error::last_os_error()));
        }
        if flags & libc::FD_CLOEXEC == 0 || params.flags != IORING_SETUP_R_DISABLED {
            return Err(at("verify_flags")(io::ErrorKind::Unsupported.into()));
        }
        Ok(Self {
            ring,
            owner: std::process::id(),
            live: AtomicUsize::new(count),
        })
    }
}

impl ResidentPixels {
    /// One attempt, one or two outputs, two fresh anonymous locked images
    /// each. Registration covers every page including the last partial one.
    /// Never register another batch into an existing table.
    pub fn pin_panel(images: &mut [&mut Self]) -> io::Result<()> {
        Self::pin_panel_diagnosed(images).map_err(|e| e.error)
    }

    /// Same all-or-nothing operation with the original kernel error at its source.
    pub fn pin_panel_diagnosed(images: &mut [&mut Self]) -> Result<(), PinFailure> {
        if !matches!(images.len(), 2 | 4) || images.iter().any(|p| p.pin.is_some()) {
            return Err(at("input")(io::ErrorKind::InvalidInput.into()));
        }
        let mut ranges = [libc::iovec {
            iov_base: std::ptr::null_mut(),
            iov_len: 0,
        }; 4];
        for (v, p) in ranges.iter_mut().zip(images.iter()) {
            *v = libc::iovec {
                iov_base: p.base.as_ptr(),
                iov_len: p.extent,
            };
        }
        let table = Arc::new(Table::new(images.len())?);
        // SAFETY: the exact count of live, exclusive mappings was checked.
        // This disabled ring can never perform I/O. A successful registration
        // is attached to all owners before any borrow is returned.
        let rc = unsafe {
            libc::syscall(
                libc::SYS_io_uring_register,
                table.ring.as_raw_fd(),
                IORING_REGISTER_BUFFERS as u32,
                ranges.as_ptr(),
                images.len() as u32,
            )
        };
        result(rc, 0).map_err(at("register_buffers"))?;
        for (i, image) in images.iter_mut().enumerate() {
            image.pin = Some(Slot {
                table: table.clone(),
                index: i as u32,
            });
        }
        Ok(())
    }
}

impl Slot {
    pub(super) fn remove(self) -> io::Result<()> {
        if let Err(e) = self.remove_inner() {
            // Preserve the receipt, the ring and this extent on an
            // unconfirmed return. Never give the reservation back early.
            std::mem::forget(self);
            return Err(e);
        }
        Ok(())
    }

    fn remove_inner(&self) -> io::Result<()> {
        // Before exec, a fork child may have inherited the file description.
        // It must never change the parent's table. Exec closes the fd.
        if std::process::id() != self.table.owner {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let fd = self.table.ring.as_raw_fd();
        let empty = libc::iovec {
            iov_base: std::ptr::null_mut(),
            iov_len: 0,
        };
        let update = io_uring_rsrc_update2 {
            offset: self.index,
            resv: 0,
            data: (&raw const empty) as usize as u64,
            tags: 0,
            nr: 1,
            resv2: 0,
        };
        // SAFETY: the live update describes one owned slot and points at
        // a live empty iovec. A successful update removes that one pin.
        let rc = unsafe {
            libc::syscall(
                libc::SYS_io_uring_register,
                fd,
                IORING_REGISTER_BUFFERS_UPDATE as u32,
                &raw const update,
                size_of::<io_uring_rsrc_update2>() as u32,
            )
        };
        result(rc, 1)?;
        // A never-published spare can return on the Session owner while
        // the disposal worker returns a retired image. Only the last
        // successful removal can unregister the empty table.
        if self.table.live.fetch_sub(1, Ordering::AcqRel) == 1 {
            // SAFETY: no pointer argument, all slots have been removed.
            let rc = unsafe {
                libc::syscall(
                    libc::SYS_io_uring_register,
                    fd,
                    IORING_UNREGISTER_BUFFERS as u32,
                    std::ptr::null::<u8>(),
                    0u32,
                )
            };
            result(rc, 0)?;
        }
        Ok(())
    }
}
