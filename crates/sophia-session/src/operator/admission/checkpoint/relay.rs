//! One transport per private handoff. A watch created by the relay binds
//! its process lifetime and its report of SSH channel loss to the same socket.
use super::{Channel, Peer, Purpose, control, denied, links, owner};
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::time::Instant;

#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
mod service;
#[cfg(feature = "remote-login")]
pub(super) use service::Profile as ServiceProfile;
#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
pub use service::RelayProcess;

#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
#[derive(Clone, Copy)]
pub(super) enum Protocol {
    Trial,
    #[cfg(feature = "remote-login")]
    Login,
    #[cfg(feature = "remote-login")]
    Delegate,
}

#[cfg(feature = "remote-login")]
impl Protocol {
    pub fn login(purpose: Purpose, agent: bool) -> Self {
        if agent && purpose == Purpose::Admit {
            Self::Delegate
        } else {
            Self::Login
        }
    }
}

/// The trusted launcher supplies both pins and keeps its child unreaped
/// until handoff finishes. None of these values come from an SSH request.
#[derive(Clone, Copy, Debug)]
pub struct RelayRegistration {
    pub pid: u32,
    pub uid: u32,
    pub device_key: [u8; 32],
    pub host_key_sha256: [u8; 32],
}

impl RelayRegistration {
    /// Consume a fresh private packet socket off the owner loop. This
    /// supplies transport evidence only. Admission still requires proof.
    /// The relay keeps the sending end open until the owner accepts.
    ///
    /// # Errors
    /// Refuse late, malformed or mismatched reports and dead or busy peers.
    pub fn receive(&self, channel: OwnedFd, purpose: Purpose, end: Instant) -> io::Result<Peer> {
        control::check_pair(&channel)?;
        control::wait(&channel, Some(end), None)?;
        // Version, purpose, device key, host digest, then the complete SSH ID.
        const HEADER: usize = 8 + 1 + 32 + 32;
        let mut packet = [0; HEADER + 64];
        let mut rights = sophia_linux_peer::receive_rights(channel.as_fd(), &mut packet)?;
        let id = packet.get(HEADER..rights.bytes).ok_or_else(denied)?;
        let tag = match purpose {
            Purpose::Enroll => b'E',
            Purpose::Admit => b'A',
        };
        if rights.count != 1
            || !Channel::valid_ssh_id(id)
            || &packet[..8] != b"SOPHRL01"
            || packet[8] != tag
            || self.device_key == [0; 32]
            || self.host_key_sha256 == [0; 32]
            || packet[9..41] != self.device_key
            || packet[41..HEADER] != self.host_key_sha256
            || !owner::quiet(&channel)
        {
            return Err(denied());
        }
        let watch = UnixStream::from(rights.descriptors[0].take().ok_or_else(denied)?);
        let pidfd = links::pin_peer(&watch)?;
        let uid = sophia_linux_peer::socket_peer_uid(watch.as_fd(), self.pid)?;
        if uid != self.uid || Instant::now() >= end {
            return Err(denied());
        }
        Ok(Peer::from_relay(
            pidfd,
            watch,
            Some(purpose),
            self.device_key,
            self.host_key_sha256,
            id.to_vec(),
        ))
    }
}
