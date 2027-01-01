//! Which render device draws for a card that may have none of its own.
//! A decision over an inventory already taken: it opens and probes nothing.

use std::path::{Path, PathBuf};

use super::LiveRenderDeviceInventoryError as E;
use super::selection::{RenderCandidate, admit_candidate};

const CAPACITY: usize = 16;

/// One admitted card and the render node on the same physical device.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CardRenderer {
    pub physical_device: PathBuf,
    pub render: Option<RenderCandidate>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum ScanoutRenderer {
    Own(RenderCandidate),
    /// Another admitted card's render device. Its frames must be linear.
    Donor(RenderCandidate),
    NoDonor,
    /// Several devices could draw. Nothing here says which one should.
    AmbiguousDonor,
}

/// `cards` is the complete admitted inventory of one seat. A card with a render
/// node never borrows, and the order of the inventory never decides.
pub(super) fn scanout_renderer(
    physical_device: &Path,
    cards: &[CardRenderer],
) -> Result<ScanoutRenderer, E> {
    if cards.len() > CAPACITY {
        return Err(E::CapacityExceeded);
    }
    let mut own = None;
    let mut donors = Vec::new();
    for card in cards {
        if card.physical_device == physical_device && own.replace(&card.render).is_some() {
            return Err(E::IdentityChanged);
        }
        let Some(render) = &card.render else {
            continue;
        };
        if render.physical_device != card.physical_device {
            return Err(E::IdentityChanged);
        }
        admit_candidate(&mut donors, render.clone())?;
    }
    let own = own.ok_or(E::IdentityChanged)?;
    if let Some(render) = own {
        return Ok(ScanoutRenderer::Own(render.clone()));
    }
    Ok(match donors.len() {
        0 => ScanoutRenderer::NoDonor,
        1 => ScanoutRenderer::Donor(donors.remove(0)),
        _ => ScanoutRenderer::AmbiguousDonor,
    })
}

/// The donor for a card, or nothing for a card that draws with its own.
pub(super) fn donor(
    physical_device: &Path,
    cards: &[CardRenderer],
) -> Result<Option<RenderCandidate>, E> {
    match scanout_renderer(physical_device, cards)? {
        ScanoutRenderer::Own(_) => Ok(None),
        ScanoutRenderer::Donor(render) => Ok(Some(render)),
        ScanoutRenderer::NoDonor => Err(E::DiscoveryUnavailable),
        ScanoutRenderer::AmbiguousDonor => Err(E::AmbiguousRenderNode),
    }
}

#[path = "../../../tests/support/render_donor.rs"]
mod tests;
