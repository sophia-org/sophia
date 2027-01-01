//! Private t533 receiver. Only tests and the private pilot build this module. The owner
//! supplies a checked grant, a bounded nonblocking byte input and an
//! allocation witness. There is no production grant or new wire capability.
use crate::image_budget::{ImageBudget, ImageCharge};
use crate::window_image_copy::inside;
use crate::{
    EngineInstance, WindowImageChanges, WindowImageCustody, WindowImageDamage, WindowImageLayout,
    WindowImageRef, WindowImageStorage, WindowImages,
};
use sophia_protocol::{Rect, SurfaceId};
use std::io::{self, IoSliceMut};
use std::time::Instant;
mod funding;
pub(crate) use funding::Funding;
mod queue;
pub(crate) use queue::QueueCharge;
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub use queue::Writer;
#[cfg(all(
    feature = "experimental-resident-transfer",
    target_os = "linux",
    target_arch = "x86_64"
))]
mod pull;
mod receive;
pub mod wire;
#[cfg(all(
    feature = "experimental-output-bindings",
    feature = "experimental-resident-transfer",
    target_os = "linux",
    target_arch = "x86_64"
))]
pub use pull::OutputPullPanels;
#[cfg(all(
    feature = "experimental-resident-transfer",
    target_os = "linux",
    target_arch = "x86_64"
))]
pub use pull::{Pull, PullExit, PullPanel};
#[cfg(all(
    feature = "experimental-output-bindings",
    any(
        test,
        all(
            feature = "experimental-resident-transfer",
            target_os = "linux",
            target_arch = "x86_64"
        )
    )
))]
mod output_funding;
#[cfg(feature = "experimental-resident-transfer")]
mod reservation;
#[cfg(all(feature = "experimental-resident-transfer", target_os = "linux"))]
pub(crate) use reservation::PanelPlan;
#[cfg(feature = "experimental-resident-transfer")]
pub use reservation::{PanelBacking, PanelSetup};

use receive::Incoming;

/// Separate accounts for bytes and target count in the private shell trial.
/// The owner keeps the source account across attempts for the same component.
#[cfg(any(test, feature = "experimental-panel-transfer"))]
#[derive(Clone)]
pub struct PanelBudget {
    pub bytes: ImageBudget,
    pub sources: ImageBudget,
}

/// One data call per turn, even for a large image or a slow producer.
pub const MAX_TURN: usize = 64 * 1024;
/// The adapter must implement a single nonblocking receive and preserve
/// stream order. A short read never completes a frame by itself.
pub trait Input {
    #[cfg(all(
        feature = "experimental-resident-transfer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    #[doc(hidden)]
    fn intake(&mut self) -> Option<&mut Pull> {
        None
    }

    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize>;
}

/// Names assigned by the owner. No field comes from the data channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Window(SurfaceId),
    Component(SurfaceId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub connection: u64,
    pub grant: u64,
    pub channel: u64,
    pub target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    pub scope: Scope,
    pub max_width: i32,
    pub max_height: i32,
    pub capacity: usize,
    /// Test adapter's reservation for the queue. Actual native limits
    /// must be verified before the adapter can be admitted.
    pub queue_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub layout: WindowImageLayout,
    pub damage: Rect,
    pub deadline: Instant,
}

/// Only these fields go back to the sender. No pointer or handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub frame: u64,
    pub area: Rect,
    pub bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Waiting,
    Progress,
    /// Past due and the whole offered slice was read. Schedule another
    /// turn alongside other work, without waiting for the producer.
    Draining,
    Complete,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Invalid,
    Budget,
    Unbacked,
    #[cfg(all(feature = "experimental-resident-transfer", target_os = "linux"))]
    Registration {
        stage: &'static str,
        errno: Option<i32>,
    },
    Busy,
    Stale,
    Closed,
    Deadline,
    Interrupted,
    Incomplete,
    WrongTransfer,
    Format,
    Link,
}

/// Only the panel store holds a reader for every accepted resource until
/// its release is journalled. A window can need its latest image again
/// even when the renderer has temporarily dropped every reader.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reuse {
    KeepCurrent,
    ReleasedPanel,
}

/// Each receiver has one independently polled channel. It can reserve
/// exactly two destinations. Reuse requires the last reader to let go.
pub struct Receiver<I> {
    pub(crate) input: Option<I>,
    _queue: std::sync::Arc<QueueCharge>,
    grant: Grant,
    free: Vec<WindowImageStorage>,
    incoming: Option<Incoming>,
    // The last layout still governs damage after a panel resource retires.
    accepted_layout: Option<WindowImageLayout>,
    current: Option<(WindowImageCustody, WindowImageDamage)>,
    retiring: Option<WindowImageCustody>,
    history: WindowImageChanges,
    last: u64,
    last_transfer: u64,
    repaint: bool,
    opaque: bool,
}

impl<I: Input> Receiver<I> {
    /// Test supplies the host's count of prepared bytes. A complete
    /// receipt in a fixture is no evidence of actual host backing.
    /// The owner supplies a nonblocking wake for the last reader drop.
    /// On Busy, retain the offer and retry after that wake or expiry.
    pub fn supplied(
        input: I,
        grant: Grant,
        budget: &ImageBudget,
        prepare: impl FnMut(&mut [u8]) -> usize,
        released: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Failure> {
        let [funds] = Funding::supplied([grant], budget, None)?;
        Self::from_supplied(input, funds, prepare, released)
    }

    pub(crate) fn from_supplied(
        input: I,
        funds: Funding<()>,
        mut prepare: impl FnMut(&mut [u8]) -> usize,
        released: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Failure> {
        let capacity = funds.grant.capacity;
        Self::build(input, funds, released, |images, _, reserved, ()| {
            let mut storage = images
                .reserve(capacity, Box::new(reserved))
                .map_err(|_| Failure::Budget)?;
            if prepare(storage.bytes_mut()) != capacity {
                return Err(Failure::Unbacked);
            }
            Ok(storage)
        })
    }

    /// The private native experiment never substitutes a supplied receipt
    /// when the host refuses either of the two destinations.
    #[cfg(feature = "experimental-resident-transfer")]
    pub fn resident(
        input: I,
        grant: Grant,
        budget: &ImageBudget,
        released: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Failure> {
        let [funds] = Funding::resident([grant], budget, None)?;
        Self::resident_on(input, funds, released)
    }

    #[cfg(feature = "experimental-resident-transfer")]
    pub(crate) fn resident_on(
        input: I,
        funds: Funding<crate::window_image::disposal::Ticket>,
        released: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Failure> {
        let capacity = funds.grant.capacity;
        Self::build(
            input,
            funds,
            released,
            |images, allowance, reserved, ticket| {
                images.reserve_resident(capacity, allowance, ticket, Box::new(reserved))
            },
        )
    }

    /// The private Session fixture provides the window admission and byte
    /// stream. Register both fresh destinations before accepting any offer.
    #[cfg(all(
        feature = "experimental-resident-transfer",
        target_os = "linux",
        any(test, feature = "test-support")
    ))]
    pub fn resident_window(
        input: I,
        grant: Grant,
        budget: &ImageBudget,
        released: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Failure> {
        if !matches!(grant.scope.target, Target::Window(_)) {
            return Err(Failure::Invalid);
        }
        let mut receiver = Self::resident(input, grant, budget, released)?;
        Self::pin_destinations(std::iter::once(&mut receiver), |target| {
            matches!(target, Target::Window(_))
        })?;
        Ok(receiver)
    }

    /// Finish a resident panel set before disclosing its stream or
    /// accepting a single offer. No direct probe or supplied receipt can
    /// substitute for registration of every destination.
    #[cfg(all(feature = "experimental-resident-transfer", target_os = "linux"))]
    pub(crate) fn pin_panel<'a>(
        receivers: impl Iterator<Item = &'a mut Self>,
    ) -> Result<(), Failure>
    where
        I: 'a,
    {
        Self::pin_destinations(receivers, |target| matches!(target, Target::Component(_)))
    }

    #[cfg(all(feature = "experimental-resident-transfer", target_os = "linux"))]
    fn pin_destinations<'a>(
        receivers: impl Iterator<Item = &'a mut Self>,
        accepts: fn(Target) -> bool,
    ) -> Result<(), Failure>
    where
        I: 'a,
    {
        let mut mappings = Vec::with_capacity(4);
        for receiver in receivers {
            if receiver.last != 0
                || receiver.free.len() != 2
                || mappings.len() >= 4
                || !accepts(receiver.grant.scope.target)
            {
                return Err(Failure::Invalid);
            }
            for storage in &mut receiver.free {
                mappings.push(storage.unfilled_mapping().ok_or(Failure::Invalid)?);
            }
        }
        sophia_linux_peer::ResidentPixels::pin_panel_diagnosed(&mut mappings).map_err(|e| {
            Failure::Registration {
                stage: e.stage,
                errno: e.error.raw_os_error(),
            }
        })
    }

    fn build<T>(
        input: I,
        funds: Funding<T>,
        released: impl Fn() + Send + Sync + 'static,
        mut allocate: impl FnMut(
            &WindowImages,
            usize,
            (ImageCharge, Option<std::sync::Arc<ImageCharge>>),
            T,
        ) -> Result<WindowImageStorage, Failure>,
    ) -> Result<Self, Failure> {
        let Funding {
            grant,
            queue,
            surface,
            allowance,
            source,
            destinations,
        } = funds;
        let images = WindowImages::new(surface, released);
        // Both destinations keep the same target debit. A reader or pending
        // disposal can outlive the receiver, including across a restart.
        let source = source.map(std::sync::Arc::new);
        let mut free = Vec::with_capacity(2);
        for (reserved, place) in destinations {
            free.push(allocate(
                &images,
                allowance,
                (reserved, source.clone()),
                place,
            )?);
        }
        Ok(Self {
            input: Some(input),
            _queue: queue,
            grant,
            free,
            incoming: None,
            accepted_layout: None,
            current: None,
            retiring: None,
            history: WindowImageChanges::default(),
            last: 0,
            last_transfer: 0,
            repaint: false,
            opaque: false,
        })
    }

    /// Test host only. Take one obligation before the first writer
    /// escapes. A shared stream can be armed through only one receiver.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn before_writer_handoff(&mut self, limit: usize) -> Option<Writer> {
        if self.input.is_none() || self.last_transfer != 0 {
            return None;
        }
        QueueCharge::before_handoff(&self._queue, limit)
    }

    /// Only the owner calls this, after the role-specific 9P checks.
    pub fn begin(&mut self, scope: Scope, offer: Offer, now: Instant) -> Result<Request, Failure> {
        self.begin_numbered(scope, offer, offer.layout.frame, now)
    }

    /// Check a waiting offer without taking a destination, consuming
    /// its number or starting the sender's deadline. Repeat on dispatch.
    pub(crate) fn validate_offer(
        &self,
        l: WindowImageLayout,
        damage: Rect,
        transfer: u64,
    ) -> Result<(bool, Rect), Failure> {
        if l.frame <= self.last || transfer <= self.last_transfer {
            return Err(Failure::Stale);
        }
        if l.bytes().is_none_or(|n| n > self.grant.capacity)
            || l.size.width > self.grant.max_width
            || l.size.height > self.grant.max_height
            || !inside(damage, l.size)
        {
            return Err(Failure::Invalid);
        }
        let full = Rect {
            x: 0,
            y: 0,
            width: l.size.width,
            height: l.size.height,
        };
        let resized = self.accepted_layout.is_none_or(|old| {
            old.size != l.size || old.format != l.format || old.stride != l.stride
        });
        if resized && damage != full {
            return Err(Failure::Invalid);
        }
        Ok((resized, full))
    }

    /// A byte channel shared by several outputs has its own transfer
    /// sequence. Damage history is per target and must not skip a frame
    /// just because another output drew between two updates.
    pub(crate) fn begin_numbered(
        &mut self,
        scope: Scope,
        offer: Offer,
        transfer: u64,
        now: Instant,
    ) -> Result<Request, Failure> {
        self.reserve_request(scope, offer, transfer, now, Reuse::KeepCurrent, || Ok(()))
    }

    // The role's admission and credits are checked after a spare becomes
    // available but before taking it, issuing a request or spending a frame.
    pub(crate) fn reserve_request(
        &mut self,
        scope: Scope,
        offer: Offer,
        transfer: u64,
        now: Instant,
        reuse: Reuse,
        reserve: impl FnOnce() -> Result<(), Failure>,
    ) -> Result<Request, Failure> {
        if self.input.is_none() {
            return Err(Failure::Closed);
        }
        if self.grant.scope != scope {
            return Err(Failure::Stale);
        }
        if self.incoming.is_some() {
            return Err(Failure::Busy);
        }
        if now >= offer.deadline {
            return Err(Failure::Deadline);
        }
        let l = offer.layout;
        let (resized, full) = self.validate_offer(l, offer.damage, transfer)?;
        if let Some(old) = self.retiring.take() {
            match old.reclaim() {
                Ok(storage) => self.free.push(storage),
                Err(held) => self.retiring = Some(held),
            }
        }
        // A cancelled scene can release the newest resource while its
        // predecessor is still on screen. Never promote the predecessor
        // or write through a store, renderer or journal reader.
        if self.free.is_empty()
            && reuse == Reuse::ReleasedPanel
            && let Some((image, damage)) = self.current.take()
        {
            match image.reclaim() {
                Ok(storage) => {
                    self.free.push(storage);
                    self.invalidate_baseline();
                }
                Err(held) => self.current = Some((held, damage)),
            }
        }
        if self.free.is_empty() {
            return Err(Failure::Busy);
        }
        reserve()?;
        let storage = self.free.pop().expect("checked spare");
        let skipped = resized || l.frame - self.last != 1;
        let area = self
            .history
            .since(storage.holds(), l, offer.damage, skipped)
            .unwrap_or(full);
        // The rectangle is inside a layout whose packed extent was checked above.
        let request = Request {
            frame: transfer,
            area,
            bytes: area.width as usize * area.height as usize * 4,
        };
        self.incoming = Some(Incoming::new(storage, offer, request, skipped));
        self.last = l.frame;
        self.last_transfer = transfer;
        Ok(request)
    }

    /// Deadlines are checked on quiet turns too. Once a frame fails while
    /// on the stream the owner must bind a new channel. No resynchronization.
    fn check(&mut self, scope: Scope) -> Result<(), Failure> {
        if self.input.is_none() {
            return Err(Failure::Closed);
        }
        if scope != self.grant.scope {
            self.close();
            return Err(Failure::Stale);
        }
        self.incoming
            .as_ref()
            .map(|_| ())
            .ok_or(Failure::Incomplete)
    }

    /// The deadline limits waiting for the producer. Even a late owner
    /// takes only one bounded read per turn. When due, only a completely
    /// filled slice permits another turn. The clock is never restarted.
    pub fn turn(&mut self, scope: Scope, now: Instant) -> Result<Step, Failure> {
        self.check(scope)?;
        let pending = self.incoming.as_mut().expect("checked");
        let result = pending.step(self.input.as_mut().expect("checked"), now);
        if result.is_err() {
            self.close()
        }
        result
    }

    /// Recheck live authority even for a complete transfer. The producer's
    /// deadline cannot expire a picture that Session already received.
    pub fn publish(&mut self, scope: Scope) -> Result<WindowImageDamage, Failure> {
        self.check(scope)?;
        if !self.incoming.as_ref().is_some_and(Incoming::complete) {
            return Err(Failure::Incomplete);
        }
        let completed = self.incoming.take().expect("checked");
        let offer = completed.offer;
        // A partial repair cannot prove an old transparent area opaque.
        // Re-establish that optimization on the next whole receive.
        let whole_receive = completed.whole();
        self.opaque = completed.opaque && (whole_receive || self.opaque);
        let picture = completed.storage.accept(offer.layout).map_err(|_| {
            self.close();
            Failure::Invalid
        })?;
        // Repair of an older spare is independent of what Engine must
        // repaint. A gap or withdrawal can invalidate the latter even
        // after we have requested the bytes of a partial update.
        let whole = completed.skipped || self.repaint;
        let damage = if whole {
            Rect {
                x: 0,
                y: 0,
                width: offer.layout.size.width,
                height: offer.layout.size.height,
            }
        } else {
            offer.damage
        };
        let change = self.history.accepted(offer.layout, damage, whole);
        self.repaint = false;
        self.accepted_layout = Some(offer.layout);
        if let Some((old, _)) = self.current.replace((picture, change)) {
            debug_assert!(self.retiring.is_none());
            self.retiring = Some(old);
        }
        Ok(change)
    }

    pub(crate) fn opaque(&self) -> bool {
        self.opaque
    }

    pub fn reference(&mut self, scope: Scope, engine: EngineInstance) -> Option<WindowImageRef> {
        if self.input.is_none() || scope != self.grant.scope {
            return None;
        }
        let (picture, damage) = self.current.as_mut()?;
        picture.reference(engine, *damage)
    }

    /// Leave existing readers intact. The role owner decides whether
    /// the last picture may remain visible. It can drop this receiver.
    pub fn close(&mut self) {
        self.input = None;
        self.incoming = None;
    }

    /// Only the trusted display owner can supply the reference retained
    /// at use. Closing consumes the lane. Never select an unshown successor
    /// just because it was the most recent acceptance.
    pub fn into_displayed(mut self, scope: Scope, shown: WindowImageRef) -> Option<Displayed> {
        self.close();
        if scope != self.grant.scope {
            return None;
        }
        let id = shown.id();
        let image = self
            .current
            .take()
            .map(|(i, _)| i)
            .into_iter()
            .chain(self.retiring.take())
            .find(|i| i.generation() == id.generation && i.layout().frame == id.frame)?;
        Some(Displayed {
            image,
            reader: Some(shown),
        })
    }

    /// Called when the owner cannot establish a valid displayed baseline.
    pub fn invalidate_baseline(&mut self) {
        self.repaint = true;
        self.history.never_shown()
    }
}

/// Trusted display ownership during bounded rollback. This carries no
/// producer permission. The owner drops it when the layer is replaced or
/// removed. Output and visibility policy still apply to every use.
pub struct Displayed {
    image: WindowImageCustody,
    reader: Option<WindowImageRef>,
}

impl Displayed {
    /// Another output of this Engine can reuse the same reader. The
    /// caller applies full repaint when the output has no baseline.
    pub fn for_output(&self, engine: EngineInstance) -> Option<WindowImageRef> {
        self.reader
            .as_ref()
            .filter(|r| r.id().engine == engine)
            .cloned()
    }

    /// The owner has ended the previous Engine. A new one cannot enter
    /// until every previous reader is gone. The final drop wakes the owner.
    pub fn handoff(&mut self, engine: EngineInstance) -> Option<WindowImageRef> {
        if let Some(same) = self.for_output(engine) {
            return Some(same);
        }
        self.reader = None;
        let size = self.image.layout().size;
        let damage = WindowImageDamage {
            since: None,
            rect: Rect {
                x: 0,
                y: 0,
                width: size.width,
                height: size.height,
            },
        };
        let next = self.image.reference(engine, damage)?;
        self.reader = Some(next.clone());
        Some(next)
    }
}

fn image_charge(capacity: usize, extent: usize) -> u64 {
    let floor = (capacity as u64).next_multiple_of(4096) + 4096;
    floor.max(extent as u64)
}

#[cfg(all(test, feature = "experimental-resident-transfer"))]
#[path = "../tests/support/resident_charge.rs"]
mod resident_charge;

#[cfg(all(test, feature = "experimental-resident-transfer", target_os = "linux"))]
#[path = "../tests/support/panel_pins.rs"]
mod panel_pins;

#[cfg(all(
    test,
    feature = "experimental-resident-transfer",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[path = "../tests/support/queue_lifetime.rs"]
mod queue_lifetime;
