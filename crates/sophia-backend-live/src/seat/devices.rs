//! The devices one seat has given out, and who still holds each of them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

struct HeldDevice<D> {
    path: PathBuf,
    device: D,
    holders: usize,
    /// Holders that only wait to release what the device still shows. They
    /// draw nothing, so the seat can be given back without them.
    aside: usize,
}

/// logind gives a device to a session once, so a second opening of a card
/// shares the first instead of asking again.
pub(super) struct SeatDevices<D> {
    held: BTreeMap<u64, HeldDevice<D>>,
    next_token: u64,
}

impl<D> Default for SeatDevices<D> {
    fn default() -> Self {
        Self {
            held: BTreeMap::new(),
            next_token: 1,
        }
    }
}

impl<D> SeatDevices<D> {
    pub(super) fn share(&mut self, path: &Path) -> Option<(u64, &D)> {
        let (token, held) = self.held.iter_mut().find(|(_, held)| held.path == path)?;
        held.holders += 1;
        Some((*token, &held.device))
    }

    pub(super) fn insert(&mut self, path: PathBuf, device: D) -> u64 {
        let token = self.next_token;
        self.next_token = self.next_token.saturating_add(1);
        self.held.insert(
            token,
            HeldDevice {
                path,
                device,
                holders: 1,
                aside: 0,
            },
        );
        token
    }

    pub(super) fn hold_aside(&mut self, token: u64) {
        if let Some(held) = self.held.get_mut(&token) {
            held.holders += 1;
            held.aside += 1;
        }
    }

    /// The device, once its last holder has closed it.
    pub(super) fn close(&mut self, token: u64, aside: bool) -> Option<D> {
        let held = self.held.get_mut(&token)?;
        held.holders -= 1;
        held.aside -= usize::from(aside);
        if held.holders != 0 {
            return None;
        }
        self.held.remove(&token).map(|held| held.device)
    }

    pub(super) fn in_use(&self) -> usize {
        self.held
            .values()
            .map(|held| held.holders - held.aside)
            .sum()
    }

    pub(super) fn take_all(&mut self) -> impl Iterator<Item = D> + use<D> {
        std::mem::take(&mut self.held)
            .into_values()
            .map(|held| held.device)
    }
}
