//! What a silent monitor's last picture still uses, kept apart from its owner.
//!
//! Removing a framebuffer whose picture the kernel has not reported yet makes
//! the caller wait for it, with every mode lock of that card held. So nothing
//! here is released before the picture's completion fence has signalled. The
//! fence belongs to this one picture: nobody has to read the card's events,
//! which a new owner of the same card reads meanwhile.

use super::*;
use crate::hardware_validation::atomic_scanout_card::AtomicCursorImage;

/// The CRTC and planes that a silent monitor's last picture still occupies.
#[cfg_attr(
    not(feature = "seat-control"),
    allow(dead_code, reason = "only a seat's discovery chooses routes")
)]
#[derive(Clone, Copy, Debug)]
pub struct LiveSilentRoute {
    pub(crate) card_device: u64,
    pub(crate) selection: crate::LibdrmNativePrimaryPlaneSelection,
}

#[cfg_attr(
    not(feature = "seat-control"),
    allow(dead_code, reason = "only a seat's discovery chooses routes")
)]
impl LiveSilentRoute {
    /// Those on this card, without the one of `connector` itself. Its own route
    /// makes a monitor no less usable: Session is what leaves it out.
    pub(super) fn others_on(
        routes: &[Self],
        card_device: u64,
        connector: Option<u32>,
    ) -> Vec<crate::LibdrmNativePrimaryPlaneSelection> {
        routes
            .iter()
            .filter(|route| route.card_device == card_device)
            .map(|route| route.selection)
            .filter(|selection| Some(selection.connector_id()) != connector)
            .collect()
    }
}

pub struct LiveSilentScanout {
    connector: String,
    route: LiveSilentRoute,
    shows_cover: bool,
    custody: crate::PersistentScanoutCustody,
    cursor: Option<AtomicCursorImage>,
    card: crate::RealAtomicScanoutCard,
}

impl LiveSilentScanout {
    pub(crate) fn new(
        connector: String,
        route: LiveSilentRoute,
        shows_cover: bool,
        custody: crate::PersistentScanoutCustody,
        cursor: Option<AtomicCursorImage>,
        card: crate::RealAtomicScanoutCard,
    ) -> Self {
        Self {
            connector,
            route,
            shows_cover,
            custody,
            cursor,
            card,
        }
    }

    /// Whether a silent monitor can show nothing but a session lock's cover. Both
    /// its last reported picture and the one still out must be covers, because
    /// either may be on the screen. The lock may be an earlier one.
    pub(crate) fn only_covers(
        output: OutputId,
        reported: Option<&sophia_engine::OutputFrameDamageSnapshot>,
        outstanding: Option<&sophia_engine::OutputFrameDamageSnapshot>,
    ) -> bool {
        [reported, outstanding]
            .into_iter()
            .all(|frame| sophia_engine::presented_session_lock(output, &[frame]).is_some())
    }

    /// Whether the monitor can show nothing but a session lock's cover.
    pub(crate) fn shows_cover(&self) -> bool {
        self.shows_cover
    }

    pub fn connector(&self) -> &str {
        &self.connector
    }

    pub(crate) fn route(&self) -> LiveSilentRoute {
        self.route
    }

    /// Whether everything is released. A report that never comes keeps the
    /// part until the session ends.
    pub(crate) fn release_if_reported(&mut self) -> bool {
        if !self.custody.release_reported(&self.card) {
            return false;
        }
        if let Some(cursor) = self.cursor.take() {
            cursor.destroy(&self.card);
        }
        true
    }
}

/// One silent head on a card at most, none on a card that already has a part
/// aside, and only while another monitor works.
pub(super) fn may_set_aside(silent_cards: &[u64], occupied: &[u64], another_works: bool) -> bool {
    let mut cards = occupied.iter().copied().collect::<BTreeSet<_>>();
    another_works && !silent_cards.is_empty() && silent_cards.iter().all(|card| cards.insert(*card))
}

impl LiveProductionNativeScanout {
    pub(super) fn head_is_unreported(&self, index: usize) -> bool {
        let head = &self.heads[index];
        head.submitted_sequence.is_some() || head.scanout_custody.submitted().is_some()
    }

    /// Moves every silent head's buffers out of this owner, or changes nothing.
    pub(crate) fn set_silent_heads_aside(
        &mut self,
        aside: &[LiveSilentScanout],
        outputs: &mut crate::LiveProductionOutputRuntimeSet,
    ) -> Result<Option<Vec<LiveSilentScanout>>, Box<dyn std::error::Error>> {
        if self.output_topology_preparation.is_some()
            || self.any_head_cleanup_pending()
            || self.heads.iter().any(|head| head.cursor_flight.is_some())
        {
            return Ok(None);
        }
        let cards = self
            .groups
            .iter()
            .map(|group| Ok(rustix::fs::fstat(group.session.card())?.st_rdev))
            .collect::<std::io::Result<Vec<_>>>()?;
        let silent = (0..self.heads.len())
            .filter(|index| self.head_is_unreported(*index))
            .collect::<Vec<_>>();
        let silent_cards = silent
            .iter()
            .map(|index| cards[self.heads[*index].group])
            .collect::<Vec<_>>();
        let occupied = aside
            .iter()
            .map(|part| part.route.card_device)
            .collect::<Vec<_>>();
        let another_works = (0..self.heads.len())
            .any(|index| self.heads[index].enabled && !self.head_is_unreported(index));
        if !may_set_aside(&silent_cards, &occupied, another_works) {
            return Ok(None);
        }
        // Everything that can fail comes before the first buffer moves.
        let capabilities = self.output_capabilities()?;
        let mut handles = Vec::with_capacity(silent.len());
        for index in silent {
            let head = &self.heads[index];
            let Some(in_runtime) = outputs
                .scanout_custody_mut(head.output.id)
                .and_then(|runtime| runtime.alone_has_submission(&head.scanout_custody))
            else {
                return Ok(None);
            };
            let connector = capabilities
                .iter()
                .find(|capability| capability.head() == Some(head.head))
                .ok_or("a silent head has no connector")?
                .connector_key()
                .to_owned();
            let card = self.groups[head.group].session.card().try_clone_aside()?;
            let frames = &head.output_frames;
            let shows_cover = LiveSilentScanout::only_covers(
                head.output.id,
                frames.presented(),
                frames.submitted().map(|frame| &frame.snapshot),
            );
            handles.push((index, in_runtime, connector, shows_cover, card));
        }
        let mut parts = Vec::with_capacity(handles.len());
        for (index, in_runtime, connector, shows_cover, card) in handles {
            let head = &mut self.heads[index];
            let custody = if in_runtime {
                outputs
                    .scanout_custody_mut(head.output.id)
                    .expect("this output's runtime was looked up before the first move")
            } else {
                &mut head.scanout_custody
            };
            let custody = std::mem::take(custody);
            head.pending_callback = None;
            head.submitted_at = None;
            head.submitted_sequence = None;
            head.submitted_content = None;
            let (group, selection) = (head.group, head.selection);
            let route = LiveSilentRoute {
                card_device: cards[group],
                selection,
            };
            let cursor = Some(self.groups[group].session.take_cursor_image());
            parts.push(LiveSilentScanout::new(
                connector,
                route,
                shows_cover,
                custody,
                cursor,
                card,
            ));
        }
        Ok(Some(parts))
    }
}
