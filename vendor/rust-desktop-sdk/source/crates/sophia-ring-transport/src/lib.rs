//! Experimental fixed-slot Linux SPSC transport. Each endpoint keeps the only
//! writable mapping of its outgoing slots and its own cursors. A transferred
//! descriptor can only acquire new read-only mappings after sealing.
//!
//! Based on the queue geometry, separate indices and observed-waiter scheme of
//! redox-rings ca86de0 (MIT, see LICENSE.redox). The split ownership and private
//! byte snapshots are required at Sophia's client/server boundary.
#![cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#![deny(unsafe_op_in_unsafe_fn)]

use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, fcntl_get_seals, memfd_create};
use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};
use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

// Queue one bounded fragment per slot. All 9P length and message validation
// still belongs to the private stream decoder.
const SLOTS: usize = 16;
pub const SLOT_BYTES: usize = 4096;
const WORD: usize = 8;
const STRIDE: usize = SLOT_BYTES + WORD;
const TAIL: usize = 0;
const HEAD: usize = 128;
const WAIT: usize = 256;
const DATA: usize = 384;
const SIZE: usize = DATA + SLOTS * STRIDE;
pub const MAPPING_BYTES: usize = SIZE;
const READABLE: u64 = 1;
const WRITABLE: u64 = 2;

fn seals() -> SealFlags {
    SealFlags::GROW | SealFlags::SHRINK | SealFlags::FUTURE_WRITE | SealFlags::SEAL
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "inconsistent transport ring")
}

// Mappings are page aligned and pinned in size. Offsets come exclusively
// from local constants or a masked local cursor. All shared access is atomic,
// including copying the peer's payload before the protocol decoder sees it.
struct Mapping(*mut c_void);

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: this object owns the entire fixed-size mapping.
        unsafe {
            let _ = munmap(self.0, SIZE);
        }
    }
}

// SAFETY: moving an endpoint transfers its local cursor and mapping; the
// descriptor can only create read-only mappings after setup.
unsafe impl Send for Mapping {}

fn word(map: &Mapping, offset: usize) -> &AtomicU64 {
    // SAFETY: mmap returns a page-aligned region; all offsets are aligned
    // and derived from bounded local indices, independent of peer input.
    unsafe { &*map.0.cast::<u8>().add(offset).cast::<AtomicU64>() }
}

pub struct Local {
    map: Mapping,
}

impl Local {
    pub fn create() -> io::Result<(Self, File)> {
        let file = File::from(memfd_create(
            "sophia-control-ring",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )?);
        file.set_len(SIZE as u64)?;
        // SAFETY: the descriptor is private until after the size and write seals.
        let map = unsafe {
            Mapping(mmap(
                std::ptr::null_mut(),
                SIZE,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &file,
                0,
            )?)
        };
        // Keep the unique writable mapping out of forked children.
        unsafe {
            rustix::mm::madvise(map.0, SIZE, rustix::mm::Advice::LinuxDontFork)?;
        }
        fcntl_add_seals(&file, seals())?;
        Ok((Self { map }, file))
    }

    pub fn connect(self, remote: &File) -> io::Result<Endpoint> {
        if !fcntl_get_seals(remote)?.contains(seals()) || remote.metadata()?.len() != SIZE as u64 {
            return Err(invalid());
        }
        // SAFETY: the size cannot change, and we access mutable peer data only
        // through aligned atomic loads. No peer data is treated as a Rust type.
        let peer = unsafe {
            Mapping(mmap(
                std::ptr::null_mut(),
                SIZE,
                ProtFlags::READ,
                MapFlags::SHARED,
                remote,
                0,
            )?)
        };
        if [HEAD, TAIL, WAIT]
            .iter()
            .any(|&offset| word(&peer, offset).load(Ordering::SeqCst) != 0)
        {
            return Err(invalid());
        }
        Ok(Endpoint {
            local: self,
            peer,
            tail: 0,
            head: 0,
        })
    }
}

pub struct Endpoint {
    local: Local,
    peer: Mapping,
    tail: u64,
    head: u64,
}

fn slot(cursor: u64) -> usize {
    DATA + (cursor as usize & (SLOTS - 1)) * STRIDE
}

impl Endpoint {
    fn occupied(&self, outbound: bool) -> io::Result<usize> {
        let used = if outbound {
            self.tail
                .wrapping_sub(word(&self.peer, HEAD).load(Ordering::SeqCst))
        } else {
            word(&self.peer, TAIL)
                .load(Ordering::SeqCst)
                .wrapping_sub(self.head)
        };
        if used > SLOTS as u64 {
            return Err(invalid());
        }
        Ok(used as usize)
    }

    /// Writes one fragment. The boolean requests a doorbell for a sleeping reader.
    pub fn push(&mut self, bytes: &[u8]) -> io::Result<bool> {
        if bytes.is_empty() || bytes.len() > SLOT_BYTES {
            return Err(invalid());
        }
        self.push_bytes(bytes).map(|(_, wake)| wake)
    }

    fn push_bytes(&mut self, bytes: &[u8]) -> io::Result<(usize, bool)> {
        if bytes.is_empty() {
            return Ok((0, false));
        }
        let credit = SLOTS - self.occupied(true)?;
        if credit == 0 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let count = bytes.len().min(credit * SLOT_BYTES);
        for fragment in bytes[..count].chunks(SLOT_BYTES) {
            self.fill_slot(fragment);
            self.tail = self.tail.wrapping_add(1);
        }
        word(&self.local.map, TAIL).store(self.tail, Ordering::SeqCst);
        Ok((
            count,
            word(&self.peer, WAIT).load(Ordering::SeqCst) & READABLE != 0,
        ))
    }

    fn fill_slot(&self, bytes: &[u8]) {
        let at = slot(self.tail);
        for (i, part) in bytes.chunks(WORD).enumerate() {
            let mut padded = [0; WORD];
            padded[..part.len()].copy_from_slice(part);
            word(&self.local.map, at + (i + 1) * WORD)
                .store(u64::from_ne_bytes(padded), Ordering::Relaxed);
        }
        word(&self.local.map, at).store(bytes.len() as u64, Ordering::Relaxed);
    }

    /// Takes a private snapshot. Capacity notifications wake a blocked writer.
    pub fn pop(&mut self, bytes: &mut [u8; SLOT_BYTES]) -> io::Result<(usize, bool)> {
        let len = self.next_len()?;
        Ok((len, self.take_slot(&mut bytes[..len])))
    }

    fn next_len(&self) -> io::Result<usize> {
        if self.occupied(false)? == 0 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let at = slot(self.head);
        let len = word(&self.peer, at).load(Ordering::Relaxed);
        if !(1..=SLOT_BYTES as u64).contains(&len) {
            return Err(invalid());
        }
        Ok(len as usize)
    }

    fn take_slot(&mut self, destination: &mut [u8]) -> bool {
        let at = slot(self.head);
        for (i, part) in destination.chunks_mut(WORD).enumerate() {
            let data = word(&self.peer, at + (i + 1) * WORD)
                .load(Ordering::Relaxed)
                .to_ne_bytes();
            part.copy_from_slice(&data[..part.len()]);
        }
        self.head = self.head.wrapping_add(1);
        word(&self.local.map, HEAD).store(self.head, Ordering::SeqCst);
        word(&self.peer, WAIT).load(Ordering::SeqCst) & WRITABLE != 0
    }

    /// Arm before checking the opposite cursor. An earlier publication is
    /// visible on recheck; a later publication observes our armed flag.
    pub fn arm(&self, want_read: bool, want_write: bool) -> io::Result<bool> {
        let interests = (u64::from(want_read) * READABLE) | (u64::from(want_write) * WRITABLE);
        word(&self.local.map, WAIT).store(interests, Ordering::SeqCst);
        Ok((want_read && self.occupied(false)? != 0)
            || (want_write && self.occupied(true)? < SLOTS))
    }

    pub fn disarm(&self) {
        word(&self.local.map, WAIT).store(0, Ordering::SeqCst);
    }
}

mod stream;
pub use stream::{Notification, RingStream};

pub mod local;
pub mod packet;
mod rights;
#[path = "../tests/support/validation.rs"]
mod validation;
