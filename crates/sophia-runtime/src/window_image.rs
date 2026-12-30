//! The private image of an application's window, from its storage to the
//! reference that Engine reads it through. The contract is
//! `docs/sophia-shared-pixel-memory.md`, "Handing the accepted image to
//! Engine". Which image Engine uses is decided in `WindowImageQueue`.
#[cfg(feature = "experimental-resident-transfer")]
pub(crate) mod disposal;
use sophia_protocol::{Rect, Size, SurfaceId};
use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Private images of one window that may exist at once, over all its rings:
/// reserved, held or still being read.
pub const MAX_WINDOW_IMAGES: usize = 4;

/// An image starts on such a boundary.
const IMAGE_ALIGNMENT: usize = 4096;

/// One Engine. No value is given twice in this process.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct EngineInstance(NonZeroU64);

impl EngineInstance {
    pub fn next() -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .ok()
            .and_then(NonZeroU64::new)
            .map(Self)
    }
}

/// The private images of one window, counted one by one.
pub struct WindowImages(Arc<Counted>);

struct Counted {
    window: SurfaceId,
    outstanding: AtomicUsize,
    released: Box<dyn Fn() + Send + Sync>,
}

/// Four images are outstanding. The charge comes back.
pub struct WindowImageLimit(pub Box<dyn Send + Sync>);

impl WindowImages {
    /// `released` is called once for each reference that
    /// [`WindowImageCustody::reference`] gave, after its last clone went. It
    /// runs on the thread that dropped that clone, the renderer's included,
    /// and must not block.
    pub fn new(window: SurfaceId, released: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(Counted {
            window,
            outstanding: AtomicUsize::new(0),
            released: Box::new(released),
        }))
    }

    /// One image of `capacity` zeroed bytes, which take up to a page more, so
    /// that they start on one. `charge` is dropped after them,
    /// also when the window has long closed. The last reader's thread may do
    /// that, so its `Drop` must not block.
    pub fn reserve(
        &self,
        capacity: usize,
        charge: Box<dyn Send + Sync>,
    ) -> Result<WindowImageStorage, WindowImageLimit> {
        let Some(place) = self.claim() else {
            return Err(WindowImageLimit(charge));
        };
        let bytes = vec![0; capacity + IMAGE_ALIGNMENT - 1].into_boxed_slice();
        let start = bytes.as_ptr().align_offset(IMAGE_ALIGNMENT);
        Ok(WindowImageStorage {
            pixels: start..start + capacity,
            #[cfg(not(feature = "experimental-resident-transfer"))]
            bytes,
            #[cfg(feature = "experimental-resident-transfer")]
            bytes: ImageBytes::Heap(
                bytes,
                Reservation {
                    _charge: charge,
                    place,
                },
            ),
            #[cfg(not(feature = "experimental-resident-transfer"))]
            _charge: charge,
            #[cfg(not(feature = "experimental-resident-transfer"))]
            place,
            holds: None,
        })
    }

    fn claim(&self) -> Option<Place> {
        let taken =
            self.0
                .outstanding
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                    (count < MAX_WINDOW_IMAGES).then_some(count + 1)
                });
        taken.ok().map(|_| Place(self.0.clone()))
    }

    #[cfg(feature = "experimental-resident-transfer")]
    pub(crate) fn reserve_resident(
        &self,
        capacity: usize,
        allowance: usize,
        ticket: disposal::Ticket,
        charge: Box<dyn Send + Sync>,
    ) -> Result<WindowImageStorage, crate::private_transfer::Failure> {
        use crate::private_transfer::Failure;
        let place = self.claim().ok_or(Failure::Budget)?;
        let reservation = Reservation {
            _charge: charge,
            place,
        };
        let pixels = disposal::Locked::reserve(reservation, ticket, || {
            sophia_linux_peer::ResidentPixels::reserve_tracked(capacity, allowance)
        })?;
        Ok(WindowImageStorage {
            pixels: 0..capacity,
            bytes: ImageBytes::Locked(pixels),
            holds: None,
        })
    }

    #[cfg(all(
        feature = "experimental-resident-transfer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn reserve_intake(
        &self,
        capacity: usize,
        allowance: usize,
        ticket: disposal::Ticket,
        charge: Box<dyn Send + Sync>,
    ) -> Result<WindowImageStorage, crate::private_transfer::Failure> {
        let place = self
            .claim()
            .ok_or(crate::private_transfer::Failure::Budget)?;
        let reservation = Reservation {
            _charge: charge,
            place,
        };
        let pixels = disposal::Locked::reserve(reservation, ticket, || {
            sophia_linux_peer::ResidentPixels::reserve_intake(capacity, allowance)
        })?;
        Ok(WindowImageStorage {
            pixels: 0..capacity,
            bytes: ImageBytes::Locked(pixels),
            holds: None,
        })
    }

    /// Whether `count` more images fit, for a ring that needs all of them.
    pub fn room_for(&self, count: usize) -> bool {
        count <= MAX_WINDOW_IMAGES - self.outstanding()
    }

    pub fn outstanding(&self) -> usize {
        self.0.outstanding.load(Ordering::Relaxed)
    }
}

struct Place(Arc<Counted>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.outstanding.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(feature = "experimental-resident-transfer")]
struct Reservation {
    _charge: Box<dyn Send + Sync>,
    place: Place,
}

#[cfg(feature = "experimental-resident-transfer")]
enum ImageBytes {
    Heap(Box<[u8]>, Reservation),
    Locked(disposal::Locked),
}

#[cfg(feature = "experimental-resident-transfer")]
impl std::ops::Deref for ImageBytes {
    type Target = [u8];
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Heap(bytes, _) => bytes,
            Self::Locked(locked) => locked.pixels().bytes(),
        }
    }
}

#[cfg(feature = "experimental-resident-transfer")]
impl std::ops::DerefMut for ImageBytes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Heap(bytes, _) => bytes,
            Self::Locked(locked) => locked.pixels_mut().bytes_mut(),
        }
    }
}

/// Bytes that nobody reads, and the only way to write an image.
// Fields drop in this order: the bytes, their charge, their place.
pub struct WindowImageStorage {
    #[cfg(not(feature = "experimental-resident-transfer"))]
    bytes: Box<[u8]>,
    #[cfg(feature = "experimental-resident-transfer")]
    bytes: ImageBytes,
    /// Where the image may be in `bytes`.
    pixels: std::ops::Range<usize>,
    #[cfg(not(feature = "experimental-resident-transfer"))]
    _charge: Box<dyn Send + Sync>,
    #[cfg(not(feature = "experimental-resident-transfer"))]
    place: Place,
    /// The accepted image that the bytes still are.
    holds: Option<WindowImageLayout>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowImageLayout {
    /// The accepted frame, from one up.
    pub frame: u64,
    pub size: Size,
    pub stride: u32,
    /// 1 premultiplied BGRA, 2 opaque BGRX.
    pub format: u32,
}

impl WindowImageLayout {
    /// The bytes of an image that is tightly packed, as the contract has it.
    pub(crate) fn bytes(self) -> Option<usize> {
        let width = u32::try_from(self.size.width).ok()?;
        let height = usize::try_from(self.size.height).ok()?;
        let packed = width.checked_mul(4)? == self.stride;
        let bytes = usize::try_from(self.stride).ok()?.checked_mul(height)?;
        (packed && bytes > 0 && self.frame != 0 && matches!(self.format, 1 | 2)).then_some(bytes)
    }
}

impl WindowImageStorage {
    fn place(&self) -> &Place {
        #[cfg(not(feature = "experimental-resident-transfer"))]
        return &self.place;
        #[cfg(feature = "experimental-resident-transfer")]
        match &self.bytes {
            ImageBytes::Heap(_, reservation) => &reservation.place,
            ImageBytes::Locked(locked) => locked.place(),
        }
    }

    #[cfg(all(feature = "experimental-resident-transfer", target_os = "linux"))]
    pub(crate) fn unfilled_mapping(&mut self) -> Option<&mut sophia_linux_peer::ResidentPixels> {
        match &mut self.bytes {
            ImageBytes::Locked(locked) if self.holds.is_none() => Some(locked.pixels_mut()),
            _ => None,
        }
    }

    #[cfg(all(
        feature = "experimental-resident-transfer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn protect_intake(&mut self, quarantine: disposal::Quarantine) {
        let ImageBytes::Locked(held) = &mut self.bytes else {
            unreachable!("intake uses locked storage")
        };
        held.protect(quarantine);
    }

    #[cfg(all(
        feature = "experimental-resident-transfer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn intake_mapping(&mut self) -> Option<&mut sophia_linux_peer::ResidentPixels> {
        self.holds = None;
        self.unfilled_mapping()
    }

    pub fn capacity(&self) -> usize {
        self.pixels.len()
    }

    /// The accepted image in it, whole. None after any write.
    pub fn holds(&self) -> Option<WindowImageLayout> {
        self.holds
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        self.holds = None;
        &mut self.bytes[self.pixels.clone()]
    }

    /// Fixes the pixels and gives them an image generation of their own. The
    /// caller has written the whole image. The storage comes back if `layout`
    /// is not one of the contract's or does not fit.
    pub fn accept(self, layout: WindowImageLayout) -> Result<WindowImageCustody, Self> {
        let Some(len) = layout.bytes().filter(|len| *len <= self.capacity()) else {
            return Err(self);
        };
        let Some(generation) = crate::next_cpu_pixel_version() else {
            return Err(self);
        };
        Ok(WindowImageCustody(Arc::new(Image {
            #[cfg(not(feature = "experimental-resident-transfer"))]
            storage: self,
            #[cfg(feature = "experimental-resident-transfer")]
            storage: disposal::Published::new(self),
            layout,
            len,
            generation,
        })))
    }
}

struct Image {
    #[cfg(not(feature = "experimental-resident-transfer"))]
    storage: WindowImageStorage,
    #[cfg(feature = "experimental-resident-transfer")]
    storage: disposal::Published,
    layout: WindowImageLayout,
    len: usize,
    generation: NonZeroU64,
}

/// Session's hold on an accepted image. It is no reader. When it is dropped,
/// the bytes go with the last reference.
pub struct WindowImageCustody(Arc<Image>);

impl WindowImageCustody {
    pub fn layout(&self) -> WindowImageLayout {
        self.0.layout
    }

    pub fn generation(&self) -> NonZeroU64 {
        self.0.generation
    }

    /// The one reference for one Engine. None while an earlier one is left: a
    /// next Engine gets the image when the old one can no longer read it.
    pub fn reference(
        &mut self,
        engine: EngineInstance,
        damage: WindowImageDamage,
    ) -> Option<WindowImageRef> {
        // Only this value and the reader hold the image, and the reader makes
        // no more of them, so a count of one cannot rise behind this.
        (Arc::strong_count(&self.0) == 1).then(|| WindowImageRef {
            id: WindowImageId {
                engine,
                window: self.0.storage.place().0.window,
                frame: self.0.layout.frame,
                generation: self.0.generation,
            },
            damage,
            reader: Arc::new(Reader(Some(self.0.clone()))),
        })
    }

    /// The storage again, once no reference is left. It does not wait.
    pub fn reclaim(self) -> Result<WindowImageStorage, Self> {
        Arc::try_unwrap(self.0)
            .map(|image| {
                #[cfg(not(feature = "experimental-resident-transfer"))]
                let mut storage = image.storage;
                #[cfg(feature = "experimental-resident-transfer")]
                let mut storage = image.storage.reuse();
                storage.holds = Some(image.layout);
                storage
            })
            .map_err(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowImageDamage {
    /// In pixels of the image. It may be empty.
    pub rect: Rect,
    /// The accepted frame before this one, withdrawn or not. None: the whole
    /// image is new.
    pub since: Option<u64>,
}

/// Names one image exactly.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct WindowImageId {
    pub engine: EngineInstance,
    pub window: SurfaceId,
    pub frame: u64,
    pub generation: NonZeroU64,
}

/// Engine's reference. Clones go into its frames, and the image is released
/// once, with the last of them. It is no permission to show the window.
#[derive(Clone)]
pub struct WindowImageRef {
    id: WindowImageId,
    damage: WindowImageDamage,
    reader: Arc<Reader>,
}

struct Reader(Option<Arc<Image>>);

impl Drop for Reader {
    fn drop(&mut self) {
        if let Some(image) = self.0.take() {
            let counted = image.storage.place().0.clone();
            // First the hold, so that whoever is called finds it gone.
            drop(image);
            (counted.released)();
        }
    }
}

impl WindowImageRef {
    fn image(&self) -> &Image {
        self.reader.0.as_ref().expect("a reader holds its image")
    }

    pub fn id(&self) -> WindowImageId {
        self.id
    }

    pub fn layout(&self) -> WindowImageLayout {
        self.image().layout
    }

    pub fn damage(&self) -> WindowImageDamage {
        self.damage
    }

    /// The image and no byte of the storage behind it.
    pub fn bytes(&self) -> &[u8] {
        let image = self.image();
        &image.storage.bytes[image.storage.pixels.clone()][..image.len]
    }
}

impl std::fmt::Debug for WindowImageRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WindowImageRef")
            .field("id", &self.id)
            .field("damage", &self.damage)
            .finish_non_exhaustive()
    }
}
