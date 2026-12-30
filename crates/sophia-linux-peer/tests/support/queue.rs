//! POSIX queue for a test in a fresh Linux IPC namespace. The owner
//! keeps a nonblocking reader and hands off one separately opened writer.
use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub const CHUNK: usize = 8192;
pub struct Reader(OwnedFd);

fn owned(fd: libc::mqd_t) -> io::Result<OwnedFd> {
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: each successful mq_open returns a fresh Linux fd.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

pub fn pair() -> io::Result<(Reader, OwnedFd)> {
    let mut nonce = [0; 16];
    crate::random(&mut nonce)?;
    let name = CString::new(format!("/sophia-{:032x}", u128::from_ne_bytes(nonce))).unwrap();
    // SAFETY: mq_attr contains only integers and reserved padding.
    let mut attr: libc::mq_attr = unsafe { std::mem::zeroed() };
    attr.mq_maxmsg = 2;
    attr.mq_msgsize = CHUNK as _;
    let flags = libc::O_CLOEXEC | libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CREAT | libc::O_EXCL;
    // SAFETY: the name and initialized attributes live through both opens.
    let reader = Reader(owned(unsafe {
        libc::mq_open(name.as_ptr(), flags, 0o600 as libc::mode_t, &raw const attr)
    })?);
    // SAFETY: no creation flags, so no further arguments are required.
    let writer = owned(unsafe { libc::mq_open(name.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC) });
    // SAFETY: the name is still live. Unlink even when the second open failed.
    if unsafe { libc::mq_unlink(name.as_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if reader.depth()? != 0 {
        return Err(io::Error::other("unexpected initial queue contents"));
    }
    Ok((reader, writer?))
}

impl Reader {
    pub fn depth(&self) -> io::Result<usize> {
        let mut attr = std::mem::MaybeUninit::<libc::mq_attr>::uninit();
        // SAFETY: the kernel fills one mq_attr on success.
        if unsafe { libc::mq_getattr(self.0.as_raw_fd(), attr.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: mq_getattr succeeded.
        let attr = unsafe { attr.assume_init() };
        if attr.mq_flags & libc::O_NONBLOCK as libc::c_long == 0
            || attr.mq_maxmsg != 2
            || attr.mq_msgsize != CHUNK as libc::c_long
        {
            return Err(io::Error::other("wrong queue flags or dimensions"));
        }
        Ok(attr.mq_curmsgs as usize)
    }

    pub fn receive(&self, dst: &mut [u8; CHUNK]) -> io::Result<usize> {
        let mut priority = 0;
        // SAFETY: the full advertised message size is writable and the
        // priority output is live. This reader has its own open description.
        let count = unsafe {
            libc::mq_receive(
                self.0.as_raw_fd(),
                dst.as_mut_ptr().cast(),
                dst.len(),
                &mut priority,
            )
        };
        if count < 0 {
            return Err(io::Error::last_os_error());
        }
        if count == 0 || priority != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(count as usize)
    }
}
