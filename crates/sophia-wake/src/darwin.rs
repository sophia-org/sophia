//! A local datagram socket connected to itself keeps the read and write
//! sides alive together, even when a fork hook owns the last duplicate.
use super::{Notifier, Wake};
use std::fs::{self, DirBuilder};
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixDatagram;
use std::sync::Arc;

impl Wake {
    pub fn new() -> io::Result<Self> {
        let nonce = RandomState::new().hash_one(std::process::id());
        let directory = format!("/tmp/sophia-wake-{nonce:x}");
        DirBuilder::new().mode(0o700).create(&directory)?;
        let path = format!("{directory}/wake");
        let socket = UnixDatagram::bind(&path).and_then(|socket| {
            socket.set_nonblocking(true)?;
            socket.connect(&path)?;
            Ok(socket)
        });
        let unlinked = fs::remove_file(&path);
        let removed = fs::remove_dir(&directory);
        let socket = socket?;
        unlinked?;
        removed?;
        Ok(Self {
            fd: Arc::new(socket.into()),
        })
    }

    /// Bound each drain so continuous publication cannot starve the owner.
    /// Any remaining datagrams keep the next wait readable.
    pub fn clear(&self) -> io::Result<()> {
        let mut counter = [0; 8];
        for _ in 0..256 {
            match rustix::io::read(&*self.fd, &mut counter) {
                Ok(_) | Err(rustix::io::Errno::INTR) => continue,
                Err(rustix::io::Errno::AGAIN) => return Ok(()),
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

impl Notifier {
    pub fn notify(&self) {
        let Some(fd) = self.fd.upgrade() else { return };
        let mut retried = false;
        loop {
            match rustix::io::write(&*fd, &1u64.to_ne_bytes()) {
                Ok(8) | Err(rustix::io::Errno::AGAIN) => return,
                // A full local datagram queue reports ENOBUFS on Darwin.
                // Only call it a pending wake if the descriptor is readable.
                Err(rustix::io::Errno::NOBUFS) => {
                    if rustix::io::ioctl_fionread(&*fd).expect("wake queue length") != 0 {
                        return;
                    }
                    // The owner may already have drained the queue. Retry
                    // once, without spinning on system-wide exhaustion.
                    assert!(!retried, "Darwin wake queue unavailable");
                    retried = true;
                }
                Err(rustix::io::Errno::INTR) => continue,
                result => panic!("Darwin notification failed: {result:?}"),
            }
        }
    }
}
