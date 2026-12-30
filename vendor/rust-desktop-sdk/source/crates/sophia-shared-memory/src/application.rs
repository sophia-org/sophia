//! Ownership of one application writer, independent of the channel codec.
use crate::{SourceError, SourceLayout, SourceRole};
use std::os::fd::OwnedFd;
use std::sync::atomic::AtomicU64;

/// A single early descriptor. Drop closes it even if the grant never arrives.
pub struct SessionSource(OwnedFd);

impl SessionSource {
    /// Take the one descriptor on the authenticated Session image channel.
    ///
    /// # Safety
    ///
    /// On Linux the issuer must supply coherent, initialized storage of fixed size with
    /// no other writer. No other party may access a slot during a mutable
    /// borrow. The caller must preserve these conditions until unmap, including
    /// after revocation. Never access or drop the mapping in a forked child.
    /// A caller cannot establish these properties from the length alone.
    #[allow(unsafe_code)]
    pub unsafe fn from_session(fd: OwnedFd) -> Self {
        Self(fd)
    }

    /// Map only after matching the grant. Consume the descriptor on all paths.
    pub fn map(self, layout: SourceLayout) -> Result<ApplicationWriter, SourceError> {
        if layout.role() != SourceRole::Application {
            return Err(SourceError::Invalid);
        }
        #[cfg(target_os = "linux")]
        {
            let map = crate::platform::ApplicationMap::new(self.0, layout.source_bytes())?;
            Ok(ApplicationWriter { layout, map })
        }
        #[cfg(not(target_os = "linux"))]
        {
            drop(self.0);
            Err(SourceError::Unsupported)
        }
    }
}

/// Exclusive mapping, released by Drop. The protocol owner checks RingReady
/// and the previous use's release before lending any slot to the renderer.
pub struct ApplicationWriter {
    #[cfg(target_os = "linux")]
    map: crate::platform::ApplicationMap,
    #[cfg(target_os = "linux")]
    layout: SourceLayout,
    #[cfg(not(target_os = "linux"))]
    _unavailable: std::convert::Infallible,
}

impl ApplicationWriter {
    pub fn slot(&mut self, slot: usize) -> Result<(&AtomicU64, &mut [u8]), SourceError> {
        #[cfg(target_os = "linux")]
        {
            let offset = self.layout.slot_offset(slot)? as usize;
            Ok(self.map.slot(offset, self.layout.capacity()))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = slot;
            Err(SourceError::Unsupported)
        }
    }
}

/// Headerless application source. Keep the exclusive writer through revocation.
#[cfg(all(target_os = "linux", feature = "experimental-pixel-pull"))]
pub struct PullMap(crate::platform::ApplicationMap);

#[cfg(all(target_os = "linux", feature = "experimental-pixel-pull"))]
impl PullMap {
    pub fn bind(source: SessionSource, bytes: usize) -> Result<Self, SourceError> {
        crate::platform::ApplicationMap::pull(source.0, bytes).map(Self)
    }

    pub fn pixels(&mut self) -> &mut [u8] {
        self.0.pixels()
    }
}
