//! Use the same atomic, nonblocking pipe as the 9P listener. On hosts
//! without that primitive, construction returns Unsupported.
use super::{AsFd, BorrowedFd, Notifier, OwnedFd, Wake};
use rustix::io::Errno;
use std::io;
use std::sync::Arc;

#[derive(Debug)]
pub(super) struct WakeFd {
    reader: OwnedFd,
    writer: OwnedFd,
}

impl AsFd for WakeFd {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.reader.as_fd()
    }
}

impl Wake {
    pub fn new() -> io::Result<Self> {
        let (reader, writer) = sophia_linux_peer::wake_pair()?;
        Ok(Self {
            fd: Arc::new(WakeFd { reader, writer }),
        })
    }

    /// Bound the drain so a busy producer cannot keep the owner from
    /// inspecting its queues. Any remaining bytes keep the pipe readable.
    pub fn clear(&self) -> io::Result<()> {
        let mut bytes = [0; 4096];
        for _ in 0..64 {
            match rustix::io::read(&self.fd.reader, &mut bytes) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(_) | Err(Errno::INTR) => continue,
                Err(Errno::AGAIN) => return Ok(()),
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

impl Notifier {
    /// A bare pipe writer cannot keep its reader alive across a fork hook.
    pub fn duplicate_notification_fd(&self) -> io::Result<OwnedFd> {
        if self.fd.strong_count() == 0 {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn notify(&self) {
        // Keep both ends live through the write, even if Wake drops meanwhile.
        let Some(pair) = self.fd.upgrade() else {
            return;
        };
        loop {
            match rustix::io::write(&pair.writer, &[1]) {
                // A full pipe is already readable.
                Ok(1) | Err(Errno::AGAIN) => return,
                Err(Errno::INTR) => continue,
                result => panic!("owned wake pipe notification failed: {result:?}"),
            }
        }
    }
}
