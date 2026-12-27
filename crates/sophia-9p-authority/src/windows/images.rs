//! What Session calls for an application with an image grant.
use sophia_9p::{ConnectionId, Errno};
use sophia_protocol::application_files::WindowName;
use sophia_protocol::pixel_ring::{
    ChannelClosedReason, OutcomeCause, PresentedResult, RingRefusedReason,
};

use super::pixel_channel::ChannelState;
use super::pixels::{FrameCopy, PixelWork, RingWork, WindowPixels};
use super::{Node, PixelGrant, Window, WindowExport};

impl WindowExport {
    /// The next thing to do for this connection. Take all of it in each turn.
    pub fn pixel_work(&mut self, connection: ConnectionId) -> Option<PixelWork> {
        self.clients.get_mut(&connection)?.work.pop_front()
    }

    /// The image channel's Hello was accepted. False if the channel has ended.
    pub fn channel_opened(&mut self, connection: ConnectionId) -> bool {
        let client = self.clients.get_mut(&connection);
        let Some(channel) = client.and_then(|client| client.channel.as_mut()) else {
            return false;
        };
        let waiting = channel.state == ChannelState::Waiting;
        if waiting {
            channel.state = ChannelState::Open;
        }
        waiting
    }

    /// The image channel or the grant has ended, for as long as the connection
    /// lives. Every ring ends. Accepted frames stay.
    pub fn end_images(&mut self, connection: ConnectionId, reason: ChannelClosedReason) {
        let Some(client) = self.clients.get_mut(&connection) else {
            return;
        };
        let Some(channel) = &mut client.channel else {
            return;
        };
        if matches!(channel.state, ChannelState::Closed(_)) {
            return;
        }
        channel.state = ChannelState::Closed(reason);
        for window in client.windows.values_mut() {
            let pixels = window.pixels.as_mut();
            let ended = pixels.and_then(|pixels| pixels.end_grant(&channel.grant));
            client.work.extend(ended);
        }
    }

    /// Session created the source and sent it, or refuses the request. False if
    /// the ring is not granted: drop the source.
    pub fn ring_created(
        &mut self,
        connection: ConnectionId,
        work: &RingWork,
        created: Result<(), RingRefusedReason>,
    ) -> bool {
        let now = self.now;
        self.pixels(connection, work.window)
            .is_some_and(|(grant, pixels)| pixels.created(&grant, work.ring, now, created))
    }

    /// Session protected the source and mapped it, or refuses the ring. False
    /// if the ring is not ready: drop the source.
    pub fn ring_secured(
        &mut self,
        connection: ConnectionId,
        work: &RingWork,
        secured: Result<(), RingRefusedReason>,
    ) -> bool {
        let now = self.now;
        self.pixels(connection, work.window)
            .is_some_and(|(grant, pixels)| pixels.secured(&grant, work.ring, now, secured))
    }

    /// The window's next frame to copy. Ask with a private image at hand, and
    /// answer each with `frame_copied`.
    pub fn next_copy(&mut self, connection: ConnectionId, name: WindowName) -> Option<FrameCopy> {
        let window = self.window(connection, name)?;
        window.pixels.as_mut()?.take_copy(&window.queue.configures)
    }

    /// True: the frame is accepted, so hand its image to Engine. False: drop it.
    pub fn frame_copied(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        frame: u64,
        result: Result<(), OutcomeCause>,
    ) -> bool {
        let Some(Window { pixels, queue, .. }) = self.window(connection, name) else {
            return false;
        };
        pixels
            .as_mut()
            .is_some_and(|pixels| pixels.copied(&mut queue.configures, frame, result))
    }

    /// Whether Engine showed an accepted frame. False if that was told before.
    pub fn frame_presented(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        frame: u64,
        result: PresentedResult,
    ) -> bool {
        self.pixels(connection, name)
            .is_some_and(|(_, pixels)| pixels.presented(frame, result))
    }

    fn pixels(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
    ) -> Option<(PixelGrant, &mut WindowPixels)> {
        let client = self.clients.get_mut(&connection)?;
        let grant = client.channel.as_ref()?.grant;
        Some((grant, client.windows.get_mut(&name)?.pixels.as_mut()?))
    }

    pub(super) fn write_ring(
        &mut self,
        node: &Node,
        name: WindowName,
        data: &[u8],
    ) -> Result<(), Errno> {
        let now = self.now;
        let client = self.client(node)?;
        let window = client.windows.get_mut(&name).ok_or(Errno::ESTALE)?;
        let (Some(channel), Some(pixels)) = (&client.channel, &mut window.pixels) else {
            return Err(Errno::ESTALE);
        };
        let granted = (&channel.grant, channel.state);
        let work = pixels.control(granted, name, &mut client.next_ring, now, data)?;
        client.work.extend(work);
        Ok(())
    }

    pub(super) fn write_frames(
        &mut self,
        node: &Node,
        name: WindowName,
        data: &[u8],
    ) -> Result<(), Errno> {
        let client = self.client(node)?;
        let window = client.windows.get_mut(&name).ok_or(Errno::ESTALE)?;
        let (Some(channel), Some(pixels)) = (&client.channel, &mut window.pixels) else {
            return Err(Errno::ESTALE);
        };
        let sent = window.queue.last_serial();
        pixels.offer(&channel.grant, &window.queue.configures, sent, data)
    }
}
