//! Guest-only source handoff after the authenticated image Hello and first
//! Configure. The caller pairs the funded file with this window, checks the
//! lease on each attempt and marks it sent exactly once. Retry only WouldBlock.
use super::*;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{OFlags, SealFlags, fcntl_get_seals, fcntl_getfl};
use rustix::io::{FdFlags, fcntl_getfd};
use std::{fs::File, io};

const WIDTH: u64 = 1920;
const HEIGHT: u64 = 512;

fn matches_window(bytes: &[u8], epochs: Epochs, window: WindowName) -> bool {
    let Ok(target) = window_target(window.as_bytes()) else {
        return false;
    };
    let words = [
        epochs.connection_epoch,
        epochs.content_grant_epoch,
        epochs.channel_generation,
        1, // first Configure
        target,
        1,
        epochs.channel_generation,
        epochs.content_grant_epoch,
        WIDTH,
        HEIGHT,
    ];
    bytes.len() == 88
        && &bytes[..4] == b"SP1D"
        && bytes[4..8] == 88u32.to_le_bytes()
        && bytes[8..].chunks_exact(8).eq(words.map(u64::to_le_bytes))
}

fn validate(file: &File) -> io::Result<()> {
    let flags = fcntl_getfl(file)?;
    let seals = fcntl_get_seals(file)?;
    let meta = file.metadata()?;
    if flags & OFlags::ACCMODE != OFlags::RDWR
        || flags.intersects(OFlags::APPEND | OFlags::PATH)
        || !fcntl_getfd(file)?.contains(FdFlags::CLOEXEC)
        || seals != (SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL)
        || !meta.is_file()
        || meta.len() != WIDTH * HEIGHT * 4
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

impl ApplicationImages {
    pub(in crate::namespace_launch) fn send_pull_source(
        &self,
        file: &File,
        discovery: &[u8; 88],
    ) -> io::Result<()> {
        let channel = self.channel.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let epochs = self.grant.channel().epochs;
        if !self
            .windows
            .keys()
            .any(|&w| matches_window(discovery, epochs, w))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        validate(file)?;
        let rights = [file.as_fd()];
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
        let n = sendmsg(
            channel,
            &[IoSlice::new(discovery)],
            &mut control,
            SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
        )?;
        if n != discovery.len() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        Ok(())
    }
}

impl Application {
    pub(super) fn pull_source(&self) -> (File, Vec<u8>) {
        assert_eq!(self.configured.0, 1);
        let mut fds = [PollFd::new(&self.channel, PollFlags::IN)];
        let timeout = Timespec::try_from(LIMIT).unwrap();
        assert_eq!(poll(&mut fds, Some(&timeout)).unwrap(), 1);
        assert_eq!(fds[0].revents(), PollFlags::IN);
        // The shared receiver rejects truncated packets and closes ancillary
        // descriptors on failure. Never search ahead past an unrelated packet.
        let mut packet = receive_image_datagram(self.channel.as_fd())
            .unwrap()
            .expect("missing pull source");
        assert!(matches_window(packet.bytes(), self.epochs, self.window));
        assert_eq!(packet.descriptor_count(), 1);
        let file = File::from(packet.take_descriptor(0).unwrap());
        validate(&file).expect("invalid pull source");
        (file, packet.bytes().to_vec())
    }
}
