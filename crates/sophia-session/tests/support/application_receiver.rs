//! Private ordinary-window proof. The fixture supplies a byte stream and
//! backing receipt. The window export checks the grant and Configure.
use super::*;
use sophia_runtime::private_transfer::{
    Failure, Grant, Input, MAX_TURN, Offer, Receiver, Request, Scope, Step, Target,
};
use std::io::{self, IoSliceMut, Read};
use std::os::unix::net::UnixStream;

struct Stream(UnixStream);

impl Input for Stream {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(to)
    }
}

pub(super) struct Transfer {
    receiver: Receiver<Stream>,
    scope: Scope,
    answered: Option<u64>,
    pending: Option<u64>,
}

impl Owner {
    pub(super) fn transfer_bind(
        &mut self,
        name: WindowName,
        serial: u64,
        input: UnixStream,
        capacity: usize,
    ) -> Result<(), Failure> {
        if !self.images.is_open() {
            return Err(Failure::Stale);
        }
        if self.receivers.contains_key(&name) {
            return Err(Failure::Busy);
        }
        let (width, height) = self
            .files
            .transfer_configure(ID, name, self.images.grant, serial)
            .ok_or(Failure::Stale)?;
        let limits = self.images.grant.channel();
        if capacity as u64 > limits.max_slot_bytes
            || width > limits.max_width
            || height > limits.max_height
            || u64::from(width) * u64::from(height) > capacity as u64 / 4
        {
            return Err(Failure::Invalid);
        }
        let window = self.images.windows.get(&name).ok_or(Failure::Stale)?;
        let epochs = limits.epochs;
        let scope = Scope {
            connection: epochs.connection_epoch,
            grant: epochs.content_grant_epoch,
            channel: epochs.channel_generation,
            target: Target::Window(window.surface),
        };
        let grant = Grant {
            scope,
            max_width: limits.max_width.try_into().map_err(|_| Failure::Invalid)?,
            max_height: limits.max_height.try_into().map_err(|_| Failure::Invalid)?,
            capacity,
            // Fixture allowance only, not evidence of host socket accounting.
            queue_bytes: MAX_TURN as u64,
        };
        input.set_nonblocking(true).map_err(|_| Failure::Link)?;
        let released = self.images.released.clone();
        let receiver = Receiver::supplied(
            Stream(input),
            grant,
            &self.images.budget,
            |bytes| bytes.len(),
            move || released(),
        )?;
        self.receivers.insert(
            name,
            Some(Transfer {
                receiver,
                scope,
                answered: None,
                pending: None,
            }),
        );
        Ok(())
    }

    // A closed lane must not take bytes for another window or generation.
    fn active(&mut self, name: WindowName) -> Result<&mut Transfer, Failure> {
        let lane = self.receivers.get_mut(&name).ok_or(Failure::Stale)?;
        let active = lane.as_ref().ok_or(Failure::Closed)?;
        let current = self
            .images
            .windows
            .get(&name)
            .map(|w| Target::Window(w.surface));
        if !self.images.is_open()
            || current != Some(active.scope.target)
            || active.pending.is_some_and(|serial| {
                self.files
                    .transfer_configure(ID, name, self.images.grant, serial)
                    .is_none()
            })
        {
            *lane = None;
            return Err(Failure::Stale);
        }
        lane.as_mut().ok_or(Failure::Closed)
    }

    pub(super) fn transfer_begin(
        &mut self,
        name: WindowName,
        serial: u64,
        mut offer: Offer,
        now: Instant,
    ) -> Result<Request, Failure> {
        let grant = self.images.grant;
        let size = self
            .files
            .transfer_configure(ID, name, grant, serial)
            .ok_or(Failure::Stale)?;
        let active = self.active(name)?;
        let Size { width, height } = offer.layout.size;
        if (width as u32, height as u32) != size
            || (active.answered != Some(serial)
                && offer.damage
                    != (Rect {
                        x: 0,
                        y: 0,
                        width,
                        height,
                    }))
        {
            return Err(Failure::Invalid);
        }
        let limit = Duration::from_millis(grant.channel().validation_timeout_ms.into());
        offer.deadline = offer.deadline.min(now + limit);
        let request = active.receiver.begin(active.scope, offer, now)?;
        active.pending = Some(serial);
        Ok(request)
    }

    pub(super) fn transfer_turn(
        &mut self,
        name: WindowName,
        now: Instant,
    ) -> Result<Step, Failure> {
        let active = self.active(name)?;
        let step = active.receiver.turn(active.scope, now);
        if step.is_err() {
            self.receivers.insert(name, None);
        }
        step
    }

    pub(super) fn transfer_publish(&mut self, name: WindowName) -> Result<ImageEvent, Failure> {
        let (grant, engine) = (self.images.grant, self.images.engine);
        let active = self.active(name)?;
        let serial = active.pending.ok_or(Failure::Incomplete)?;
        active.receiver.publish(active.scope)?;
        let image = active
            .receiver
            .reference(active.scope, engine)
            .ok_or(Failure::Closed)?;
        active.pending = None;
        active.answered = Some(serial);
        if !self.files.accept_transfer(ID, name, grant, serial) {
            self.receivers.insert(name, None);
            return Err(Failure::Stale);
        }
        Ok(ImageEvent::Accepted(name, image))
    }
}
