//! The private image of an application's window, from its storage to the
//! reference that Engine reads it through. The contract is
//! `docs/sophia-shared-pixel-memory.md`, "Handing the accepted image to
//! Engine". Which image Engine uses is decided in `WindowImageQueue`.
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
        let taken =
            self.0
                .outstanding
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                    (count < MAX_WINDOW_IMAGES).then_some(count + 1)
                });
        if taken.is_err() {
            return Err(WindowImageLimit(charge));
        }
        let place = Place(self.0.clone());
        let bytes = vec![0; capacity + IMAGE_ALIGNMENT - 1].into_boxed_slice();
        let start = bytes.as_ptr().align_offset(IMAGE_ALIGNMENT);
        Ok(WindowImageStorage {
            pixels: start..start + capacity,
            bytes,
            _charge: charge,
            place,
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

/// Bytes that nobody reads, and the only way to write an image.
// Fields drop in this order: the bytes, their charge, their place.
pub struct WindowImageStorage {
    bytes: Box<[u8]>,
    /// Where the image may be in `bytes`.
    pixels: std::ops::Range<usize>,
    _charge: Box<dyn Send + Sync>,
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
            storage: self,
            layout,
            len,
            generation,
        })))
    }
}

struct Image {
    storage: WindowImageStorage,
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
                window: self.0.storage.place.0.window,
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
            .map(|image| WindowImageStorage {
                holds: Some(image.layout),
                ..image.storage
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
            let counted = image.storage.place.0.clone();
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
