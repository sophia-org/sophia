//! What Session calls for an application with an image grant.
use sophia_9p::{ConnectionId, Errno};
use sophia_protocol::application_files::WindowName;
use sophia_protocol::pixel_ring::{
    ChannelClosedReason, OutcomeCause, PresentedResult, RingRef, RingRefusedReason,
};

use super::accepted::Unwanted;
use super::pixel_channel::ChannelState;
use super::pixels::{FrameCopy, PixelWork, RingWork, Shared, WindowPixels};
use super::{Client, Node, Window, WindowExport};

// The private transfer trial borrows the application's real Create and
// Configure history. It has no ring, mapping or public frame records.
#[cfg(any(test, feature = "test-support"))]
impl WindowExport {
    fn transfer_size(
        &self,
        connection: ConnectionId,
        name: WindowName,
        grant: super::PixelGrant,
        serial: u64,
    ) -> Option<super::configures::Sized> {
        let client = self.clients.get(&connection)?;
        let channel = client.channel.as_ref()?;
        if channel.state != ChannelState::Open || channel.grant != grant {
            return None;
        }
        let window = client.windows.get(&name)?;
        #[cfg(feature = "test-support")]
        if !grant.uses_ring() && serial == 1 && !window.queue.first_configure_acknowledged() {
            return None;
        }
        if window.pixels.as_ref()?.requested_ring() {
            return None;
        }
        window.queue.configures.live(serial)
    }

    /// Pixel dimensions of a Configure actually read by this window.
    pub fn transfer_configure(
        &self,
        connection: ConnectionId,
        name: WindowName,
        grant: super::PixelGrant,
        serial: u64,
    ) -> Option<(u32, u32)> {
        let size = self.transfer_size(connection, name, grant, serial)?;
        Some((size.width.try_into().ok()?, size.height.try_into().ok()?))
    }

    /// Only a complete image may answer a Configure and retire older sizes.
    pub fn accept_transfer(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        grant: super::PixelGrant,
        serial: u64,
    ) -> bool {
        let Some(size) = self.transfer_size(connection, name, grant, serial) else {
            return false;
        };
        let Some(window) = self.window(connection, name) else {
            return false;
        };
        window.queue.configures.accepted(size);
        true
    }
}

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
    /// lives. Every ring and all returned memory end. Accepted frames stay.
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
        #[cfg(feature = "test-support")]
        for window in client.windows.values_mut() {
            window.pull = None;
        }
        client.for_pixels(self.now, |shared, pixels| pixels.end_grant(shared));
        let revoked = client.rings.revoke();
        client.work.extend(revoked.map(PixelWork::End));
    }

    /// Session created the source and sent it, or refuses the request. False if
    /// the ring is not granted: drop the source.
    pub fn ring_created(
        &mut self,
        connection: ConnectionId,
        work: &RingWork,
        created: Result<(), RingRefusedReason>,
    ) -> bool {
        self.pixels(connection, work.window)
            .is_some_and(|(mut shared, window)| {
                let pixels = window.pixels.as_mut();
                pixels.is_some_and(|pixels| pixels.created(&mut shared, work.ring, created))
            })
    }

    /// Session protected the source and mapped it, or refuses the ring. False
    /// if the ring is not ready: drop the source.
    pub fn ring_secured(
        &mut self,
        connection: ConnectionId,
        work: &RingWork,
        secured: Result<(), RingRefusedReason>,
    ) -> bool {
        self.pixels(connection, work.window)
            .is_some_and(|(mut shared, window)| {
                let pixels = window.pixels.as_mut();
                pixels.is_some_and(|pixels| pixels.secured(&mut shared, work.ring, secured))
            })
    }

    /// The window's next frame to copy. `has_image` says whether a private image
    /// of a ring is at hand. Answer each frame with `frame_copied`.
    pub fn next_copy(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        has_image: impl Fn(RingRef) -> bool,
    ) -> Option<FrameCopy> {
        let (mut shared, window) = self.pixels(connection, name)?;
        let pixels = window.pixels.as_mut()?;
        pixels.take_copy(&mut shared, &window.queue.configures, has_image)
    }

    /// The next accepted frame of the window that Session asks Engine for, after
    /// `next_copy` had nothing more. `frame_presented` ends it once Engine has
    /// given it back.
    pub fn next_unwanted(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        has_image: impl Fn(RingRef) -> bool,
    ) -> Option<Unwanted> {
        let window = self.window(connection, name)?;
        let pixels = window.pixels.as_mut()?;
        pixels.unwanted(&window.queue.configures, has_image)
    }

    /// Whether a free private image of this ring may still be needed. If not,
    /// credit it.
    pub fn ring_draws(&self, connection: ConnectionId, name: WindowName, ring: RingRef) -> bool {
        let client = self.clients.get(&connection);
        client
            .and_then(|client| client.windows.get(&name)?.pixels.as_ref())
            .is_some_and(|pixels| pixels.draws(ring))
    }

    /// True: the frame is accepted, so hand its image to Engine. False: drop it.
    pub fn frame_copied(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        frame: u64,
        result: Result<(), OutcomeCause>,
    ) -> bool {
        let Some((mut shared, Window { pixels, queue, .. })) = self.pixels(connection, name) else {
            return false;
        };
        pixels
            .as_mut()
            .is_some_and(|pixels| pixels.copied(&mut shared, &mut queue.configures, frame, result))
    }

    /// Whether Engine showed an accepted frame. False if that was told before.
    pub fn frame_presented(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        frame: u64,
        result: PresentedResult,
    ) -> bool {
        let window = self.window(connection, name);
        window
            .and_then(|window| window.pixels.as_mut())
            .is_some_and(|pixels| pixels.presented(frame, result))
    }

    fn pixels(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
    ) -> Option<(Shared<'_>, &mut Window)> {
        let now = self.now;
        self.clients.get_mut(&connection)?.pixels(now, name)
    }

    pub(super) fn write_ring(
        &mut self,
        node: &Node,
        name: WindowName,
        data: &[u8],
    ) -> Result<(), Errno> {
        let now = self.now;
        let client = self.client(node)?;
        client.ring_grant().ok_or(Errno::ESTALE)?;
        let windows = client.windows.values();
        let live: Vec<_> = windows
            .filter_map(|window| window.pixels.as_ref())
            .flat_map(WindowPixels::named)
            .collect();
        let (mut shared, window) = client.pixels(now, name).ok_or(Errno::ESTALE)?;
        let pixels = window.pixels.as_mut().ok_or(Errno::ESTALE)?;
        pixels.control(&mut shared, &live, name, data)
    }

    pub(super) fn write_frames(
        &mut self,
        node: &Node,
        name: WindowName,
        data: &[u8],
    ) -> Result<(), Errno> {
        let client = self.client(node)?;
        client.ring_grant().ok_or(Errno::ESTALE)?;
        let window = client.windows.get_mut(&name).ok_or(Errno::ESTALE)?;
        let (Some(channel), Some(pixels)) = (&client.channel, &mut window.pixels) else {
            return Err(Errno::ESTALE);
        };
        let sent = window.queue.last_serial();
        pixels.offer(&channel.grant, &window.queue.configures, sent, data)
    }
}

impl Client {
    /// None without an image grant or without the window.
    fn pixels(&mut self, now: u64, name: WindowName) -> Option<(Shared<'_>, &mut Window)> {
        let channel = self.channel.as_ref()?;
        let shared = Shared {
            grant: &channel.grant,
            channel: channel.state,
            rings: &mut self.rings,
            work: &mut self.work,
            now,
        };
        Some((shared, self.windows.get_mut(&name)?))
    }

    pub(super) fn for_pixels(
        &mut self,
        now: u64,
        mut each: impl FnMut(&mut Shared<'_>, &mut WindowPixels),
    ) {
        let names: Vec<_> = self.windows.keys().copied().collect();
        for name in names {
            if let Some((mut shared, window)) = self.pixels(now, name)
                && let Some(pixels) = &mut window.pixels
            {
                each(&mut shared, pixels);
            }
        }
    }
}
