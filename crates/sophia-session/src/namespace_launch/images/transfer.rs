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

pub(super) enum Lane {
    Unbound,
    Active(Box<Transfer>),
    Closed,
}

pub(super) struct Transfer {
    receiver: Receiver<Stream>,
    scope: Scope,
    answered: Option<u64>,
    pending: Option<u64>,
}

impl Lane {
    pub(super) fn invalidate(&mut self) {
        if let Self::Active(active) = self {
            active.receiver.invalidate_baseline();
        }
    }

    fn active(&mut self) -> Result<&mut Transfer, Failure> {
        match self {
            Self::Active(active) => Ok(active),
            Self::Unbound => Err(Failure::Stale),
            Self::Closed => Err(Failure::Closed),
        }
    }
}

impl ApplicationImages {
    fn lane(&mut self, id: ConnectionId, name: WindowName) -> Result<&mut Lane, Failure> {
        if !self.is_open() || self.connection != Some(id) {
            return Err(Failure::Stale);
        }
        Ok(&mut self.windows.get_mut(&name).ok_or(Failure::Stale)?.transfer)
    }

    pub(super) fn transfer_bind(
        &mut self,
        files: &WindowExport,
        id: ConnectionId,
        name: WindowName,
        serial: u64,
        input: UnixStream,
        capacity: usize,
    ) -> Result<(), Failure> {
        if !matches!(self.lane(id, name)?, Lane::Unbound) {
            return Err(Failure::Busy);
        }
        let (width, height) = files
            .transfer_configure(id, name, self.grant, serial)
            .ok_or(Failure::Stale)?;
        let limits = self.grant.channel();
        if capacity as u64 > limits.max_slot_bytes
            || width > limits.max_width
            || height > limits.max_height
            || u64::from(width) * u64::from(height) > capacity as u64 / 4
        {
            return Err(Failure::Invalid);
        }
        let window = self.windows.get_mut(&name).ok_or(Failure::Stale)?;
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
        let released = self.released.clone();
        let receiver = Receiver::supplied(
            Stream(input),
            grant,
            &self.budget,
            |bytes| bytes.len(),
            move || released(),
        )?;
        window.transfer = Lane::Active(Box::new(Transfer {
            receiver,
            scope,
            answered: None,
            pending: None,
        }));
        Ok(())
    }

    pub(super) fn transfer_begin(
        &mut self,
        files: &WindowExport,
        id: ConnectionId,
        name: WindowName,
        serial: u64,
        mut offer: Offer,
        now: Instant,
    ) -> Result<Request, Failure> {
        let grant = self.grant;
        let active = self.lane(id, name)?.active()?;
        let size = files
            .transfer_configure(id, name, grant, serial)
            .ok_or(Failure::Stale)?;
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

    fn pending_transfer(
        &mut self,
        files: &WindowExport,
        id: ConnectionId,
        name: WindowName,
    ) -> Result<(&mut Transfer, u64), Failure> {
        let grant = self.grant;
        let lane = self.lane(id, name)?;
        let serial = lane.active()?.pending.ok_or(Failure::Incomplete)?;
        if files.transfer_configure(id, name, grant, serial).is_none() {
            *lane = Lane::Closed;
            return Err(Failure::Stale);
        }
        Ok((lane.active()?, serial))
    }

    pub(super) fn transfer_turn(
        &mut self,
        files: &WindowExport,
        id: ConnectionId,
        name: WindowName,
        now: Instant,
    ) -> Result<Step, Failure> {
        let (active, _) = self.pending_transfer(files, id, name)?;
        let step = active.receiver.turn(active.scope, now);
        if step.is_err() {
            self.transfer_cancel(name);
        }
        step
    }

    pub(super) fn transfer_publish(
        &mut self,
        files: &mut WindowExport,
        id: ConnectionId,
        name: WindowName,
    ) -> Result<ImageEvent, Failure> {
        let (grant, engine) = (self.grant, self.engine);
        let (active, serial) = self.pending_transfer(files, id, name)?;
        active.receiver.publish(active.scope)?;
        let image = active
            .receiver
            .reference(active.scope, engine)
            .ok_or(Failure::Closed)?;
        if !files.accept_transfer(id, name, grant, serial) {
            self.transfer_cancel(name);
            return Err(Failure::Stale);
        }
        active.pending = None;
        active.answered = Some(serial);
        Ok(ImageEvent::Accepted(name, image))
    }

    pub(super) fn transfer_cancel(&mut self, name: WindowName) {
        if let Some(window) = self.windows.get_mut(&name) {
            window.transfer = Lane::Closed;
        }
    }
}
