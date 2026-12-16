//! Non-image binding on a dedicated, already authorized descriptor channel.
//! Scope and grant checks belong to the owner of the ordinary 9P connection.
use crate::{invalid, packet::send_file, rights::receive_rights};
use rustix::net::{SocketType, sockopt};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;

pub const BYTES: usize = 72;
pub const NAME: &[u8] = b"transport-ring-v1";

/// No Debug implementation. These bytes include a single-use challenge.
pub struct Binding([u8; BYTES]);

#[derive(Clone, Copy)]
pub enum Packet {
    Offer,
    Ready,
}

impl Binding {
    pub fn new(generations: [u64; 4], challenge: [u8; 32]) -> io::Result<Self> {
        if generations.contains(&0) {
            return Err(invalid());
        }
        let mut bytes = [0; BYTES];
        bytes[..4].copy_from_slice(&(BYTES as u32).to_le_bytes());
        bytes[4..8].copy_from_slice(b"T1PR");
        for (dst, id) in bytes[8..40].chunks_exact_mut(8).zip(generations) {
            dst.copy_from_slice(&id.to_le_bytes());
        }
        bytes[40..].copy_from_slice(&challenge);
        Ok(Self(bytes))
    }

    pub fn parse(data: &[u8]) -> io::Result<Self> {
        if data.len() != BYTES
            || data[..4] != (BYTES as u32).to_le_bytes()
            || &data[4..8] != b"T1PR"
            || data[8..40].chunks_exact(8).any(|id| id == [0; 8])
        {
            return Err(invalid());
        }
        Ok(Self(data.try_into().map_err(|_| invalid())?))
    }
    pub fn prepare(&self) -> &[u8; BYTES] {
        &self.0
    }
    pub fn packet(&self, direction: Packet) -> [u8; BYTES] {
        let mut bytes = self.0;
        bytes[4..8].copy_from_slice(match direction {
            Packet::Offer => b"T1OF",
            Packet::Ready => b"T1RD",
        });
        bytes
    }
    pub fn send(&self, socket: BorrowedFd<'_>, direction: Packet, file: &File) -> io::Result<()> {
        send_file(socket, &self.packet(direction), file)
    }
    pub fn receive(
        &self,
        socket: BorrowedFd<'_>,
        direction: Packet,
        own: &File,
    ) -> io::Result<File> {
        let mut bytes = [0; BYTES];
        let mut rights = receive_rights(socket, &mut bytes)?;
        if rights.bytes != BYTES || rights.count != 1 {
            return Err(invalid());
        }
        // Always examine all challenge bytes, including on a prefix mismatch.
        let mut diff = 0u8;
        for (a, b) in bytes.into_iter().zip(self.packet(direction)) {
            diff |= std::hint::black_box(a ^ b);
        }
        if diff != 0 {
            return Err(invalid());
        }
        let peer = File::from(rights.descriptors[0].take().ok_or_else(invalid)?);
        if key(own)? == key(&peer)? {
            return Err(invalid());
        }
        Ok(peer)
    }
}

pub fn key(file: &File) -> io::Result<(u64, u64)> {
    let meta = file.metadata()?;
    Ok((meta.dev(), meta.ino()))
}

fn pin(socket: BorrowedFd<'_>) -> io::Result<OwnedFd> {
    let mut fd: libc::c_int = -1;
    let mut len = size_of_val(&fd) as libc::socklen_t;
    // SAFETY: both outputs are sized for the kernel's SO_PEERPIDFD result.
    let rc = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERPIDFD,
            (&raw mut fd).cast(),
            &mut len,
        )
    };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    if fd < 0 {
        return Err(invalid());
    }
    // SAFETY: getsockopt just installed this new descriptor.
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    if len as usize != size_of::<libc::c_int>() {
        return Err(invalid());
    }
    Ok(owned)
}

// A protected client sees PID zero for a host outside its PID namespace.
// rustix UCred requires a nonzero PID, so read the kernel record directly.
fn credentials(socket: BorrowedFd<'_>) -> io::Result<(i32, u32, u32)> {
    let mut who = libc::ucred {
        pid: -1,
        uid: 0,
        gid: 0,
    };
    let mut len = size_of_val(&who) as libc::socklen_t;
    // SAFETY: who and len are writable and sized for SO_PEERCRED.
    if unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut who).cast(),
            &mut len,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    if len as usize != size_of_val(&who) || who.pid < 0 {
        return Err(invalid());
    }
    Ok((who.pid, who.uid, who.gid))
}

/// Require simultaneous live kernel references. Hidden PIDs require
/// matching pidfs identities. Older anonymous pidfds share an inode.
pub fn same_peer(stream: BorrowedFd<'_>, side: BorrowedFd<'_>) -> io::Result<()> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let a = pin(stream)?;
    let b = pin(side)?;
    let x = credentials(stream)?;
    let y = credentials(side)?;
    if x.0 == 0 {
        const PID_FS_MAGIC: u64 = 0x50494446;
        let identity = |fd: &OwnedFd| -> io::Result<_> {
            if rustix::fs::fstatfs(fd)?.f_type as u64 != PID_FS_MAGIC {
                return Err(invalid());
            }
            let stat = rustix::fs::fstat(fd)?;
            Ok((stat.st_dev, stat.st_ino))
        };
        if identity(&a)? != identity(&b)? {
            return Err(invalid());
        }
    }
    let mut fds = [
        PollFd::new(&a, PollFlags::IN),
        PollFd::new(&b, PollFlags::IN),
    ];
    if sockopt::socket_type(side)? != SocketType::SEQPACKET
        || sockopt::socket_type(stream)? != SocketType::STREAM
        || x != y
        || poll(&mut fds, Some(&Timespec::default()))? != 0
    {
        return Err(invalid());
    }
    Ok(())
}
