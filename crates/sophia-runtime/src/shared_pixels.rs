//! Immutable CPU pixels whose backing follows every renderer lease.
//! ISB (Immutable Shared Buffers) retain a validated sealed memfd mapping.
use std::ops::Deref;
use std::sync::{Arc, Weak};

#[derive(Clone)]
enum Backing {
    Bytes(Arc<[u8]>),
    #[cfg(not(target_os = "macos"))]
    Isb(Arc<sophia_linux_peer::SealedMapping>),
    #[cfg(not(target_os = "macos"))]
    Owned(Arc<Box<[u8]>>),
}

/// Cloning retains backing without copying pixels. An ISB backing can only
/// enter through a completed `ValidatedIsbPixels` scan; the mapping remains
/// alive until the last consumer drops its handle.
#[derive(Clone)]
pub struct SharedPixels(Backing, Option<std::num::NonZeroU64>);

/// Observes final consumer release without retaining pixel storage. Once
/// released, the backing cannot be resurrected through this watch.
pub struct SharedPixelsWatch(WeakBacking);

enum WeakBacking {
    Bytes(Weak<[u8]>),
    #[cfg(not(target_os = "macos"))]
    Isb(Weak<sophia_linux_peer::SealedMapping>),
    #[cfg(not(target_os = "macos"))]
    Owned(Weak<Box<[u8]>>),
}

impl SharedPixelsWatch {
    pub fn released(&self) -> bool {
        match &self.0 {
            WeakBacking::Bytes(bytes) => bytes.strong_count() == 0,
            #[cfg(not(target_os = "macos"))]
            WeakBacking::Isb(mapping) => mapping.strong_count() == 0,
            #[cfg(not(target_os = "macos"))]
            WeakBacking::Owned(bytes) => bytes.strong_count() == 0,
        }
    }
}

impl From<Arc<[u8]>> for SharedPixels {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self(Backing::Bytes(bytes), crate::next_cpu_pixel_version())
    }
}

impl SharedPixels {
    pub fn pixel_version(&self) -> Option<std::num::NonZeroU64> {
        self.1
    }
    pub fn watch(&self) -> SharedPixelsWatch {
        SharedPixelsWatch(match &self.0 {
            Backing::Bytes(bytes) => WeakBacking::Bytes(Arc::downgrade(bytes)),
            #[cfg(not(target_os = "macos"))]
            Backing::Isb(mapping) => WeakBacking::Isb(Arc::downgrade(mapping)),
            #[cfg(not(target_os = "macos"))]
            Backing::Owned(bytes) => WeakBacking::Owned(Arc::downgrade(bytes)),
        })
    }

    // Keep the Box allocation intact: Arc<[u8]>::from(Box) would copy pixels.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn owned(bytes: Box<[u8]>) -> Self {
        Self(
            Backing::Owned(Arc::new(bytes)),
            crate::next_cpu_pixel_version(),
        )
    }

    #[cfg(not(target_os = "macos"))]
    pub(crate) fn isb(mapping: sophia_linux_peer::SealedMapping) -> Self {
        Self(
            Backing::Isb(Arc::new(mapping)),
            crate::next_cpu_pixel_version(),
        )
    }
}

impl Deref for SharedPixels {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match &self.0 {
            Backing::Bytes(bytes) => bytes,
            #[cfg(not(target_os = "macos"))]
            Backing::Isb(mapping) => mapping.bytes(),
            #[cfg(not(target_os = "macos"))]
            Backing::Owned(bytes) => bytes,
        }
    }
}

impl AsRef<[u8]> for SharedPixels {
    fn as_ref(&self) -> &[u8] {
        self
    }
}
