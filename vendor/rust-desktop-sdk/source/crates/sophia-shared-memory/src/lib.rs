//! Experimental byte storage for supervised processes. No authority or wire protocol.
//! See README.md for the trust boundary, target guarantees and fork restrictions.
#![allow(clippy::new_without_default)]

use std::io;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "darwin.rs"]
mod platform;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[path = "unsupported.rs"]
mod platform;

#[cfg(target_os = "macos")]
pub use platform::MachRingEntry;

#[cfg(all(unix, target_has_atomic = "64"))]
mod application;
#[cfg(all(unix, target_has_atomic = "64"))]
pub use application::{ApplicationWriter, SessionSource};

mod source;
pub use source::{MAX_READ_BYTES, SourceError, SourceLayout, SourceReader, SourceRole};

mod ring;
pub use ring::{FrameLease, Layout, Offer, ProducerRing, RingReader, SlotGuard, SnapshotPool};

pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SLOTS: usize = 4;

#[derive(Debug)]
pub enum Error {
    Invalid,
    Busy,
    Stale,
    Changed,
    Exhausted,
    Unsupported,
    Mach(i32),
    System(io::Error),
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::System(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Compiled operations. Individual kernel calls can still fail.
/// No bit authenticates a peer or enables a public transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub local_freeze: bool,
    pub verified_import: bool,
    pub ring: bool,
    pub reversible_transfer: bool,
}

pub const fn capabilities() -> Capabilities {
    let native = cfg!(any(target_os = "linux", target_os = "macos"));
    Capabilities {
        local_freeze: native,
        verified_import: cfg!(target_os = "linux"),
        ring: native,
        reversible_transfer: false,
    }
}

fn check_size(n: usize) -> Result<()> {
    if n == 0 || n > MAX_BYTES {
        return Err(Error::Invalid);
    }
    Ok(())
}

/// Sole writer. Freezing consumes this value, including on failure.
pub struct WritableRegion(platform::Writer);

impl WritableRegion {
    pub fn new(bytes: usize) -> Result<Self> {
        check_size(bytes)?;
        Ok(Self(platform::Writer::new(bytes)?))
    }
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        self.0.bytes_mut()
    }
    pub fn freeze(self) -> Result<ImmutableRegion> {
        Ok(ImmutableRegion(self.0.freeze()?))
    }
    /// No backend has proved reversible withdrawal of all writable aliases.
    /// On refusal the caller retains its region. No copy fallback.
    pub fn try_transfer(&mut self) -> Result<TransferToken> {
        Err(Error::Unsupported)
    }
}

/// No token is constructible until a backend proves revocation and safe reuse.
#[derive(Debug)]
pub enum TransferToken {}

/// Owns stable backing. Validating the content remains the application's job.
pub struct ImmutableRegion(platform::Frozen);

impl ImmutableRegion {
    pub fn bytes(&self) -> &[u8] {
        self.0.bytes()
    }
    /// Consumes the descriptor on every outcome. Validate seals before size.
    #[cfg(target_os = "linux")]
    pub fn import(file: std::os::fd::OwnedFd, bytes: usize) -> Result<Self> {
        check_size(bytes)?;
        Ok(Self(platform::Frozen::import(file, bytes)?))
    }
    #[cfg(target_os = "linux")]
    pub fn descriptor(&self) -> std::os::fd::BorrowedFd<'_> {
        self.0.descriptor()
    }
}

/// Return (sender, receiver) for a caller-owned event loop. Publish state
/// before signalling. On WouldBlock the queue already contains a wake.
/// Drain and recheck the owner's state before sleeping. A byte grants nothing.
#[cfg(unix)]
pub fn notification_pair() -> Result<(
    std::os::unix::net::UnixStream,
    std::os::unix::net::UnixStream,
)> {
    let (tx, rx) = std::os::unix::net::UnixStream::pair()?;
    tx.set_nonblocking(true)?;
    rx.set_nonblocking(true)?;
    Ok((tx, rx))
}

#[cfg(all(
    target_os = "linux",
    target_has_atomic = "64",
    feature = "experimental-pixel-pull"
))]
pub use application::PullMap;
