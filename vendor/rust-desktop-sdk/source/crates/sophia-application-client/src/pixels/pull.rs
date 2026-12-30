//! One full-image loan per window. Authenticate the launch first, send Hello
//! over the checked image channel, and wait for ChannelReady before Create.
//! Drop the writer on revocation, timeout or ambiguous completion.
use super::{Channel, Configure, Error, Grant, Result, SessionSource, Settings, Version};
use crate::{Client, File};
use sophia_shared_memory::{MAX_BYTES, PullMap};
use sophia_shell_protocol::{
    ContentAllocationId, ContentGrant, ContentOutputId, ContentResourceId,
    pixel_records::{Binding, Frame},
};
use std::os::fd::{AsFd, BorrowedFd};

impl Settings {
    pub fn pull(bytes: &[u8]) -> Result<Self> {
        let Self(channel, _) = Self::read(bytes)?;
        Ok(Self(channel, Version::Pull))
    }

    /// Both sockets must belong to the same live Session before Hello.
    pub fn pull_hello(&self, client: &Client, image: BorrowedFd<'_>) -> Result<[u8; 40]> {
        if self.1 != Version::Pull || client.pull_channel != Some(*self.0) || client.channel_ready {
            return Err(Error::Invalid);
        }
        sophia_ring_transport::local::same_peer(client.as_fd(), image)
            .map_err(|_| Error::Invalid)?;
        Ok(self.hello())
    }
}

fn geometry(channel: &Channel, config: Configure, capacity: u64) -> Result<(Binding, usize)> {
    if config.window == 0 {
        return Err(Error::Invalid);
    }
    let limit = capacity
        .min(channel.max_slot_bytes)
        .min(channel.max_grant_bytes)
        .min(MAX_BYTES as u64);
    let (width, height, bytes) =
        config.checked_size((channel.max_width, channel.max_height), limit)?;
    let e = channel.epochs;
    Ok((
        Binding {
            prefix: *b"SP1",
            grant: ContentGrant {
                connection_epoch: e.connection_epoch,
                content_grant_epoch: e.content_grant_epoch,
            },
            channel: e.channel_generation,
            allocation: ContentAllocationId {
                id: config.window,
                generation: 1,
            },
            output: ContentOutputId {
                id: e.channel_generation,
                generation: e.content_grant_epoch,
            },
            width,
            height,
        },
        bytes as usize,
    ))
}

fn authorized(client: &Client, channel: &Channel, config: Configure) -> Result<()> {
    let event = client
        .files
        .get(&File::Events(config.window))
        .ok_or(Error::Invalid)?;
    if client.failed
        || !client.channel_ready
        || client.pull_channel.as_ref() != Some(channel)
        || event.ended
        || event.ack.is_some()
        || event.configure != Some((config.serial, config.width, config.height, config.scale))
    {
        return Err(Error::Stale);
    }
    Ok(())
}

impl Grant {
    /// The packet must accompany the sole descriptor from the checked image socket.
    /// The second discovery comes from the newly opened window file at offset zero.
    pub fn bind_pull(
        &self,
        client: &Client,
        config: Configure,
        packet: &[u8],
        discovery: &[u8],
        fd: SessionSource,
    ) -> Result<Writer> {
        if self.1 != Version::Pull {
            return Err(Error::Invalid);
        }
        authorized(client, &self.0, config)?;
        let (binding, capacity) = geometry(&self.0, config, MAX_BYTES as u64)?;
        if packet != discovery || discovery != binding.discovery(config.serial) {
            return Err(Error::Invalid);
        }
        let source = PullMap::bind(fd, capacity).map_err(|_| Error::Invalid)?;
        Ok(Writer {
            source,
            channel: *self.0,
            window: config.window,
            capacity: capacity as u64,
            number: 0,
            sequence: 0,
            phase: Phase::Free,
        })
    }
}

enum Phase {
    Free,
    Request(Frame),
    Status(Frame),
    Release(Frame, bool),
    Abandoned,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Receipt {
    Requested,
    Outcome { cancelled: bool },
    Released,
}

pub struct Writer {
    source: PullMap,
    channel: Channel,
    window: u64,
    capacity: u64,
    number: u64,
    sequence: u64,
    phase: Phase,
}

impl Writer {
    pub fn free(&self) -> bool {
        matches!(self.phase, Phase::Free)
    }

    pub fn dimensions(&self, config: Configure) -> Result<(u32, u32)> {
        if config.window != self.window {
            return Err(Error::Stale);
        }
        let (binding, _) = geometry(&self.channel, config, self.capacity)?;
        Ok((binding.width, binding.height))
    }

    /// Submit once. Wait for Written before reading Q, status, then release.
    /// No retry on an ambiguous write. The callback must paint the whole image.
    pub fn submit(
        &mut self,
        client: &mut Client,
        config: Configure,
        paint: impl FnOnce(&mut [u8]) -> bool,
    ) -> Result<u64> {
        if !self.free() {
            return Err(Error::Busy);
        }
        if config.window != self.window {
            return Err(Error::Stale);
        }
        authorized(client, &self.channel, config)?;
        let (binding, bytes) = geometry(&self.channel, config, self.capacity)?;
        let n = self.number.checked_add(1).ok_or(Error::Exhausted)?;
        self.sequence.checked_add(3).ok_or(Error::Exhausted)?;
        let frame = binding.frame(
            n,
            ContentResourceId {
                id: 1,
                generation: n,
            },
        );
        self.phase = Phase::Abandoned;
        if !paint(&mut self.source.pixels()[..bytes]) {
            return Err(Error::Invalid);
        }
        client
            .write(
                File::PixelPull(self.window),
                &frame.offer(config.serial),
                false,
            )
            .map_err(|_| Error::Abandoned)?;
        self.number = n;
        self.phase = Phase::Request(frame);
        Ok(n)
    }

    /// Consume the next whole response. Only Released restores write credit.
    pub fn receipt(&mut self, bytes: &[u8]) -> Result<Receipt> {
        self.sequence = self.sequence.checked_add(1).ok_or(Error::Exhausted)?;
        self.phase.receipt(self.sequence, bytes)
    }
}

impl Phase {
    fn receipt(&mut self, seq: u64, bytes: &[u8]) -> Result<Receipt> {
        let previous = std::mem::replace(self, Phase::Abandoned);
        let (next, receipt) = match previous {
            Phase::Request(frame) if bytes == frame.request(seq) => {
                (Phase::Status(frame), Receipt::Requested)
            }
            Phase::Request(frame)
                if frame.status(seq, bytes, true).map_err(|_| Error::Invalid)? =>
            {
                (
                    Phase::Release(frame, true),
                    Receipt::Outcome { cancelled: true },
                )
            }
            Phase::Status(frame) => {
                let cancelled = !frame.accepted(seq, bytes).map_err(|_| Error::Invalid)?;
                if cancelled && !frame.status(seq, bytes, true).map_err(|_| Error::Invalid)? {
                    return Err(Error::Invalid);
                }
                (
                    Phase::Release(frame, cancelled),
                    Receipt::Outcome { cancelled },
                )
            }
            Phase::Release(frame, cancelled) if bytes == frame.return_loan(seq, cancelled) => {
                (Phase::Free, Receipt::Released)
            }
            _ => return Err(Error::Invalid),
        };
        *self = next;
        Ok(receipt)
    }
}

#[cfg(test)]
#[path = "../../tests/support/pull.rs"]
mod tests;
