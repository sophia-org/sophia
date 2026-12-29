//! The memory work that one application's image files ask for: its sources, the
//! one handle to each, Session's private copies and what goes to Engine. It
//! runs on the thread that serves the application, never on Session's own.
//! Contract: `docs/sophia-shared-pixel-memory.md`.
//!
//! No recipe grants images yet. Linux gives no proved guarantee for them.
use super::image_budget::{ImageBudget, ImageCharge};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use sophia_9p::ConnectionId;
use sophia_9p_authority::windows::{FrameCopy, PixelGrant, PixelWork, RingWork, WindowExport};
use sophia_linux_peer::{PixelSource, PixelView};
use sophia_protocol::application_files::WindowName;
use sophia_protocol::pixel_ring::{
    ChannelClosedReason, NeverShownCause, OutcomeCause, PresentedResult, RingRef, RingRefusedReason,
};
use sophia_protocol::{Rect, Size, SurfaceId};
use sophia_runtime::image_channel::receive_image_datagram;
use sophia_runtime::{
    EngineInstance, WindowImageChanges, WindowImageCopy, WindowImageCopyCause,
    WindowImageCopyFailed, WindowImageCustody, WindowImageId, WindowImageLayout, WindowImageRef,
    WindowImageStorage, WindowImages,
};
use std::collections::BTreeMap;
use std::io::IoSlice;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

#[cfg(test)]
mod transfer;

/// Private images of one ring: one in use and one accepted next.
const RING_IMAGES: usize = 2;
/// What an image may take beyond its pixels, to start on a page.
const IMAGE_PAGE: u64 = 4096;

/// What Session's owner hears of, in order.
pub enum ImageEvent {
    /// It waits for a size and a place.
    Opened(WindowName, SurfaceId),
    Accepted(WindowName, WindowImageRef),
    /// Engine should give this accepted image back, if it has not used it.
    Unwanted(UnwantedImage),
    Closed(WindowName, SurfaceId),
}

#[derive(Clone, Copy, Debug)]
pub struct UnwantedImage {
    pub image: WindowImageId,
    /// Ask at once. If not, only while Engine cannot draw the window: otherwise
    /// it will use the image by itself.
    pub outdated: bool,
}

struct Accepted {
    ring: RingRef,
    image: WindowImageId,
    custody: WindowImageCustody,
    /// Engine gave it back unused. It is for no other Engine either.
    withdrawn: bool,
}

enum Source {
    /// Not sent yet, with what it costs.
    Created(PixelSource, ImageCharge),
    Sent(PixelSource),
    Ready(Arc<PixelView>),
}

struct Ring {
    work: RingWork,
    source: Source,
    /// Its private images that nobody holds.
    free: Vec<WindowImageStorage>,
}

struct Window {
    #[cfg(test)]
    transfer: transfer::Lane,
    surface: SurfaceId,
    images: WindowImages,
    changes: WindowImageChanges,
    rings: Vec<Ring>,
    /// Oldest first. The newest stays here, for the next Engine.
    accepted: Vec<Accepted>,
}

pub struct ApplicationImages {
    grant: PixelGrant,
    budget: ImageBudget,
    engine: EngineInstance,
    /// A name for each new window that no other surface has.
    surface: Box<dyn FnMut() -> SurfaceId + Send>,
    /// Wakes the serving thread, from whatever thread drops an image.
    released: Arc<dyn Fn() + Send + Sync>,
    #[cfg(test)]
    connection: Option<ConnectionId>,
    channel: Option<OwnedFd>,
    windows: BTreeMap<WindowName, Window>,
    /// Memory that the application gave back, by the ring that it was.
    returned: BTreeMap<u64, PixelSource>,
    worked: bool,
}

impl ApplicationImages {
    /// `account` is the launch account that pays.
    pub fn new(
        grant: PixelGrant,
        account: &ImageBudget,
        engine: EngineInstance,
        surface: Box<dyn FnMut() -> SurfaceId + Send>,
        released: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            grant,
            budget: account.within(grant.channel().max_grant_bytes),
            engine,
            surface,
            released,
            #[cfg(test)]
            connection: None,
            channel: None,
            windows: BTreeMap::new(),
            returned: BTreeMap::new(),
            worked: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.channel.is_some()
    }

    /// Whether the files have changed since the last call, so that reads which
    /// wait must be tried again.
    pub fn worked(&mut self) -> bool {
        std::mem::take(&mut self.worked)
    }

    /// The channel whose Hello was accepted, joined to this connection.
    pub fn opened(&mut self, files: &mut WindowExport, id: ConnectionId, channel: OwnedFd) {
        if files.channel_opened(id) {
            #[cfg(test)]
            {
                self.connection = Some(id);
            }
            self.channel = Some(channel);
        }
    }

    /// Does all that waits. Call it after the application's requests were
    /// served, and retry its waiting reads afterwards.
    ///
    /// shortcut: it copies here, so an application that draws holds up its own
    /// files, for `validation_timeout_ms` a frame at most. Move the copies to
    /// a worker when one application has several busy windows.
    pub fn turn(&mut self, files: &mut WindowExport, id: ConnectionId) -> Vec<ImageEvent> {
        let mut events = Vec::new();
        self.look_at_channel(files, id);
        for (&name, window) in &mut self.windows {
            window.reclaim(files, id, name);
        }
        self.work(files, id, &mut events);
        self.send_sources(files, id);
        self.copy_frames(files, id, &mut events);
        // Sending and copying can end a ring.
        self.work(files, id, &mut events);
        events
    }

    fn work(&mut self, files: &mut WindowExport, id: ConnectionId, events: &mut Vec<ImageEvent>) {
        while let Some(work) = files.pixel_work(id) {
            self.worked = true;
            match work {
                PixelWork::Opened(name) => {
                    let surface = (self.surface)();
                    let released = self.released.clone();
                    let window = Window {
                        #[cfg(test)]
                        transfer: transfer::Lane::Unbound,
                        surface,
                        images: WindowImages::new(surface, move || released()),
                        changes: WindowImageChanges::default(),
                        rings: Vec::new(),
                        accepted: Vec::new(),
                    };
                    self.windows.insert(name, window);
                    events.push(ImageEvent::Opened(name, surface));
                }
                PixelWork::Closed(name) => {
                    if let Some(window) = self.windows.remove(&name) {
                        events.push(ImageEvent::Closed(name, window.surface));
                    }
                }
                PixelWork::Create(work) => self.create(files, id, work),
                PixelWork::Reuse { work, returned } => self.reuse(files, id, work, returned),
                PixelWork::Secure(work) => self.secure(files, id, work),
                PixelWork::Keep { work, returned } => {
                    if let Some(source) = self.take(&work).and_then(Source::kept) {
                        self.returned.insert(returned.id, source);
                    }
                }
                PixelWork::End(work) => {
                    self.take(&work);
                    self.returned.remove(&work.ring.id);
                }
            }
        }
    }

    /// The application sends nothing after its Hello.
    fn look_at_channel(&mut self, files: &mut WindowExport, id: ConnectionId) {
        let Some(channel) = &self.channel else {
            return;
        };
        let reason = match receive_image_datagram(channel.as_fd()) {
            Ok(None) => return,
            Err(rustix::io::Errno::PIPE | rustix::io::Errno::CONNRESET) => {
                ChannelClosedReason::PeerDisconnect
            }
            Ok(Some(_)) | Err(_) => ChannelClosedReason::ProtocolFault,
        };
        self.close(files, id, reason);
    }

    /// Ends the channel and every ring. What Engine has stays.
    pub fn close(
        &mut self,
        files: &mut WindowExport,
        id: ConnectionId,
        reason: ChannelClosedReason,
    ) {
        #[cfg(test)]
        for window in self.windows.values_mut() {
            window.transfer = transfer::Lane::Closed;
        }
        self.channel = None;
        self.worked = true;
        files.end_images(id, reason);
    }

    /// What became of an accepted frame decides how much later copies take.
    /// `full_damage`: all of the window was drawn for it.
    pub fn presented(
        &mut self,
        name: WindowName,
        frame: u64,
        result: PresentedResult,
        full_damage: bool,
    ) {
        let Some(window) = self.windows.get_mut(&name) else {
            return;
        };
        #[cfg(test)]
        if matches!(result, PresentedResult::NeverShown(_)) {
            window.transfer.invalidate();
        }
        match result {
            PresentedResult::Shown { .. } if full_damage => window.changes.shown_full(frame),
            PresentedResult::Shown { .. } => {}
            PresentedResult::NeverShown(NeverShownCause::Withdrawn) => {
                window.changes.withdrawn(frame);
                let mut accepted = window.accepted.iter_mut();
                if let Some(image) = accepted.find(|one| one.image.frame == frame) {
                    image.withdrawn = true;
                }
            }
            PresentedResult::NeverShown(_) => window.changes.never_shown(),
        }
    }

    fn create(&mut self, files: &mut WindowExport, id: ConnectionId, work: RingWork) {
        match self.reserve(&work) {
            Ok((source, charge, free)) => {
                self.put(work, Source::Created(source, charge), free);
            }
            Err(reason) => {
                files.ring_created(id, &work, Err(reason));
            }
        }
    }

    /// The memory is charged already, and the application has it.
    fn reuse(
        &mut self,
        files: &mut WindowExport,
        id: ConnectionId,
        work: RingWork,
        returned: RingRef,
    ) {
        let Some(source) = self.returned.remove(&returned.id) else {
            files.ring_created(id, &work, Err(RingRefusedReason::Storage));
            return;
        };
        let images = self.reserve_images(&work);
        let (free, created) = match images {
            Ok(free) => (free, Ok(())),
            Err(reason) => (Vec::new(), Err(reason)),
        };
        // Also if it is refused: the work that follows says what becomes of it.
        self.put(work, Source::Sent(source), free);
        files.ring_created(id, &work, created);
    }

    fn put(&mut self, work: RingWork, source: Source, free: Vec<WindowImageStorage>) {
        if let Some(window) = self.windows.get_mut(&work.window) {
            window.rings.push(Ring { work, source, free });
        }
    }

    /// The ring and its free images end here.
    fn take(&mut self, work: &RingWork) -> Option<Source> {
        let rings = &mut self.windows.get_mut(&work.window)?.rings;
        let at = rings.iter().position(|ring| ring.work == *work)?;
        Some(rings.swap_remove(at).source)
    }

    /// Everything that the ring needs, or nothing.
    fn reserve(
        &mut self,
        work: &RingWork,
    ) -> Result<(PixelSource, ImageCharge, Vec<WindowImageStorage>), RingRefusedReason> {
        let source_bytes = work.layout().source_bytes();
        let charge = self.budget.reserve_source(source_bytes)?;
        let images = self.reserve_images(work)?;
        let source_bytes = usize::try_from(source_bytes).map_err(|_| RingRefusedReason::Storage)?;
        let source = PixelSource::create(source_bytes).map_err(|_| RingRefusedReason::Storage)?;
        Ok((source, charge, images))
    }

    fn reserve_images(
        &mut self,
        work: &RingWork,
    ) -> Result<Vec<WindowImageStorage>, RingRefusedReason> {
        let window = self
            .windows
            .get_mut(&work.window)
            .ok_or(RingRefusedReason::Cancelled)?;
        let capacity = work.geometry.capacity;
        let image_bytes = capacity.next_multiple_of(IMAGE_PAGE) + IMAGE_PAGE;
        let charges = (0..RING_IMAGES)
            .map(|_| self.budget.reserve(image_bytes))
            .collect::<Result<Vec<_>, _>>()?;
        let capacity = usize::try_from(capacity).map_err(|_| RingRefusedReason::Storage)?;
        charges
            .into_iter()
            .map(|charge| window.images.reserve(capacity, Box::new(charge)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| RingRefusedReason::LimitReached)
    }

    /// Sends what is not sent. A full socket is tried again until the ring's
    /// deadline ends it.
    fn send_sources(&mut self, files: &mut WindowExport, id: ConnectionId) {
        let mut broken = false;
        for window in self.windows.values_mut() {
            let Some(channel) = self.channel.as_ref().filter(|_| !broken) else {
                break;
            };
            // At most one ring of a window is not ready.
            let created = |ring: &Ring| matches!(ring.source, Source::Created(..));
            let Some(at) = window.rings.iter().position(created) else {
                continue;
            };
            let Ring { work, source, free } = window.rings.swap_remove(at);
            let Source::Created(source, charge) = source else {
                continue;
            };
            let packet = work.source(&self.grant);
            let rights = [source.handle()];
            let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
            let mut control = SendAncillaryBuffer::new(&mut space);
            let fits = control.push(SendAncillaryMessage::ScmRights(&rights));
            debug_assert!(fits, "the space is for one handle");
            let flags = SendFlags::DONTWAIT | SendFlags::NOSIGNAL;
            let sent = sendmsg(channel, &[IoSlice::new(&packet)], &mut control, flags);
            if sent == Err(rustix::io::Errno::AGAIN) {
                let source = Source::Created(source, charge);
                window.rings.push(Ring { work, source, free });
                continue;
            }
            self.worked = true;
            // Also after an error: nothing shows that the handle did not go.
            charge.sent();
            if sent != Ok(packet.len()) {
                broken = true;
            } else {
                let source = Source::Sent(source);
                window.rings.push(Ring { work, source, free });
                files.ring_created(id, &work, Ok(()));
            }
        }
        if broken {
            self.close(files, id, ChannelClosedReason::ProtocolFault);
        }
    }

    fn secure(&mut self, files: &mut WindowExport, id: ConnectionId, work: RingWork) {
        let Some(window) = self.windows.get_mut(&work.window) else {
            return;
        };
        let sent = |ring: &Ring| ring.work == work && matches!(ring.source, Source::Sent(_));
        let Some(at) = window.rings.iter().position(sent) else {
            return;
        };
        let Ring { source, free, .. } = window.rings.swap_remove(at);
        let Source::Sent(source) = source else {
            return;
        };
        let secured = match source.secure() {
            Ok(view) => {
                let source = Source::Ready(Arc::new(view));
                window.rings.push(Ring { work, source, free });
                Ok(())
            }
            Err(_) => Err(RingRefusedReason::Storage),
        };
        files.set_time(monotonic_usec());
        files.ring_secured(id, &work, secured);
    }

    fn copy_frames(
        &mut self,
        files: &mut WindowExport,
        id: ConnectionId,
        events: &mut Vec<ImageEvent>,
    ) {
        let time = Duration::from_millis(self.grant.channel().validation_timeout_ms.into());
        for (&name, window) in &mut self.windows {
            loop {
                let next = files.next_copy(id, name, |ring| window.has_image(ring));
                let Some(copy) = next else {
                    break;
                };
                self.worked = true;
                let Some((view, storage)) = window.take_image(copy.ring) else {
                    break;
                };
                let deadline = Instant::now() + time;
                let (layout, damage) = (layout(&copy), damage(&copy));
                let changed = window
                    .changes
                    .since(storage.holds(), layout, damage, copy.skipped);
                let (custody, cause) = match run(&view, &copy, layout, changed, storage, deadline) {
                    Ok(custody) => (Some(custody), Ok(())),
                    Err((storage, cause)) => {
                        window.give_image(copy.ring, storage);
                        (None, Err(cause))
                    }
                };
                let accepted = files.frame_copied(id, name, copy.frame, cause);
                let Some(mut custody) = custody.filter(|_| accepted) else {
                    window.changes.missed(layout.size, damage);
                    continue;
                };
                let damage = window.changes.accepted(layout, damage, copy.skipped);
                let image = custody
                    .reference(self.engine, damage)
                    .expect("nobody else holds a new image");
                window.accepted.push(Accepted {
                    ring: copy.ring,
                    image: image.id(),
                    custody,
                    withdrawn: false,
                });
                events.push(ImageEvent::Accepted(name, image));
            }
            while let Some(unwanted) = files.next_unwanted(id, name, |ring| window.has_image(ring))
            {
                let of_frame = |one: &&Accepted| one.image.frame == unwanted.frame;
                if let Some(one) = window.accepted.iter().find(of_frame) {
                    events.push(ImageEvent::Unwanted(UnwantedImage {
                        image: one.image,
                        outdated: unwanted.outdated,
                    }));
                }
            }
            window.reclaim(files, id, name);
        }
    }
}

impl Source {
    /// The handle of memory that the application has.
    fn kept(self) -> Option<PixelSource> {
        match self {
            Self::Created(..) => None,
            Self::Sent(source) => Some(source),
            // No copy runs outside `copy_frames`, so nobody else has the view.
            Self::Ready(view) => Arc::into_inner(view).map(PixelView::into_source),
        }
    }
}

impl Window {
    fn has_image(&self, ring: RingRef) -> bool {
        let has = |one: &Ring| one.work.ring == ring && !one.free.is_empty();
        self.rings.iter().any(has)
    }

    fn take_image(&mut self, ring: RingRef) -> Option<(Arc<PixelView>, WindowImageStorage)> {
        let ring = self.rings.iter_mut().find(|one| one.work.ring == ring)?;
        let Source::Ready(view) = &ring.source else {
            return None;
        };
        Some((view.clone(), ring.free.pop()?))
    }

    /// The images of a ring that has ended go with it.
    fn give_image(&mut self, ring: RingRef, storage: WindowImageStorage) {
        if let Some(ring) = self.rings.iter_mut().find(|one| one.work.ring == ring) {
            ring.free.push(storage);
        }
    }

    /// Takes back the storage that Engine has finished with, and credits that of
    /// a ring which draws no more.
    fn reclaim(&mut self, files: &WindowExport, id: ConnectionId, name: WindowName) {
        let newest = self.accepted.iter().rposition(|image| !image.withdrawn);
        for (at, image) in std::mem::take(&mut self.accepted).into_iter().enumerate() {
            if Some(at) == newest {
                self.accepted.push(image);
                continue;
            }
            match image.custody.reclaim() {
                Ok(storage) => self.give_image(image.ring, storage),
                Err(custody) => self.accepted.push(Accepted { custody, ..image }),
            }
        }
        for ring in &mut self.rings {
            if !files.ring_draws(id, name, ring.work.ring) {
                ring.free.clear();
            }
        }
    }
}

fn run(
    view: &Arc<PixelView>,
    copy: &FrameCopy,
    layout: WindowImageLayout,
    changed: Option<Rect>,
    storage: WindowImageStorage,
    deadline: Instant,
) -> Result<WindowImageCustody, (WindowImageStorage, OutcomeCause)> {
    let job = WindowImageCopy {
        source: view.clone(),
        slot: copy.slot as usize,
        generation: copy.generation,
        layout,
        deadline,
        cancelled: Arc::new(AtomicBool::new(false)),
        storage,
        changed,
    };
    match job.run() {
        Ok(storage) => storage
            .accept(layout)
            .map_err(|storage| (storage, OutcomeCause::Cancelled)),
        Err(WindowImageCopyFailed { cause, storage }) => {
            let cause = match cause {
                WindowImageCopyCause::Generation => OutcomeCause::GenerationChanged,
                WindowImageCopyCause::Format => OutcomeCause::PixelFormat,
                WindowImageCopyCause::Deadline => OutcomeCause::Deadline,
                WindowImageCopyCause::Cancelled | WindowImageCopyCause::Outside => {
                    OutcomeCause::Cancelled
                }
            };
            Err((storage, cause))
        }
    }
}

fn layout(copy: &FrameCopy) -> WindowImageLayout {
    WindowImageLayout {
        frame: copy.frame,
        size: Size {
            width: copy.width as i32,
            height: copy.height as i32,
        },
        stride: copy.width * 4,
        format: copy.format as u32,
    }
}

fn damage(copy: &FrameCopy) -> Rect {
    Rect {
        x: copy.damage.x as i32,
        y: copy.damage.y as i32,
        width: copy.damage.width as i32,
        height: copy.damage.height as i32,
    }
}

fn monotonic_usec() -> u64 {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    time.tv_sec as u64 * 1_000_000 + time.tv_nsec as u64 / 1_000
}

#[path = "../../tests/support/application_images.rs"]
pub(super) mod tests;
