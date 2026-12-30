//! The application end of pixel-pull-v1. The authenticated auxiliary socket
//! delivers one source per window. All frame traffic stays on the window's
//! 9P file. A receiver and its deadlines belong to one window only.
use super::*;
use crate::namespace_launch::pressure::{self, Role};
use rustix::event::{PollFd, PollFlags};
use sophia_protocol::{
    ClientAdmissionContext, ContentGrant, ContentReason,
    application_files::WindowEnd,
    pixel_ring::window_target,
    shell_files::{ShellFileHeader, ShellFileKind, encode_shell_file_resource_status},
};
use sophia_runtime::{
    authenticated_files::AuthenticatedFiles,
    private_transfer::{Failure, Grant, Offer, Pull, Receiver, Scope, Step, Target, wire},
};
use std::{fs::File, io};

// Guest observation only. The owner must see the final return consumed
// by a read before asking the application to close.
#[cfg(all(test, t461_pull))]
pub(in crate::namespace_launch) static DRAINED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

type Login = AuthenticatedFiles<WindowExport>;

struct Route {
    id: ConnectionId,
    name: WindowName,
    grant: PixelGrant,
    scope: Scope,
    owner: ClientAdmissionContext,
}

impl Route {
    fn check(&self, files: &mut Login) -> io::Result<()> {
        if files.check_side_channel(self.id, Instant::now()) != Ok(self.owner) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    fn size(&self, files: &Login, serial: u64) -> Option<Size> {
        let (width, height) = files
            .files()
            .transfer_configure(self.id, self.name, self.grant, serial)?;
        let limits = self.grant.channel();
        if width > limits.max_width || height > limits.max_height {
            return None;
        }
        Some(Size {
            width: width.try_into().ok()?,
            height: height.try_into().ok()?,
        })
    }

    fn epochs(&self) -> [u64; 3] {
        [self.scope.connection, self.scope.grant, self.scope.channel]
    }

    fn sites(&self) -> io::Result<([u64; 2], [u64; 2])> {
        let window = window_target(self.name.as_bytes()).map_err(invalid)?;
        Ok(([window, 1], [self.scope.channel, self.scope.grant]))
    }

    fn deadline(&self) -> Instant {
        Instant::now() + Duration::from_millis(self.grant.channel().validation_timeout_ms.into())
    }
}

#[derive(Clone, Copy)]
struct Pending {
    loan: wire::Loan,
    serial: u64,
    offer: Offer,
}

pub(super) struct Lane {
    route: Route,
    receiver: Receiver<Pull>,
    source: Option<(File, [u8; 88], Instant)>,
    queued: Option<Pending>,
    reading: Option<Pending>,
    sequence: u64,
    // A cancellation before dispatch has two replies, an issued read three.
    last_offer: u64,
}

fn invalid(_: impl std::fmt::Debug) -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn extent(size: Size) -> io::Result<usize> {
    // The common ResourceStatus codec represents at most 4 MiB.
    usize::try_from(size.width)
        .ok()
        .and_then(|w| w.checked_mul(usize::try_from(size.height).ok()?))
        .and_then(|n| n.checked_mul(4))
        .filter(|&n| (4..=4 << 20).contains(&n))
        .ok_or(io::ErrorKind::InvalidData.into())
}

impl Lane {
    fn new(
        route: Route,
        files: &mut Login,
        size: Size,
        budget: &ImageBudget,
        released: Arc<dyn Fn() + Send + Sync>,
    ) -> io::Result<Option<Self>> {
        let capacity = extent(size)?;
        let limits = route.grant.channel();
        let grant = Grant {
            scope: route.scope,
            max_width: limits.max_width.try_into().map_err(invalid)?,
            max_height: limits.max_height.try_into().map_err(invalid)?,
            capacity,
            queue_bytes: Receiver::<Pull>::source_charge(capacity).map_err(invalid)?,
        };
        let Ok(_projection) = pressure::project(Role::Native, grant.queue_bytes.saturating_mul(3))
        else {
            return Ok(None);
        };
        let (allocation, output) = route.sites()?;
        let discovery = wire::discovery(
            true,
            route.epochs(),
            1,
            std::iter::once((allocation, output, size)),
        )
        .try_into()
        .map_err(invalid)?;
        let (receiver, source, _) = match Receiver::pull(grant, budget, move || released()) {
            Ok(opened) => opened,
            Err(Failure::Budget | Failure::Unbacked | Failure::Registration { .. }) => {
                return Ok(None);
            }
            Err(why) => return Err(io::Error::other(format!("window intake setup: {why:?}"))),
        };
        route.check(files)?;
        files
            .files_mut()
            .enable_pull(route.id, route.name, route.grant, discovery)
            .map_err(invalid)?;
        let deadline = route.deadline();
        Ok(Some(Self {
            route,
            receiver,
            source: Some((source, discovery, deadline)),
            queued: None,
            reading: None,
            sequence: 0,
            last_offer: 0,
        }))
    }

    fn send_source(&mut self, socket: &OwnedFd, files: &mut Login) -> io::Result<bool> {
        let Some((source, packet, deadline)) = &self.source else {
            return Ok(false);
        };
        if Instant::now() >= *deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.route.check(files)?;
        let rights = [source.as_fd()];
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        if !control.push(SendAncillaryMessage::ScmRights(&rights)) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let flags = SendFlags::DONTWAIT | SendFlags::NOSIGNAL;
        let sent = sendmsg(socket, &[IoSlice::new(packet)], &mut control, flags);
        if sent == Err(rustix::io::Errno::AGAIN) {
            return Ok(false);
        }
        // Even an uncertain send must not give this source allowance back.
        self.receiver.expose_window_source().map_err(invalid)?;
        if sent? != packet.len() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.source = None;
        Ok(true)
    }

    fn issue(&mut self, files: &mut Login) -> io::Result<bool> {
        let route = &self.route;
        if self.queued.is_none() {
            let Some(packet) = files
                .files_mut()
                .take_pull_offer(route.id, route.name, route.grant)
                .map_err(invalid)?
            else {
                return Ok(false);
            };
            let serial = u64::from_le_bytes(packet[88..96].try_into().expect("fixed record"));
            let msg =
                wire::Submission::decode(&packet, true, route.epochs(), serial).map_err(invalid)?;
            let frame = self
                .last_offer
                .checked_add(1)
                .ok_or_else(|| invalid("frame"))?;
            if (msg.allocation, msg.output) != route.sites()?
                || (
                    msg.loan.number,
                    msg.loan.resource.id,
                    msg.loan.resource.generation,
                ) != (frame, 1, frame)
                || self.sequence.checked_add(3).is_none()
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let size = route
                .size(files, serial)
                .ok_or(io::ErrorKind::InvalidData)?;
            self.last_offer = frame;
            self.queued = Some(Pending {
                loan: msg.loan,
                serial,
                offer: Offer {
                    layout: msg.layout(frame, size).map_err(invalid)?,
                    damage: msg.damage,
                    deadline: route.deadline(),
                },
            });
        }
        let pending = self.queued.expect("one offer");
        route.check(files)?;
        let now = Instant::now();
        if route.size(files, pending.serial) != Some(pending.offer.layout.size)
            || pressure::stop_new_reads(Role::Native)
            || now >= pending.offer.deadline
        {
            // The offer is still waiting for a spare. No job has been
            // dispatched, so the source can be returned without an SP1Q.
            self.queued = None;
            self.receiver.invalidate_baseline();
            return self.terminal(files, pending, ContentReason::Cancelled);
        }
        let request = match self.receiver.begin(route.scope, pending.offer, now) {
            Ok(request) => request,
            Err(Failure::Busy) => return Ok(false),
            Err(e) => return Err(invalid(e)),
        };
        self.sequence += 1;
        let q = pending
            .loan
            .event(true, route.scope, self.sequence, Ok(request));
        files
            .files_mut()
            .queue_pull(route.id, route.name, route.grant, &q)
            .map_err(invalid)?;
        if let Err(error) = self.receiver.dispatch_pull(route.scope) {
            return self.failed_read(files, error);
        }
        self.reading = self.queued.take();
        Ok(true)
    }

    fn finish(
        &mut self,
        files: &mut Login,
        engine: EngineInstance,
        events: &mut Vec<ImageEvent>,
    ) -> io::Result<bool> {
        let route = &self.route;
        let scope = route.scope;
        match self.receiver.turn(scope, Instant::now()) {
            Ok(Step::Complete) => {}
            Ok(_) => return Ok(false),
            Err(error) => return self.failed_read(files, error),
        }
        let pending = self.reading.take().expect("one job");
        let size = pending.offer.layout.size;
        // An in-flight read can outlive a Configure, a client or its grant.
        // A lost login closes the connection. Only a live owner can hear a
        // cancellation and reuse this source.
        route.check(files)?;
        let reason = if route.size(files, pending.serial) == Some(size) {
            self.receiver.publish(scope).map_err(invalid)?;
            let image = self
                .receiver
                .reference(scope, engine)
                .ok_or(io::ErrorKind::InvalidData)?;
            if !files
                .files_mut()
                .accept_transfer(route.id, route.name, route.grant, pending.serial)
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            events.push(ImageEvent::Accepted(route.name, image));
            ContentReason::None
        } else {
            self.receiver.discard_complete(scope).map_err(invalid)?;
            ContentReason::Cancelled
        };
        self.terminal(files, pending, reason)
    }

    fn failed_read(&mut self, files: &mut Login, error: Failure) -> io::Result<bool> {
        if !matches!(error, Failure::Deadline | Failure::Link) {
            return Err(invalid(error));
        }
        // The receiver has closed its helper. Poll interest can be rebuilt
        // before the next turn consumes Closed. Never poll a failed read.
        self.reading = None;
        // This window alone owns the failed helper. No release is sent.
        // PixelWork::Closed drops the lane through the ordinary reaper.
        let route = &self.route;
        route.check(files)?;
        if !files
            .files_mut()
            .end_window(route.id, route.name, WindowEnd::Budget)
        {
            return Err(invalid(error));
        }
        Ok(true)
    }

    fn terminal(
        &mut self,
        files: &mut Login,
        pending: Pending,
        reason: ContentReason,
    ) -> io::Result<bool> {
        let route = &self.route;
        let scope = route.scope;
        let size = pending.offer.layout.size;
        let grant = ContentGrant {
            connection_epoch: scope.connection,
            content_grant_epoch: scope.grant,
        };
        let record = pending.loan.status(grant, reason, extent(size)? as u64);
        let status = encode_shell_file_resource_status(
            ShellFileHeader {
                kind: ShellFileKind::ResourceStatus,
                connection_epoch: scope.connection,
                submission_id: 0,
                sequence: self.sequence + 1,
            },
            &record,
        )
        .map_err(invalid)?;
        self.sequence += 2;
        let release = pending.loan.event(true, scope, self.sequence, Err(reason));
        let export = files.files_mut();
        export
            .queue_pull(route.id, route.name, route.grant, &status)
            .map_err(invalid)?;
        export
            .release_pull(
                route.id,
                route.name,
                route.grant,
                release.try_into().map_err(invalid)?,
            )
            .map_err(invalid)?;
        Ok(true)
    }
}

impl ApplicationImages {
    pub(in crate::namespace_launch) fn pull_interest<'a>(
        &'a self,
        fds: &mut Vec<PollFd<'a>>,
    ) -> PollFlags {
        let mut interest = PollFlags::empty();
        for lane in self.windows.values().filter_map(|w| w.pull.as_ref()) {
            if lane.source.is_some() {
                interest |= PollFlags::OUT;
            }
            if lane.reading.is_some() {
                fds.push(PollFd::from_borrowed_fd(
                    lane.receiver.pull_fd(),
                    PollFlags::IN,
                ));
            }
        }
        interest
    }

    pub(in crate::namespace_launch) fn pull_presented(
        &mut self,
        name: WindowName,
        result: PresentedResult,
    ) {
        if matches!(result, PresentedResult::NeverShown(_))
            && let Some(lane) = self.windows.get_mut(&name).and_then(|w| w.pull.as_mut())
        {
            lane.receiver.invalidate_baseline();
        }
    }

    pub(in crate::namespace_launch) fn pull_turn(
        &mut self,
        files: &mut Login,
        id: ConnectionId,
    ) -> io::Result<Vec<ImageEvent>> {
        let mut events = Vec::new();
        self.look_at_channel(files.files_mut(), id);
        self.work(files.files_mut(), id, &mut events);
        let Some(socket) = &self.channel else {
            if !self.windows.is_empty() {
                return Err(io::ErrorKind::NotConnected.into());
            }
            return Ok(events);
        };
        let grant = self.grant;
        let epochs = grant.channel().epochs;
        for (&name, window) in &mut self.windows {
            if window.pull.is_none() {
                if files
                    .files()
                    .transfer_configure(id, name, grant, 1)
                    .is_none()
                {
                    continue;
                }
                let scope = Scope {
                    connection: epochs.connection_epoch,
                    grant: epochs.content_grant_epoch,
                    channel: epochs.channel_generation,
                    target: Target::Window(window.surface),
                };
                let owner = files
                    .check_side_channel(id, Instant::now())
                    .map_err(invalid)?;
                let route = Route {
                    id,
                    name,
                    grant,
                    scope,
                    owner,
                };
                let size = route.size(files, 1).ok_or(io::ErrorKind::InvalidData)?;
                // Refusal is scoped to the new window. Returning an I/O error
                // here would close the connection and all its funded windows.
                let prepared = Lane::new(route, files, size, &self.budget, self.released.clone())?;
                self.worked = true;
                let Some(lane) = prepared else {
                    files.files_mut().end_window(id, name, WindowEnd::Budget);
                    continue;
                };
                window.pull = Some(Box::new(lane));
            }
            let lane = window.pull.as_mut().expect("bound");
            #[cfg(all(test, t461_pull))]
            if lane.sequence == 6
                && files
                    .files()
                    .pull_drained(id, name, grant)
                    .map_err(invalid)?
            {
                DRAINED.store(
                    epochs.connection_epoch,
                    std::sync::atomic::Ordering::Release,
                );
            }
            self.worked |= if lane.source.is_some() {
                if pressure::check(Role::Native, 0).is_err() {
                    files.files_mut().end_window(id, name, WindowEnd::Budget);
                    self.worked = true;
                    continue;
                }
                lane.send_source(socket, files)?
            } else if lane.reading.is_some() {
                lane.finish(files, self.engine, &mut events)?
            } else {
                lane.issue(files)?
            };
        }
        Ok(events)
    }
}
