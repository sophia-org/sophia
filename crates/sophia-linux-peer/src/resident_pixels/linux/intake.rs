//! Single-writer intake on Linux. The trusted executable
//! and the owner live outside the producer's PID and mount namespaces.
//! The producer receives only its own source, never this command socket.
use super::{ResidentPixels, ResidentReserveError, rollback, unmap};
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Instant;

use crate::placement::linux as placement;

pub(super) struct Destination {
    handle: Option<File>,
    identity: Arc<()>,
    index: u64,
    pub(super) writing: bool,
}

fn fixed_file(length: usize, allocate: bool) -> io::Result<File> {
    // SAFETY: static C string, no inherited descriptor.
    let fd = unsafe {
        libc::memfd_create(
            c"sophia-pixels".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fresh owned descriptor from memfd_create.
    let file = unsafe { File::from_raw_fd(fd) };
    file.set_len(length as u64)?;
    // Never fault in source pages on the owner's behalf.
    // SAFETY: length was checked against the private image bound.
    if allocate && unsafe { libc::fallocate(fd, 0, 0, length as i64) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let seals = libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL;
    // SAFETY: integer argument for this fcntl command.
    if unsafe { libc::fcntl(fd, libc::F_ADD_SEALS, seals) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

impl ResidentPixels {
    /// Reserve and populate a destination before a helper can see it.
    /// Only the helper will have write permission after registration.
    pub fn reserve_intake(length: usize, allowance: usize) -> Result<Self, ResidentReserveError> {
        let extent = Self::extent(length)?;
        if extent > allowance {
            return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
        }
        let file = fixed_file(length, true)?;
        // SAFETY: new file, distinct pages, no fixed address. Only the
        // visible prefix of the final partial page is exposed in slices.
        let address = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                extent,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if address == libc::MAP_FAILED {
            return Err(io::Error::last_os_error().into());
        }
        let Some(base) = NonNull::new(address) else {
            // SAFETY: the fresh mapping at address zero has no borrows.
            return Err(rollback(io::ErrorKind::OutOfMemory.into(), unsafe {
                unmap(address, extent)
            }));
        };
        let image = Self {
            base,
            extent,
            visible: length,
            pin: None,
            intake: Some(Box::new(Destination {
                handle: Some(file),
                identity: Arc::new(()),
                index: 0,
                writing: false,
            })),
        };
        // SAFETY: fresh exclusive range. mlock prefaults the complete
        // mapping and ordinary fork children must not inherit it.
        if unsafe { libc::madvise(address, extent, libc::MADV_DONTFORK) } != 0
            || unsafe { libc::madvise(address, extent, libc::MADV_DONTDUMP) } != 0
            || unsafe { libc::mlock(address, extent) } != 0
        {
            return Err(rollback(io::Error::last_os_error(), image.release()));
        }
        Ok(image)
    }

    fn give_to_worker(&mut self, identity: &Arc<()>, index: u64) -> io::Result<File> {
        let dest = self
            .intake
            .as_mut()
            .filter(|_| self.pin.is_some())
            .ok_or(io::ErrorKind::InvalidInput)?;
        // SAFETY: registration is complete. Never change owner access on
        // the display path or while an outstanding Rust reference exists.
        if unsafe { libc::mprotect(self.base.as_ptr(), self.extent, libc::PROT_READ) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let file = dest.handle.take().ok_or(io::ErrorKind::InvalidInput)?;
        dest.identity = identity.clone();
        dest.index = index;
        Ok(file)
    }
}

/// Payload geometry is chosen by the trusted owner after checking the
/// layout and damage. All offsets are relative to the full image.
pub struct Job {
    pub format: u32,
    pub stride: u32,
    pub area: [u32; 4],
    pub deadline: Instant,
}

pub struct Report {
    pub opaque: bool,
    pub copied: u64,
    pub reads: u64,
}

struct Pending {
    dest: u64,
    bytes: u64,
    reads: u64,
    deadline: u64,
    issued: u64,
}

pub struct Worker {
    socket: OwnedFd,
    readiness: File,
    identity: Arc<()>,
    ready: bool,
    seq: u64,
    pending: Option<Pending>,
    child: Option<Child>,
    reap: SyncSender<Child>,
}

pub struct Exit {
    pid: u32,
    done: Arc<AtomicBool>,
}

impl Exit {
    pub fn pid(&self) -> u32 {
        self.pid
    }
    pub fn reaped(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }
}

fn monotonic() -> io::Result<u64> {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: writable timespec and a process-independent monotonic clock.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64)
}

// Unlike a datagram pair, SEQPACKET wakes the owner on peer exit even
// without a report. Buffered terminal reports remain ahead of EOF.
fn record_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut pair = [-1; 2];
    let kind = libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC;
    // SAFETY: socketpair initializes both descriptors on success.
    if unsafe { libc::socketpair(libc::AF_UNIX, kind, 0, pair.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: each fresh descriptor is transferred exactly once.
    Ok(unsafe { (OwnedFd::from_raw_fd(pair[0]), OwnedFd::from_raw_fd(pair[1])) })
}

fn receive(socket: &OwnedFd) -> io::Result<[u64; 6]> {
    let mut packet = [0_u64; 6];
    // SAFETY: native-endian words admit all bit patterns. Linux MSG_TRUNC
    // returns the full record length even when only its prefix fits.
    let n = unsafe {
        libc::recv(
            socket.as_raw_fd(),
            packet.as_mut_ptr().cast(),
            size_of_val(&packet),
            libc::MSG_DONTWAIT | libc::MSG_TRUNC,
        )
    };
    match n {
        -1 => Err(io::Error::last_os_error()),
        0 => Err(io::ErrorKind::UnexpectedEof.into()),
        48 => Ok(packet),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

// Never lend the command socket, even for polling. Reading or writing
// through a borrowed descriptor would bypass the exclusive image lease.
// A level-triggered epoll instance conveys only readiness of this lane.
fn readiness(socket: &OwnedFd) -> io::Result<File> {
    // SAFETY: the only flag is close-on-exec.
    let fd = unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful epoll_create1 transfers a fresh descriptor.
    let epoll = unsafe { File::from_raw_fd(fd) };
    let mut event = libc::epoll_event {
        events: (libc::EPOLLIN | libc::EPOLLRDHUP) as u32,
        u64: 0,
    };
    // SAFETY: both descriptors are live and the event is fully initialized.
    if unsafe { libc::epoll_ctl(fd, libc::EPOLL_CTL_ADD, socket.as_raw_fd(), &mut event) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(epoll)
}

impl Worker {
    /// The caller holds all image debits until both the last reader and
    /// the retirement callback. One reserved waiter per admitted worker.
    pub fn start(
        images: [&mut ResidentPixels; 2],
        retired: impl FnOnce() + Send + 'static,
    ) -> io::Result<(Self, File, Exit)> {
        Self::launch(images, retired)
    }

    /// The same single lane for two surfaces with two images each. All four
    /// share one source and one job at a time, and any failure ends them all.
    pub fn start_four(
        images: [&mut ResidentPixels; 4],
        retired: impl FnOnce() + Send + 'static,
    ) -> io::Result<(Self, File, Exit)> {
        Self::launch(images, retired)
    }

    // The helper takes its destination count from the number of arguments.
    fn launch<const N: usize>(
        images: [&mut ResidentPixels; N],
        retired: impl FnOnce() + Send + 'static,
    ) -> io::Result<(Self, File, Exit)> {
        const { assert!(N == 2 || N == 4) };
        let length = images[0].visible;
        if images.iter().any(|image| image.visible != length) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let placement = placement::Placement::prepare()?;
        let identity = Arc::new(());
        let source = fixed_file(length, false)?;
        let read = File::open(format!("/proc/self/fd/{}", source.as_raw_fd()))?;
        let mut files = Vec::with_capacity(N);
        for (index, image) in (0..).zip(images) {
            files.push(image.give_to_worker(&identity, index)?);
        }
        let (socket, control) = record_pair()?;
        let readiness = readiness(&socket)?;
        // Build-time only. A login environment cannot redirect a worker
        // with write access to Session's destinations.
        let program = option_env!("SOPHIA_INTAKE_PROGRAM").unwrap_or("/usr/bin/sophia-intake");
        if !std::path::Path::new(program).is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut launch = Command::new(program);
        launch
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut fds = vec![control.as_raw_fd(), read.as_raw_fd()];
        fds.extend(files.iter().map(AsRawFd::as_raw_fd));
        if fds.iter().any(|&fd| fd <= 2) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        launch
            .args(fds.iter().map(ToString::to_string))
            .arg(length.to_string());
        // SAFETY: only async-signal-safe placement and descriptor calls. Their owners stay
        // live through spawn. The helper closes every destination handle
        // after mapping and before acknowledging initialization.
        unsafe {
            launch.pre_exec(move || {
                if let Some(group) = &placement {
                    group.enter()?;
                }
                crate::mark_non_stdio_cloexec()?;
                for &fd in &fds {
                    if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        let done = Arc::new(AtomicBool::new(false));
        let signal = done.clone();
        let (reap, receiver) = sync_channel::<Child>(1);
        std::thread::Builder::new()
            .name("intake-reap".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                if let Ok(mut child) = receiver.recv() {
                    let _ = child.kill();
                    if child.wait().is_err() {
                        // No proof that the writer stopped. Retain both debits.
                        std::mem::forget(retired);
                        return;
                    }
                }
                retired();
                signal.store(true, Ordering::Release);
            })?;
        let child = launch.spawn()?;
        let exit = Exit {
            pid: child.id(),
            done,
        };
        Ok((
            Self {
                socket,
                readiness,
                identity,
                ready: false,
                seq: 0,
                pending: None,
                child: Some(child),
                reap,
            },
            source,
            exit,
        ))
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        self.readiness.as_fd()
    }

    pub fn begin(&mut self, image: &mut ResidentPixels, job: Job) -> io::Result<()> {
        let d = image
            .intake
            .as_mut()
            .filter(|d| Arc::ptr_eq(&d.identity, &self.identity) && !d.writing)
            .ok_or(io::ErrorKind::InvalidInput)?;
        if self.pending.is_some() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let [x, y, w, h] = job.area.map(u64::from);
        let stride = u64::from(job.stride);
        let bytes = w
            .checked_mul(h)
            .and_then(|n| n.checked_mul(4))
            .ok_or(io::ErrorKind::InvalidInput)?;
        if w == 0
            || h == 0
            || (x + w) * 4 > stride
            || (y + h) > image.visible as u64 / stride
            || !matches!(job.format, 1 | 2)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let reads = if w * 4 == stride {
            bytes.div_ceil(1 << 20)
        } else {
            h * (w * 4).div_ceil(1 << 20)
        };
        let issued = monotonic()?;
        let left = u64::try_from(
            job.deadline
                .saturating_duration_since(Instant::now())
                .as_nanos(),
        )
        .map_err(|_| io::ErrorKind::InvalidInput)?;
        if left == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let deadline = issued
            .checked_add(left)
            .ok_or(io::ErrorKind::InvalidInput)?;
        let seq = self.seq.checked_add(1).ok_or(io::ErrorKind::InvalidInput)?;
        let data = [
            seq,
            d.index,
            u64::from(job.format),
            stride,
            x,
            y,
            w,
            h,
            deadline,
            0,
        ];
        // SAFETY: data is a complete native-endian job. Keep the helper
        // endpoint blocking and make only this owner operation nonblocking.
        let sent = unsafe {
            libc::send(
                self.socket.as_raw_fd(),
                data.as_ptr().cast(),
                size_of_val(&data),
                libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
            )
        };
        if sent < 0 {
            return Err(io::Error::last_os_error());
        }
        if sent != 80 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        // No slice may escape between the send and matching completion.
        d.writing = true;
        self.pending = Some(Pending {
            dest: d.index,
            bytes,
            reads,
            issued,
            deadline,
        });
        self.seq = seq;
        Ok(())
    }

    pub fn finish(&mut self, image: &mut ResidentPixels) -> io::Result<Report> {
        let pending = self.pending.as_ref().ok_or(io::ErrorKind::InvalidInput)?;
        let dest = image
            .intake
            .as_mut()
            .filter(|d| {
                Arc::ptr_eq(&d.identity, &self.identity) && d.writing && d.index == pending.dest
            })
            .ok_or(io::ErrorKind::InvalidInput)?;
        if !self.ready {
            if receive(&self.socket)? != [0; 6] {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.ready = true;
        }
        let [seq, status, copied, opaque, reads, completed] = receive(&self.socket)?;
        if seq != self.seq || completed < pending.issued || completed > monotonic()? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if status == 1 || completed >= pending.deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if status == 2 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if status != 0 || copied != pending.bytes || reads != pending.reads || opaque > 1 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        dest.writing = false;
        self.pending = None;
        Ok(Report {
            opaque: opaque == 1,
            copied,
            reads,
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(child) = self.child.take() {
            // This queue has exactly one sender and receives at most once.
            let _ = self.reap.try_send(child);
        }
    }
}

#[path = "../../../tests/support/intake_exit.rs"]
mod exit_tests;
#[path = "../../../tests/support/intake_worker.rs"]
mod worker_tests;
