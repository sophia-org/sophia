use crate::prelude::*;

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// The first identity ever minted in a process. The seat's class identities
/// are small (the session pins 1 and 2), and a minted identity must never be
/// mistaken for one of them.
pub const NATIVE_LIBINPUT_FIRST_MINTED_DEVICE_RAW: u64 = 256;

/// One counter for the whole process, not one per roster: a seat that is
/// closed and reopened builds a new roster, and a device returning to it
/// must not be handed an identity a device that left the old one had.
static NEXT_MINTED_RAW: AtomicU64 = AtomicU64::new(NATIVE_LIBINPUT_FIRST_MINTED_DEVICE_RAW);

/// The kernel bus type a uinput device reports, `BUS_VIRTUAL` in
/// `linux/input.h`.
const BUS_VIRTUAL: u32 = 0x06;

#[path = "../../../tests/support/owner_keyboard.rs"]
mod owner_keyboard_tests;

/// The event node was selected before opening the seat. Never infer owner
/// trust from a bus code, device name or the absence of a virtual flag.
pub(super) fn owner_keyboard_name(node: &std::fs::File) -> Option<String> {
    use rustix::fs::{OFlags, fcntl_getfl, fstatfs};
    use std::os::fd::AsRawFd;
    const SYSFS_MAGIC: u64 = 0x62656572; // linux/magic.h
    if !fcntl_getfl(node).ok()?.contains(OFlags::PATH)
        || fstatfs(node).ok()?.f_type as u64 != SYSFS_MAGIC
    {
        return None;
    }
    let resolved = std::fs::read_link(format!("/proc/self/fd/{}", node.as_raw_fd())).ok()?;
    match_keyboard_node(Path::new("/sys"), node, &resolved)
}

fn match_keyboard_node(root: &Path, node: &std::fs::File, path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let devices = root.join("devices");
    let name = path.file_name()?.to_str()?;
    let number = name.strip_prefix("event")?;
    if number.is_empty()
        || !number.bytes().all(|b| b.is_ascii_digit())
        || !path.starts_with(&devices)
        || path.starts_with(devices.join("virtual"))
    {
        return None;
    }
    let class = root.join("class/input").join(name);
    if class.canonicalize().ok()? != path {
        return None;
    }
    let bus = std::fs::read_to_string(path.join("device/id/bustype")).ok()?;
    let bus = u16::from_str_radix(bus.trim(), 16).ok()?;
    let held = node.metadata().ok()?;
    let current = class.metadata().ok()?;
    (bus != 0
        && u32::from(bus) != BUS_VIRTUAL
        && held.is_dir()
        && (held.dev(), held.ino()) == (current.dev(), current.ino()))
        .then(|| name.to_owned())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NativeDeviceCapabilities {
    pub keyboard: bool,
    /// Advertises both KEY_F12 and KEY_PAUSE for local review and withdrawal.
    pub review_keys: bool,
    pub pointer: bool,
    pub touch: bool,
}

/// What libinput knows a device by. Built in one place from the libinput
/// device and consumed by the roster; the name and path stay here and are
/// never printed or placed on a packet.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeDeviceIdentity {
    pub sysname: String,
    pub vendor: u32,
    pub product: u32,
    pub capabilities: NativeDeviceCapabilities,
    pub virtual_bus: bool,
}

/// One admitted device as the rest of the backend may see it: an opaque
/// identity and what it can do. Deliberately `Copy` with no strings, so an
/// inventory cannot carry a name out.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeLibinputDeviceRecord {
    pub device: DeviceId,
    pub capabilities: NativeDeviceCapabilities,
    pub virtual_bus: bool,
}

/// The devices currently on the seat, keyed by the kernel name libinput
/// reports on every event. Every admission mints a fresh identity, never
/// reissued in this process, so a device that leaves and returns is a new
/// one and nothing that remembered the old identity can be fooled by the
/// return.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeLibinputDeviceRoster {
    entries: BTreeMap<String, NativeLibinputDeviceRecord>,
}

impl Default for NativeLibinputDeviceRoster {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeLibinputDeviceRoster {
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Admits a device under a fresh identity. A name already present is
    /// replaced, which only happens if libinput announced an addition twice
    /// without a removal between; the earlier identity is then gone the same
    /// way a removal would have taken it.
    pub fn admit(&mut self, identity: &NativeDeviceIdentity) -> NativeLibinputDeviceRecord {
        let record = NativeLibinputDeviceRecord {
            device: DeviceId::from_raw(NEXT_MINTED_RAW.fetch_add(1, Ordering::AcqRel)),
            capabilities: identity.capabilities,
            virtual_bus: identity.virtual_bus,
        };
        self.entries.insert(identity.sysname.clone(), record);
        record
    }

    pub fn evict(&mut self, sysname: &str) -> Option<NativeLibinputDeviceRecord> {
        self.entries.remove(sysname)
    }

    pub(super) fn owner_keyboards(&self, node: &std::fs::File) -> Vec<DeviceId> {
        use rustix::fs::{Mode, OFlags, openat};
        use std::os::unix::fs::MetadataExt;

        // Only the class directory selects the whole seat. A stale single
        // pin must never fall back to a different member of the roster.
        let class = node.metadata().and_then(|held| {
            let current = std::fs::metadata("/sys/class/input")?;
            Ok((held.dev(), held.ino()) == (current.dev(), current.ino()))
        });
        if !matches!(class, Ok(true)) {
            return owner_keyboard_name(node)
                .and_then(|name| self.device_for(&name))
                .into_iter()
                .collect();
        }
        let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC;
        self.entries
            .iter()
            .filter_map(|(name, record)| {
                if !record.capabilities.review_keys || record.virtual_bus {
                    return None;
                }
                let event = openat(node, name.as_str(), flags, Mode::empty()).ok()?;
                (owner_keyboard_name(&event.into())? == *name).then_some(record.device)
            })
            .collect()
    }

    pub fn device_for(&self, sysname: &str) -> Option<DeviceId> {
        self.entries.get(sysname).map(|record| record.device)
    }

    pub fn inventory(&self) -> Vec<NativeLibinputDeviceRecord> {
        self.entries.values().copied().collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Whether the kernel reports the device on the virtual bus, read from sysfs
/// by the event node's name. Unreadable means not virtual: a device the
/// kernel will not describe is treated as hardware, which is the claim that
/// costs more to get wrong in the other direction.
///
/// Whoever creates a uinput device chooses its bus, but not its place: the
/// kernel keeps it below `devices/virtual/input`. A uhid device, such as a
/// Bluetooth keyboard, has another place and stays hardware.
pub fn native_device_virtual_bus(sysname: &str) -> bool {
    native_device_virtual_bus_under(Path::new("/sys/class/input"), sysname)
}

/// The same reading against any root, so a test can lay out a sysfs of its
/// own. A name that is not a plain node name reads as not virtual.
pub fn native_device_virtual_bus_under(sys_root: &Path, sysname: &str) -> bool {
    if sysname.is_empty() || sysname.contains('/') || sysname.contains("..") {
        return false;
    }
    let node = sys_root.join(sysname);
    if std::fs::canonicalize(&node).is_ok_and(|place| {
        let place: Vec<_> = place.iter().collect();
        place
            .windows(3)
            .any(|part| part == ["devices", "virtual", "input"])
    }) {
        return true;
    }
    let path = node.join("device").join("id").join("bustype");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| u32::from_str_radix(text.trim(), 16).ok())
        .is_some_and(|bus| bus == BUS_VIRTUAL)
}
