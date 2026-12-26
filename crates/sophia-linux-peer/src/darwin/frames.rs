//! Private frame fixture for one trusted, directly spawned peer.
//! No global service, file descriptor passing or per-client format. The
//! reusable producer keeps a writable alias. Only private bytes may escape.
use super::DarwinChild;
use libc::mach_port_t as Port;
use std::io;

pub const FRAME_BYTES: usize = 640 * 360 * 4;
const VM_FLAGS_ANYWHERE: i32 = 1;
const BOOTSTRAP: i32 = 4;
const MAP_MEM_VM_COPY: i32 = 0x200000;
const VM_INHERIT_NONE: u32 = 2;
const COMPLEX: u32 = 0x80000000;
const COPY_SEND: u8 = 19;
const MAKE_SEND: u32 = 20;
const PORT_SEND: u8 = 17;
const SEND_TIMEOUT: u32 = 1 | 0x10;
const RECEIVE_AUDIT_TIMEOUT: u32 = 2 | 0x100 | (3 << 24);

// Darwin mach/message.h. One inline port descriptor followed by the
// kernel-supplied format-0 audit trailer, with 4-byte message alignment.
#[derive(Default)]
#[repr(C)]
struct Message {
    bits: u32,
    size: u32,
    remote: Port,
    local: Port,
    voucher: Port,
    id: i32,
    count: u32,
    name: Port,
    pad: u32,
    reserved: u16,
    disposition: u8,
    kind: u8,
}

#[derive(Default)]
#[repr(C)]
struct Packet {
    message: Message,
    format: u32,
    trailer_size: u32,
    sequence: u32,
    security: [u32; 2],
    audit: [u32; 8],
}
const _: () = assert!(size_of::<Message>() == 40 && size_of::<Packet>() == 92);

unsafe extern "C" {
    static mach_task_self_: Port;
    fn mach_port_allocate(task: Port, right: u32, name: *mut Port) -> i32;
    fn mach_port_insert_right(task: Port, name: Port, right: Port, kind: u32) -> i32;
    fn mach_port_destroy(task: Port, name: Port) -> i32;
    fn mach_port_deallocate(task: Port, name: Port) -> i32;
    fn posix_spawnattr_setspecialport_np(
        attrs: *mut libc::posix_spawnattr_t,
        port: Port,
        which: i32,
    ) -> i32;
    fn task_get_special_port(task: Port, which: i32, port: *mut Port) -> i32;
    fn mach_make_memory_entry_64(
        task: Port,
        extent: *mut u64,
        address: u64,
        permission: i32,
        entry: *mut Port,
        parent: Port,
    ) -> i32;
    fn mach_vm_map(
        task: Port,
        address: *mut u64,
        size: u64,
        mask: u64,
        flags: i32,
        object: Port,
        offset: u64,
        copy: libc::boolean_t,
        current: i32,
        maximum: i32,
        inheritance: u32,
    ) -> i32;
    fn mach_vm_read_overwrite(
        task: Port,
        address: u64,
        size: u64,
        data: u64,
        copied: *mut u64,
    ) -> i32;
    fn mach_msg(
        message: *mut Message,
        options: u32,
        send: u32,
        receive: u32,
        name: Port,
        timeout: u32,
        notify: Port,
    ) -> i32;
    fn mach_msg_destroy(message: *mut Message);
}

fn check(result: i32, step: &str) -> io::Result<()> {
    if result == libc::KERN_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::other(format!("{step} ({result:#x})")))
    }
}

pub struct FrameInbox(Port);
impl FrameInbox {
    pub fn new() -> io::Result<Self> {
        let mut port = 0;
        // SAFETY: the output points to a live name. This task owns both rights.
        unsafe {
            check(
                mach_port_allocate(mach_task_self_, 1, &mut port),
                "allocate inbox",
            )?;
            let inbox = Self(port);
            check(
                mach_port_insert_right(mach_task_self_, port, port, MAKE_SEND),
                "insert send",
            )?;
            Ok(inbox)
        }
    }

    pub(super) fn install(&self, attrs: &mut libc::posix_spawnattr_t) -> i32 {
        // SAFETY: the spawn owner initialized attrs and holds the inbox through exec.
        unsafe { posix_spawnattr_setspecialport_np(attrs, self.0, BOOTSTRAP) }
    }

    /// Poll exactly once. The child queues its offer before the corresponding
    /// 9P request, so a missing message must refuse without stalling the owner.
    pub fn receive(&self, child: &DarwinChild, sequence: i32) -> io::Result<FrameOffer> {
        let offer = self.next_offer()?;
        child.check_sender(offer.0.audit)?;
        if offer.0.message.id != sequence {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(offer)
    }

    fn next_offer(&self) -> io::Result<FrameOffer> {
        let mut packet = Packet::default();
        // SAFETY: the receive buffer spans the whole packet including the trailer.
        let result = unsafe {
            mach_msg(
                (&raw mut packet).cast(),
                RECEIVE_AUDIT_TIMEOUT,
                0,
                size_of::<Packet>() as u32,
                self.0,
                0,
                0,
            )
        };
        check(result, "receive snapshot")?;
        let offer = FrameOffer(packet);
        let message = &offer.0.message;
        if message.size != size_of::<Message>() as u32
            || message.bits & COMPLEX == 0
            || message.local != self.0
            || message.remote != 0
            || message.voucher != 0
            || message.count != 1
            || message.kind != 0
            || message.disposition != PORT_SEND
            || matches!(message.name, 0 | u32::MAX)
            || offer.0.format != 0
            || offer.0.trailer_size != 52
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(offer)
    }
}
impl Drop for FrameInbox {
    fn drop(&mut self) {
        // SAFETY: the owner destroys its private receive right and any queued offers.
        unsafe { mach_port_destroy(mach_task_self_, self.0) };
    }
}

struct SendRight(Port);
impl Drop for SendRight {
    fn drop(&mut self) {
        // SAFETY: the sender owns one user reference, including on send failure.
        unsafe { mach_port_deallocate(mach_task_self_, self.0) };
    }
}

struct Mapping {
    address: u64,
    extent: usize,
}
impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: these exact pages came from a successful allocate or map.
        unsafe { libc::vm_deallocate(mach_task_self_, self.address as _, self.extent as _) };
    }
}

fn extent() -> io::Result<usize> {
    // SAFETY: sysconf takes a constant selector.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if page <= 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(FRAME_BYTES.next_multiple_of(page as usize))
}

/// Use only in the fixed child with its private bootstrap send right.
pub fn publish_snapshot(sequence: i32, pixels: &[u8]) -> io::Result<()> {
    let inbox = bootstrap()?;
    send_to(inbox.0, sequence, pixels)
}

fn bootstrap() -> io::Result<SendRight> {
    let mut port = 0;
    // SAFETY: task_get_special_port returns an owned send right.
    check(
        unsafe { task_get_special_port(mach_task_self_, BOOTSTRAP, &mut port) },
        "bootstrap",
    )?;
    Ok(SendRight(port))
}

/// Copy the registered reader right to the fixed diagnostic parent.
///
/// # Safety
/// Hold a live read-only SDK ring entry for the call. Never forward an
/// arbitrary right, an integer supplied by a client or a writable mapping.
pub unsafe fn publish_ring_entry(sequence: i32, entry: Port) -> io::Result<()> {
    let inbox = bootstrap()?;
    send_entry(inbox.0, sequence, entry)
}

fn send_to(inbox: Port, sequence: i32, pixels: &[u8]) -> io::Result<()> {
    if pixels.len() != FRAME_BYTES {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let extent = extent()?;
    let mut address = 0;
    // SAFETY: allocate fresh, zero-filled pages. Never include heap padding.
    check(
        unsafe {
            libc::vm_allocate(
                mach_task_self_,
                &mut address,
                extent as _,
                VM_FLAGS_ANYWHERE,
            )
        },
        "allocate pixels",
    )?;
    let image = Mapping {
        address: address as u64,
        extent,
    };
    // SAFETY: the allocation is independent of the input and covers the exact logical bytes.
    unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), address as *mut u8, FRAME_BYTES) };
    let mut size = extent as u64;
    let mut entry = 0;
    // SAFETY: the live page-aligned allocation covers size bytes, with zero tail.
    check(
        unsafe {
            mach_make_memory_entry_64(
                mach_task_self_,
                &mut size,
                image.address,
                MAP_MEM_VM_COPY | libc::VM_PROT_READ,
                &mut entry,
                0,
            )
        },
        "snapshot",
    )?;
    let entry = SendRight(entry);
    if size != extent as u64 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    drop(image);
    send_entry(inbox, sequence, entry.0)
}

fn send_entry(inbox: Port, sequence: i32, name: Port) -> io::Result<()> {
    let mut message = Message {
        bits: COMPLEX | u32::from(COPY_SEND),
        size: size_of::<Message>() as u32,
        remote: inbox,
        id: sequence,
        count: 1,
        name,
        disposition: COPY_SEND,
        ..Message::default()
    };
    // SAFETY: both ports live through the send, which copies rather than moves rights.
    check(
        unsafe {
            mach_msg(
                &mut message,
                SEND_TIMEOUT,
                size_of::<Message>() as u32,
                0,
                0,
                0,
                0,
            )
        },
        "send frame entry",
    )
}

/// Unmapped until the caller has checked current Session authority.
pub struct FrameOffer(Packet);
impl Drop for FrameOffer {
    fn drop(&mut self) {
        // SAFETY: this is a complete successful receive, still owning all descriptors.
        unsafe { mach_msg_destroy(&mut self.0.message) };
    }
}

impl FrameOffer {
    /// Borrow the received name for a synchronous import. The packet
    /// releases it on drop, including on authorization or mapping failure.
    pub fn as_raw_port(&self) -> Port {
        self.0.message.name
    }

    /// Use a private copy. No Rust reference is formed over foreign storage.
    pub fn copy_into(self, pixels: &mut [u8]) -> io::Result<()> {
        if pixels.len() != FRAME_BYTES {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let extent = extent()?;
        let mut address = 0;
        // SAFETY: the message owns the memory entry. Both current and maximum
        // protections are read-only. No guest-supplied offset or size is used.
        check(
            unsafe {
                mach_vm_map(
                    mach_task_self_,
                    &mut address,
                    extent as u64,
                    0,
                    VM_FLAGS_ANYWHERE,
                    self.0.message.name,
                    0,
                    0,
                    libc::VM_PROT_READ,
                    libc::VM_PROT_READ,
                    VM_INHERIT_NONE,
                )
            },
            "map snapshot",
        )?;
        let view = Mapping { address, extent };
        let mut copied = 0;
        // SAFETY: view remains mapped and pixels is exclusively borrowed for the copy.
        check(
            unsafe {
                mach_vm_read_overwrite(
                    mach_task_self_,
                    view.address,
                    FRAME_BYTES as u64,
                    pixels.as_mut_ptr() as u64,
                    &mut copied,
                )
            },
            "read snapshot",
        )?;
        if copied != FRAME_BYTES as u64 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    }
}
