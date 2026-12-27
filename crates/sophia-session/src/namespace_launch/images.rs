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
use sophia_protocol::pixel_ring::{ChannelClosedReason, OutcomeCause, RingRefusedReason};
use sophia_protocol::{Rect, Size, SurfaceId};
use sophia_runtime::image_channel::receive_image_datagram;
use sophia_runtime::{
    EngineInstance, WindowImageChanges, WindowImageCopy, WindowImageCopyCause,
    WindowImageCopyFailed, WindowImageCustody, WindowImageLayout, WindowImageRef,
    WindowImageStorage, WindowImages,
};
use std::collections::{BTreeMap, VecDeque};
use std::io::IoSlice;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// Private images of one ring: one in use and one accepted next.
const RING_IMAGES: usize = 2;
/// What an image may take beyond its pixels, to start on a page.
const IMAGE_PAGE: u64 = 4096;

/// What Session's owner hears of, in order.
pub enum ImageEvent {
    /// It waits for a size and a place.
    Opened(WindowName, SurfaceId),
    Accepted(WindowName, WindowImageRef),
    Closed(WindowName, SurfaceId),
}

enum Source {
    /// Not sent yet, with what it costs.
    Created(PixelSource, ImageCharge),
    Sent(PixelSource),
    Ready(Arc<PixelView>),
}

struct Window {
    surface: SurfaceId,
    images: WindowImages,
    changes: WindowImageChanges,
    ring: Option<(RingWork, Source)>,
    free: Vec<WindowImageStorage>,
    /// Oldest first. The newest stays here, for the next Engine.
    accepted: VecDeque<WindowImageCustody>,
}

pub struct ApplicationImages {
    grant: PixelGrant,
    budget: ImageBudget,
    engine: EngineInstance,
    /// A name for each new window that no other surface has.
    surface: Box<dyn FnMut() -> SurfaceId + Send>,
    /// Wakes the serving thread, from whatever thread drops an image.
    released: Arc<dyn Fn() + Send + Sync>,
    channel: Option<OwnedFd>,
    windows: BTreeMap<WindowName, Window>,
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
            channel: None,
            windows: BTreeMap::new(),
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
        while let Some(work) = files.pixel_work(id) {
            self.worked = true;
            match work {
                PixelWork::Opened(name) => {
                    let surface = (self.surface)();
                    let released = self.released.clone();
                    let window = Window {
                        surface,
                        images: WindowImages::new(surface, move || released()),
                        changes: WindowImageChanges::default(),
                        ring: None,
                        free: Vec::new(),
                        accepted: VecDeque::new(),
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
                PixelWork::Secure(work) => self.secure(files, id, work),
                PixelWork::End(work) => self.end(&work),
            }
        }
        self.send_sources(files, id);
        self.copy_frames(files, id, &mut events);
        events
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
        self.channel = None;
        self.worked = true;
        files.end_images(id, reason);
    }

    /// Engine will not show an image of this window that was accepted.
    pub fn never_shown(&mut self, name: WindowName) {
        if let Some(window) = self.windows.get_mut(&name) {
            window.changes.never_shown();
        }
    }

    fn create(&mut self, files: &mut WindowExport, id: ConnectionId, work: RingWork) {
        match self.reserve(&work) {
            Ok((source, charge, images)) => {
                if let Some(window) = self.windows.get_mut(&work.window) {
                    window.free = images;
                    window.ring = Some((work, Source::Created(source, charge)));
                }
            }
            Err(reason) => {
                files.ring_created(id, &work, Err(reason));
            }
        }
    }

    /// Everything that the ring needs, or nothing.
    fn reserve(
        &mut self,
        work: &RingWork,
    ) -> Result<(PixelSource, ImageCharge, Vec<WindowImageStorage>), RingRefusedReason> {
        let storage = |_| RingRefusedReason::Storage;
        let window = self
            .windows
            .get_mut(&work.window)
            .ok_or(RingRefusedReason::Cancelled)?;
        let source_bytes = work.layout().source_bytes();
        let charge = self.budget.reserve_source(source_bytes)?;
        let capacity = work.geometry.capacity;
        let image_bytes = capacity.next_multiple_of(IMAGE_PAGE) + IMAGE_PAGE;
        let charges = (0..RING_IMAGES)
            .map(|_| self.budget.reserve(image_bytes))
            .collect::<Result<Vec<_>, _>>()?;
        let capacity = usize::try_from(capacity).map_err(|_| RingRefusedReason::Storage)?;
        let images = charges
            .into_iter()
            .map(|charge| window.images.reserve(capacity, Box::new(charge)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| RingRefusedReason::LimitReached)?;
        let source_bytes = usize::try_from(source_bytes).map_err(|_| RingRefusedReason::Storage)?;
        let source = PixelSource::create(source_bytes).map_err(storage)?;
        Ok((source, charge, images))
    }

    /// Sends what is not sent. A full socket is tried again until the ring's
    /// deadline ends it.
    fn send_sources(&mut self, files: &mut WindowExport, id: ConnectionId) {
        let mut broken = false;
        for window in self.windows.values_mut() {
            let Some(channel) = self.channel.as_ref().filter(|_| !broken) else {
                break;
            };
            let Some((work, Source::Created(..))) = &window.ring else {
                continue;
            };
            let work = *work;
            let Some((_, Source::Created(source, charge))) = window.ring.take() else {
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
                window.ring = Some((work, Source::Created(source, charge)));
                continue;
            }
            self.worked = true;
            // Also after an error: nothing shows that the handle did not go.
            charge.sent();
            if sent != Ok(packet.len()) {
                broken = true;
            } else if files.ring_created(id, &work, Ok(())) {
                window.ring = Some((work, Source::Sent(source)));
            } else {
                window.free.clear();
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
        let source = match window.ring.take() {
            Some((current, Source::Sent(source))) if current == work => source,
            other => {
                window.ring = other;
                return;
            }
        };
        let view = source.secure().map_err(|_| RingRefusedReason::Storage);
        let (view, secured) = match view {
            Ok(view) => (Some(view), Ok(())),
            Err(reason) => (None, Err(reason)),
        };
        files.set_time(monotonic_usec());
        match view {
            Some(view) if files.ring_secured(id, &work, secured) => {
                window.ring = Some((work, Source::Ready(Arc::new(view))));
            }
            _ => {
                files.ring_secured(id, &work, secured);
                window.free.clear();
            }
        }
    }

    fn end(&mut self, work: &RingWork) {
        if let Some(window) = self.windows.get_mut(&work.window)
            && window.ring.take_if(|(ring, _)| ring == work).is_some()
        {
            window.free.clear();
        }
    }

    fn copy_frames(
        &mut self,
        files: &mut WindowExport,
        id: ConnectionId,
        events: &mut Vec<ImageEvent>,
    ) {
        let time = Duration::from_millis(self.grant.channel().validation_timeout_ms.into());
        for (&name, window) in &mut self.windows {
            window.reclaim();
            let Some((_, Source::Ready(view))) = &window.ring else {
                continue;
            };
            let view = view.clone();
            while !window.free.is_empty() {
                let Some(copy) = files.next_copy(id, name) else {
                    break;
                };
                self.worked = true;
                let Some(storage) = window.free.pop() else {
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
                        window.free.push(storage);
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
                window.accepted.push_back(custody);
                events.push(ImageEvent::Accepted(name, image));
            }
        }
    }
}

impl Window {
    /// Takes back the storage that Engine has finished with.
    fn reclaim(&mut self) {
        let Some(newest) = self.accepted.pop_back() else {
            return;
        };
        for custody in std::mem::take(&mut self.accepted) {
            match custody.reclaim() {
                // The images of a ring that has ended go with it.
                Ok(storage) if self.ring.is_some() => self.free.push(storage),
                Ok(_) => {}
                Err(custody) => self.accepted.push_back(custody),
            }
        }
        self.accepted.push_back(newest);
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
