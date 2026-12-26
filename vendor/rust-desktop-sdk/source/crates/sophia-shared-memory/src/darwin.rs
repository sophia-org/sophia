//! Mach operations used on macOS and PureDarwin ARM64. No global port names.
#![allow(unsafe_code)]
// The SDK already pins libc. Keep its deprecated Mach declarations local.
#![allow(deprecated)]
use crate::{Error, Result};
use std::ptr::NonNull;

type Port = libc::mach_port_t;
const VM_COPY: i32 = 0x200000;
const VM_SHARE: i32 = 0x400000;
const INHERIT_NONE: u32 = 2;

unsafe extern "C" {
    fn mach_make_memory_entry_64(
        task: Port,
        size: *mut u64,
        address: u64,
        permission: i32,
        entry: *mut Port,
        parent: Port,
    ) -> i32;
    fn mach_port_deallocate(task: Port, port: Port) -> i32;
    // PureDarwin exports vm_inherit, not mach_vm_inherit.
    fn vm_inherit(task: Port, address: usize, bytes: usize, inheritance: u32) -> i32;
    fn mach_vm_read_overwrite(task: Port, address: u64, bytes: u64, dst: u64, out: *mut u64)
    -> i32;
}

fn task() -> Port {
    // SAFETY: libSystem initializes this task-local port at process startup.
    unsafe { libc::mach_task_self_ }
}

fn check(status: i32) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::Mach(status))
    }
}

struct Entry(Port);
impl Drop for Entry {
    fn drop(&mut self) {
        // SAFETY: a successful make-entry call transferred this send reference.
        unsafe { mach_port_deallocate(task(), self.0) };
    }
}

struct Map {
    ptr: NonNull<u8>,
    len: usize,
    extent: usize,
}
impl Map {
    fn extent(len: usize) -> Result<usize> {
        // SAFETY: sysconf has no pointer arguments.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if page <= 0 {
            return Err(Error::Unsupported);
        }
        len.checked_next_multiple_of(page as usize)
            .ok_or(Error::Invalid)
    }

    fn allocate(len: usize) -> Result<Self> {
        let extent = Self::extent(len)?;
        let mut address = 0;
        // SAFETY: create fresh, zeroed pages at a kernel-selected address.
        unsafe {
            check(libc::vm_allocate(
                task(),
                &mut address,
                extent,
                libc::VM_FLAGS_ANYWHERE,
            ))?
        };
        let map = Self::owned(address, len, extent)?;
        // SAFETY: only the current task may retain the producer's writable view.
        unsafe { check(vm_inherit(task(), address, extent, INHERIT_NONE))? };
        Ok(map)
    }
    fn owned(address: usize, len: usize, extent: usize) -> Result<Self> {
        let Some(ptr) = NonNull::new(address as *mut u8) else {
            // SAFETY: release an unusable address returned by the kernel.
            unsafe { libc::vm_deallocate(task(), address, extent) };
            return Err(Error::Invalid);
        };
        Ok(Self { ptr, len, extent })
    }
    fn entry(&self, mode: i32) -> Result<Entry> {
        let mut size = self.extent as u64;
        let mut port = 0;
        let read = libc::VM_PROT_READ;
        // SAFETY: our allocation covers the complete rounded range. No
        // producer-supplied right is accepted as proof of immutability.
        unsafe {
            check(mach_make_memory_entry_64(
                task(),
                &mut size,
                self.ptr.as_ptr() as u64,
                mode | read,
                &mut port,
                0,
            ))?
        };
        let entry = Entry(port);
        if size != self.extent as u64 {
            return Err(Error::Invalid);
        }
        Ok(entry)
    }

    fn view(&self, mode: i32) -> Result<Self> {
        let entry = self.entry(mode)?;
        Self::map_reader(entry.0, self.len)
    }

    fn map_reader(name: Port, len: usize) -> Result<Self> {
        // A null object would ask for anonymous storage, not a registration.
        if matches!(name, 0 | u32::MAX) {
            return Err(Error::Invalid);
        }
        let extent = Self::extent(len)?;
        let read = libc::VM_PROT_READ;
        let mut addr = 0;
        // SAFETY: read-only current and maximum permissions, no fork inheritance.
        unsafe {
            check(libc::mach_vm_map(
                task(),
                &mut addr,
                extent as u64,
                0,
                libc::VM_FLAGS_ANYWHERE,
                name,
                0,
                0,
                read,
                read,
                INHERIT_NONE,
            ))?
        };
        Self::owned(addr as usize, len, extent)
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: all borrows have ended and this object owns the whole view.
        unsafe { libc::vm_deallocate(task(), self.ptr.as_ptr() as usize, self.extent) };
    }
}

/// One owned send right to a live, read-only ring entry. The producer
/// still has a writable mapping. This is never an immutable image.
pub struct MachRingEntry(Entry);

impl MachRingEntry {
    /// Borrow this task-local name for a synchronous COPY_SEND handoff.
    /// Do not move, release or retain the number after dropping the entry.
    pub fn as_raw_port(&self) -> libc::mach_port_t {
        self.0.0
    }
}

pub(super) struct Writer(Map);
impl Writer {
    pub fn new(len: usize) -> Result<Self> {
        Map::allocate(len).map(Self)
    }
    pub fn ring(len: usize) -> Result<Self> {
        Self::new(len)
    }
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: sole writable view. No Rust slice is formed over its live reader alias.
        unsafe { std::slice::from_raw_parts_mut(self.0.ptr.as_ptr(), self.0.len) }
    }
    pub fn freeze(self) -> Result<Frozen> {
        self.0.view(VM_COPY).map(Frozen)
    }
    pub fn ring_entry(&self) -> Result<MachRingEntry> {
        self.0.entry(VM_SHARE).map(MachRingEntry)
    }
    pub fn reader(&self) -> Result<Reader> {
        self.0.view(VM_SHARE).map(Reader)
    }
}

pub(super) struct Frozen(Map);
// SAFETY: the private copy was created here, has no writable alias and
// remains mapped until the last consumer drops it.
unsafe impl Send for Frozen {}
unsafe impl Sync for Frozen {}
impl Frozen {
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the view is stable and never exposes page padding.
        unsafe { std::slice::from_raw_parts(self.0.ptr.as_ptr(), self.0.len) }
    }
}

pub(super) struct Reader(Map);
// SAFETY: the read-only view has no thread affinity and all access goes
// through kernel copy into a separate, exclusively borrowed destination.
unsafe impl Send for Reader {}
impl Reader {
    pub fn import(name: Port, len: usize) -> Result<Self> {
        Map::map_reader(name, len).map(Reader)
    }
    pub fn inherit_read_only(&mut self) -> Result<()> {
        // SAFETY: covers only this reader's mapping. Both maximum and current
        // protections are READ. The writer stays VM_INHERIT_NONE.
        unsafe {
            check(vm_inherit(
                task(),
                self.0.ptr.as_ptr() as usize,
                self.0.extent,
                0, /* VM_INHERIT_SHARE */
            ))
        }
    }
    pub fn read(&self, offset: usize, dst: &mut [u8]) -> Result<()> {
        if offset
            .checked_add(dst.len())
            .is_none_or(|end| end > self.0.len)
        {
            return Err(Error::Invalid);
        }
        // A single large overwrite caused one minor fault per producer page
        // on the next fill on the ARM64 Mini. Bounded pieces kept the same
        // private destination and avoided that cost. This is a tuning choice,
        // not a kernel guarantee. Check the generation around the entire copy.
        const CHUNK: usize = 32 * 1024;
        for (i, dst) in dst.chunks_mut(CHUNK).enumerate() {
            let offset = offset + i * CHUNK;
            let mut copied = 0;
            // SAFETY: disjoint initialized regions, checked extent and exclusive
            // destination. Never form an immutable slice over mutable source bytes.
            unsafe {
                check(mach_vm_read_overwrite(
                    task(),
                    self.0.ptr.as_ptr() as u64 + offset as u64,
                    dst.len() as u64,
                    dst.as_mut_ptr() as u64,
                    &mut copied,
                ))?
            };
            if copied != dst.len() as u64 {
                return Err(Error::Changed);
            }
        }
        Ok(())
    }
}
