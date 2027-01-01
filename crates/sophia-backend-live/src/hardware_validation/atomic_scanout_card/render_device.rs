use super::{RealAtomicScanoutCard, RealAtomicScanoutPageFlipSession};
use crate::prelude::*;

#[derive(Debug)]
pub struct RealAtomicScanoutRenderDeviceDiscovery {
    device: RenderDevice,
}

#[derive(Debug)]
enum RenderDevice {
    /// The card's own file, which the renderer shares.
    Card(std::fs::File),
    /// Another admitted card's render node, checked again at every open.
    #[cfg(all(feature = "drm-hotplug", feature = "seat-control"))]
    Donor(Box<crate::LiveAdmittedRenderDeviceOpener>),
}

impl RealAtomicScanoutRenderDeviceDiscovery {
    pub fn from_card(card: &RealAtomicScanoutCard) -> io::Result<Self> {
        Ok(Self {
            device: RenderDevice::Card(card.try_clone_file()?),
        })
    }

    #[cfg(all(feature = "drm-hotplug", feature = "seat-control"))]
    fn from_donor(donor: crate::LiveAdmittedRenderDeviceOpener) -> Self {
        Self {
            device: RenderDevice::Donor(Box::new(donor)),
        }
    }
}

impl RenderDeviceDiscoveryBackend for RealAtomicScanoutRenderDeviceDiscovery {
    type Device = std::fs::File;

    fn open_render_device(&self) -> io::Result<Self::Device> {
        match &self.device {
            RenderDevice::Card(card) => card.try_clone(),
            #[cfg(all(feature = "drm-hotplug", feature = "seat-control"))]
            RenderDevice::Donor(donor) => donor
                .open()
                .map(|device| device.file)
                .map_err(io::Error::other),
        }
    }
}

/// Another card's render device, when a session's card has none of its own.
#[derive(Debug, Default)]
pub(super) struct RenderDonor {
    #[cfg(all(feature = "drm-hotplug", feature = "seat-control"))]
    opener: Option<crate::LiveAdmittedRenderDeviceOpener>,
}

impl RenderDonor {
    fn physical_device(&self) -> Option<&std::path::Path> {
        #[cfg(all(feature = "drm-hotplug", feature = "seat-control"))]
        if let Some(donor) = &self.opener {
            return Some(&donor.render_identity().physical_device);
        }
        None
    }
}

impl RealAtomicScanoutPageFlipSession {
    pub fn render_device_discovery(&self) -> io::Result<RealAtomicScanoutRenderDeviceDiscovery> {
        #[cfg(all(feature = "drm-hotplug", feature = "seat-control"))]
        if let Some(donor) = &self.render_donor.opener {
            return Ok(RealAtomicScanoutRenderDeviceDiscovery::from_donor(
                donor.clone(),
            ));
        }
        RealAtomicScanoutRenderDeviceDiscovery::from_card(&self.card)
    }

    #[cfg(all(feature = "drm-hotplug", feature = "seat-control"))]
    pub(crate) fn borrow_renderer(&mut self, donor: crate::LiveAdmittedRenderDeviceOpener) {
        self.render_donor.opener = Some(donor);
    }

    /// The physical device of a borrowed renderer, as it was admitted.
    pub(crate) fn render_donor(&self) -> Option<&std::path::Path> {
        self.render_donor.physical_device()
    }
}
