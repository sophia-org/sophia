//! An application's image grant, and the file `pixel-channel-v1` or `-v2` that
//! tells it how to open its image channel. Contract: `docs/sophia-shared-pixel-memory.md`.
use sophia_9p::{Errno, ReadOutcome};
use sophia_protocol::pixel_ring::{
    Channel, ChannelClosed, ChannelClosedReason, ChannelReady, Checked, PixelRingError, Role,
};

use super::configures::pixels;

/// What Session grants one connection, as the application will read it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PixelGrant {
    channel: Checked<Channel>,
    /// The version 2 guarantee word. None: version 1, which promises them all.
    guarantees: Option<u64>,
    #[cfg(feature = "native-pixel-pull")]
    pull: bool,
}

impl PixelGrant {
    /// The serial of `channel` is not used.
    pub fn new(channel: Channel) -> Result<Self, PixelRingError> {
        let channel = Channel {
            serial: 1,
            ..channel
        };
        let channel = Checked::new(Role::Application, channel)?;
        Ok(Self {
            channel,
            guarantees: None,
            #[cfg(feature = "native-pixel-pull")]
            pull: false,
        })
    }

    /// Version 2, for a named program that agreed to its risks. `guarantees`
    /// says what this host has proved, and nothing that it has not.
    pub fn v2(channel: Channel, guarantees: u64) -> Result<Self, PixelRingError> {
        assert!(guarantees < 1 << 5, "an unassigned guarantee");
        Ok(Self {
            guarantees: Some(guarantees),
            ..Self::new(channel)?
        })
    }

    /// The same version and guarantees for a connection of its own.
    pub fn for_channel(&self, channel: Channel) -> Result<Self, PixelRingError> {
        Ok(Self {
            guarantees: self.guarantees,
            #[cfg(feature = "native-pixel-pull")]
            pull: self.pull,
            ..Self::new(channel)?
        })
    }

    /// Selects only the pull file for this grant, before login. It promises the
    /// application no guarantee. Contract: `docs/sophia-pixel-pull-v1.md`.
    #[cfg(feature = "native-pixel-pull")]
    #[must_use]
    pub fn with_pull(mut self) -> Self {
        self.pull = true;
        self.guarantees = Some(0);
        self
    }

    pub(super) fn uses_ring(&self) -> bool {
        #[cfg(feature = "native-pixel-pull")]
        {
            !self.pull
        }
        #[cfg(not(feature = "native-pixel-pull"))]
        {
            true
        }
    }

    pub fn version(&self) -> u16 {
        #[cfg(feature = "native-pixel-pull")]
        if self.pull {
            return 19;
        }
        if self.guarantees.is_none() { 1 } else { 2 }
    }

    pub fn guarantees(&self) -> Option<u64> {
        self.guarantees
    }

    pub(super) fn channel_file(&self) -> &'static [u8] {
        #[cfg(feature = "native-pixel-pull")]
        if self.pull {
            return b"pixel-channel-pull-v1";
        }
        match self.guarantees {
            None => b"pixel-channel-v1",
            Some(_) => b"pixel-channel-v2",
        }
    }

    pub(super) fn ring_file(&self) -> &'static [u8] {
        match self.guarantees {
            None => b"pixel-ring-v1",
            Some(_) => b"pixel-ring-v2",
        }
    }

    pub fn channel(&self) -> &Channel {
        &self.channel
    }

    /// Whether a window of this size can have the smallest ring, of two slots
    /// with two private images. Pull has one fixed source until new admission.
    pub(super) fn fits(
        &self,
        (width, height): (u32, u32),
        scale: u32,
        first_pixels: Option<u64>,
    ) -> bool {
        let (width, height) = (pixels(width, scale), pixels(height, scale));
        if width > u64::from(self.channel.max_width) || height > u64::from(self.channel.max_height)
        {
            return false;
        }
        if !self.uses_ring() && first_pixels.is_some_and(|limit| width * height > limit) {
            return false;
        }
        let bytes = width * height * 4;
        let smallest = 2 * (4096 + bytes.next_multiple_of(4096)) + 2 * bytes;
        bytes <= self.channel.max_slot_bytes && smallest <= self.channel.max_grant_bytes
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ChannelState {
    /// No Hello was accepted yet.
    Waiting,
    Open,
    Closed(ChannelClosedReason),
}

/// What an open file has told.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Told {
    #[default]
    Nothing,
    Channel,
    Ready,
    Closed,
}

pub(super) struct ChannelFile {
    pub(super) grant: PixelGrant,
    pub(super) state: ChannelState,
    pub(super) open: bool,
    told: Told,
    serial: u64,
}

impl ChannelFile {
    pub(super) fn new(grant: PixelGrant) -> Self {
        Self {
            grant,
            state: ChannelState::Waiting,
            open: false,
            told: Told::Nothing,
            serial: 0,
        }
    }

    /// Whether a window may be created now. Only version 1 permits Create
    /// before the owner accepts Hello.
    pub(super) fn may_create(&self) -> bool {
        match self.state {
            ChannelState::Waiting => self.grant.guarantees.is_none(),
            ChannelState::Open => true,
            ChannelState::Closed(_) => false,
        }
    }

    pub(super) fn release(&mut self) {
        (self.open, self.told) = (false, Told::Nothing);
    }

    pub(super) fn read(&mut self) -> Result<ReadOutcome, Errno> {
        let serial = self.serial + 1;
        let channel_generation = self.grant.channel.epochs.channel_generation;
        let role = Role::Application;
        let (record, told) = match (self.told, self.state) {
            (Told::Nothing, _) => {
                let channel = Channel {
                    serial,
                    ..*self.grant.channel
                };
                (
                    Checked::new(role, channel).map(|record| record.encode()),
                    Told::Channel,
                )
            }
            (Told::Closed, _) => return Ok(ReadOutcome::Ready(Vec::new())),
            (_, ChannelState::Closed(reason)) => {
                let closed = ChannelClosed {
                    serial,
                    channel_generation,
                    reason,
                };
                (
                    Checked::new(role, closed).map(|record| record.encode()),
                    Told::Closed,
                )
            }
            (Told::Channel, ChannelState::Open) => {
                let ready = ChannelReady {
                    serial,
                    channel_generation,
                };
                (
                    Checked::new(role, ready).map(|record| record.encode()),
                    Told::Ready,
                )
            }
            (Told::Channel, ChannelState::Waiting) | (Told::Ready, _) => {
                return Ok(ReadOutcome::Pending);
            }
        };
        let record = record.map_err(|_| Errno::EIO)?;
        (self.serial, self.told) = (serial, told);
        Ok(ReadOutcome::Ready(record))
    }
}
