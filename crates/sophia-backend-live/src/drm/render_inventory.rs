use std::fs::{self, File, OpenOptions};
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use rustix::fs::{OFlags, fstat, major, minor, stat};

mod admitted_opener;
#[cfg(all(
    feature = "seat-control",
    feature = "libdrm-events",
    feature = "gbm-probe"
))]
mod donor;
mod selection;
use super::seat_inventory::{SeatDrmCard, discover_admitted_seat_cards, policy as seat_policy};
pub use admitted_opener::LiveAdmittedRenderDeviceOpener;
use selection::{RenderCandidate, admit_candidate, validate_identity};

#[derive(Debug)]
pub struct LiveRenderDevice {
    pub file: File,
    pub identity: LiveRenderDeviceIdentitySnapshot,
}

/// Identity observed when the render node was opened, not a liveness guarantee.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveRenderDeviceIdentitySnapshot {
    pub node: PathBuf,
    pub device: u64,
    pub inode: u64,
    pub device_number: u64,
    pub physical_device: PathBuf,
}

impl LiveRenderDeviceIdentitySnapshot {
    /// The node name came from the admitted sysfs record and was checked against
    /// the opened descriptor's dev_t. Primary-node descriptors are not render nodes.
    pub fn is_render_node(&self) -> bool {
        self.node
            .file_name()
            .is_some_and(|name| seat_policy::is_node_name(name, "renderD"))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveRenderDeviceInventoryError {
    InvalidSeat,
    DiscoveryUnavailable,
    CapacityExceeded,
    AmbiguousRenderNode,
    OpenFailed,
    IdentityChanged,
    InvalidDevice,
}

impl std::fmt::Display for LiveRenderDeviceInventoryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for LiveRenderDeviceInventoryError {}

/// Opens at most sixteen render devices assigned to the explicit seat.
/// Connected outputs and KMS capabilities do not determine membership.
pub fn discover_seat_render_devices(
    seat: &str,
) -> Result<Vec<LiveRenderDevice>, LiveRenderDeviceInventoryError> {
    discover_admitted_seat_render_devices(seat, &crate::LiveGpuAdmission::default())
}

pub fn discover_admitted_seat_render_devices(
    seat: &str,
    admission: &crate::LiveGpuAdmission,
) -> Result<Vec<LiveRenderDevice>, LiveRenderDeviceInventoryError> {
    discover_render_devices_on_cards(&render_cards(seat, admission)?)
}

pub(crate) fn discover_render_devices_on_cards(
    cards: &[SeatDrmCard],
) -> Result<Vec<LiveRenderDevice>, LiveRenderDeviceInventoryError> {
    let selected = select_render_candidates(cards)?;
    // The complete selection is bounded before the first descriptor is opened.
    selected
        .into_iter()
        .map(|candidate| {
            let card = cards
                .iter()
                .find(|card| card.physical_device == candidate.physical_device)
                .ok_or(LiveRenderDeviceInventoryError::IdentityChanged)?;
            card.validate_current(&card.seat)
                .map_err(|_| LiveRenderDeviceInventoryError::IdentityChanged)?;
            let device = open_candidate(candidate)?;
            card.validate_current(&card.seat)
                .map_err(|_| LiveRenderDeviceInventoryError::IdentityChanged)?;
            Ok(device)
        })
        .collect()
}

/// Captures render-device membership and identity without opening the devices.
/// This is used for hotplug comparison; persistent device files are opened only
/// by `discover_seat_render_devices` after the comparison has settled.
pub fn snapshot_seat_render_inventory(
    seat: &str,
) -> Result<Vec<LiveRenderDeviceIdentitySnapshot>, LiveRenderDeviceInventoryError> {
    snapshot_admitted_seat_render_inventory(seat, &crate::LiveGpuAdmission::default())
}

pub fn snapshot_admitted_seat_render_inventory(
    seat: &str,
    admission: &crate::LiveGpuAdmission,
) -> Result<Vec<LiveRenderDeviceIdentitySnapshot>, LiveRenderDeviceInventoryError> {
    let selected = select_render_candidates(&render_cards(seat, admission)?)?;
    selected.iter().map(snapshot_candidate).collect()
}

fn snapshot_candidate(
    candidate: &RenderCandidate,
) -> Result<LiveRenderDeviceIdentitySnapshot, LiveRenderDeviceInventoryError> {
    use LiveRenderDeviceInventoryError as E;
    let name = candidate.sysfs_node.file_name().ok_or(E::InvalidDevice)?;
    let path = Path::new("/dev/dri").join(name);
    let metadata = fs::metadata(&path).map_err(|_| E::OpenFailed)?;
    let physical =
        fs::canonicalize(candidate.sysfs_node.join("device")).map_err(|_| E::IdentityChanged)?;
    let device_number = metadata.rdev();
    if device_number != candidate.device_number {
        return Err(E::IdentityChanged);
    }
    Ok(LiveRenderDeviceIdentitySnapshot {
        node: path,
        device: metadata.dev(),
        inode: metadata.ino(),
        device_number,
        physical_device: physical,
    })
}

fn open_candidate(
    candidate: RenderCandidate,
) -> Result<LiveRenderDevice, LiveRenderDeviceInventoryError> {
    use LiveRenderDeviceInventoryError as E;
    let name = candidate.sysfs_node.file_name().ok_or(E::InvalidDevice)?;
    let path = Path::new("/dev/dri").join(name);
    let before = stat(&path).map_err(|_| E::OpenFailed)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags((OFlags::CLOEXEC | OFlags::NOFOLLOW).bits() as i32)
        .open(&path)
        .map_err(|_| E::OpenFailed)?;
    let opened = fstat(&file).map_err(|_| E::InvalidDevice)?;
    let after = stat(&path).map_err(|_| E::IdentityChanged)?;
    let physical = fs::canonicalize(format!(
        "/sys/dev/char/{}:{}/device",
        major(opened.st_rdev),
        minor(opened.st_rdev),
    ))
    .map_err(|_| E::IdentityChanged)?;
    let current =
        fs::canonicalize(candidate.sysfs_node.join("device")).map_err(|_| E::IdentityChanged)?;
    if current != physical
        || selection::node_device_number(&candidate.sysfs_node) != Some(candidate.device_number)
    {
        return Err(E::IdentityChanged);
    }
    validate_identity(&candidate, &before, &opened, &after, &physical)?;
    Ok(LiveRenderDevice {
        file,
        identity: LiveRenderDeviceIdentitySnapshot {
            node: path,
            device: opened.st_dev,
            inode: opened.st_ino,
            device_number: opened.st_rdev,
            physical_device: physical,
        },
    })
}

#[cfg(all(
    feature = "seat-control",
    feature = "libdrm-events",
    feature = "gbm-probe"
))]
/// The admitted render device that draws for `card`, when it has none itself.
/// `cards` is the complete admitted inventory. Nothing is opened here.
pub(crate) fn admit_render_donor(
    card: &SeatDrmCard,
    cards: &[SeatDrmCard],
) -> Result<Option<LiveAdmittedRenderDeviceOpener>, LiveRenderDeviceInventoryError> {
    use LiveRenderDeviceInventoryError as E;
    let mut inventory = Vec::with_capacity(cards.len());
    for card in cards {
        card.validate_current(&card.seat)
            .map_err(|_| E::IdentityChanged)?;
        inventory.push(donor::CardRenderer {
            physical_device: card.physical_device.clone(),
            render: selection::render_sibling_with(
                Path::new("/sys/class/drm"),
                &card.physical_device,
                true,
            )?,
        });
    }
    let Some(render) = donor::donor(&card.physical_device, &inventory)? else {
        return Ok(None);
    };
    let lender = cards
        .iter()
        .find(|card| card.physical_device == render.physical_device)
        .ok_or(E::IdentityChanged)?;
    let opener = LiveAdmittedRenderDeviceOpener::from_primary(lender)?;
    if opener.render_identity().device_number != render.device_number
        || opener.render_identity().physical_device != render.physical_device
    {
        return Err(E::IdentityChanged);
    }
    Ok(Some(opener))
}

#[cfg(all(
    feature = "seat-control",
    feature = "libdrm-events",
    feature = "gbm-probe"
))]
impl SeatDrmCard {
    /// Probe only. Never substitute another card's renderer or open a node.
    pub(crate) fn has_render_sibling(&self) -> Result<bool, LiveRenderDeviceInventoryError> {
        use LiveRenderDeviceInventoryError as E;
        self.validate_current(&self.seat)
            .map_err(|_| E::IdentityChanged)?;
        let sibling = selection::render_sibling_with(
            Path::new("/sys/class/drm"),
            &self.physical_device,
            true,
        )?;
        if let Some(candidate) = &sibling {
            let snapshot = snapshot_candidate(candidate)?;
            let node = rustix::fs::lstat(&snapshot.node).map_err(|_| E::IdentityChanged)?;
            if rustix::fs::FileType::from_raw_mode(node.st_mode)
                != rustix::fs::FileType::CharacterDevice
                || (node.st_dev, node.st_ino, node.st_rdev)
                    != (snapshot.device, snapshot.inode, snapshot.device_number)
                || snapshot.physical_device != self.physical_device
                || selection::node_device_number(&candidate.sysfs_node)
                    != Some(snapshot.device_number)
            {
                return Err(E::IdentityChanged);
            }
        }
        self.validate_current(&self.seat)
            .map_err(|_| E::IdentityChanged)?;
        Ok(sibling.is_some())
    }
}

fn render_cards(
    seat: &str,
    admission: &crate::LiveGpuAdmission,
) -> Result<Vec<SeatDrmCard>, LiveRenderDeviceInventoryError> {
    use LiveRenderDeviceInventoryError as E;
    if !seat_policy::valid_seat(seat) {
        return Err(E::InvalidSeat);
    }
    discover_admitted_seat_cards(seat, admission).map_err(|_| E::DiscoveryUnavailable)
}

fn select_render_candidates(
    cards: &[SeatDrmCard],
) -> Result<Vec<RenderCandidate>, LiveRenderDeviceInventoryError> {
    let mut selected = Vec::new();
    for card in cards {
        if let Some(candidate) =
            selection::render_sibling(Path::new("/sys/class/drm"), &card.physical_device)?
        {
            admit_candidate(&mut selected, candidate)?;
        }
    }
    selected.sort_by(|left, right| left.sysfs_node.cmp(&right.sysfs_node));
    Ok(selected)
}
