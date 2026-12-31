mod hover;
mod route;
mod wheel;

use super::{
    ContentDragValue, ContentPointerCause, ContentPointerEvent, ContentPointerInput,
    ContentPressOutcome, content_target_continues,
};
use hover::{Dismissal, Hover};
pub use route::*;
use wheel::Wheel;

use std::collections::{BTreeMap, BTreeSet};

use sophia_protocol::{
    ContentAllocationId, ContentGrant, ContentLogicalRect, ContentOutputId, ContentPixelRect,
    DeviceId, InputEventKind, Point, SeatId,
};

pub const MAX_CONTENT_CAPTURE_SEATS: usize = 16;
pub const MAX_CONTENT_SUPPRESSED_BUTTONS_PER_SEAT: usize = 32;
const MAX_TRACKED_BUTTON_CODE: u32 = 0x2ff;
const BUTTON_WORDS: usize = (MAX_TRACKED_BUTTON_CODE as usize + 64) / 64;
const BUTTON_CODES: usize = MAX_TRACKED_BUTTON_CODE as usize + 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PresentedContentTarget {
    pub pointer: super::ContentPointerPolicy,
    pub continuity: Option<super::ContentTargetContinuity>,
    pub scale_generation: u64,
    pub grant: ContentGrant,
    pub output: ContentOutputId,
    pub candidate_generation: u64,
    pub presentation_epoch: u64,
    pub interaction_generation: u64,
    pub allocation: ContentAllocationId,
    pub allocation_logical: ContentLogicalRect,
    pub allocation_pixel: ContentPixelRect,
    pub target_id: u64,
    pub target_generation: u64,
    pub action_id: u64,
    pub bounds_px: ContentPixelRect,
}

/// Whose popouts were first shown since Session last asked. A press belongs to
/// one component, so popouts of several owners end every press.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OpenedPopouts {
    #[default]
    None,
    Of(ContentGrant),
    OfSeveral,
}

impl OpenedPopouts {
    pub fn add(&mut self, owner: ContentGrant) {
        *self = match *self {
            Self::None => Self::Of(owner),
            Self::Of(first) if first == owner => Self::Of(owner),
            _ => Self::OfSeveral,
        };
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PresentedContentTransform {
    /// Committed root-space logical viewport; never a client-provided origin.
    pub viewport: sophia_protocol::Rect,
    pub layout_generation: u64,
}

impl PresentedContentTransform {
    fn local(&self, point: Point) -> Option<Point> {
        let r = self.viewport;
        (point.x.is_finite()
            && point.y.is_finite()
            && self.layout_generation != 0
            && point.x >= f64::from(r.x)
            && point.y >= f64::from(r.y)
            && point.x < f64::from(r.x) + f64::from(r.width)
            && point.y < f64::from(r.y) + f64::from(r.height))
        .then_some(Point {
            x: point.x - f64::from(r.x),
            y: point.y - f64::from(r.y),
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PresentedContentPopout {
    pub allocation: ContentAllocationId,
    pub parent: ContentAllocationId,
    pub surface_index: u16,
}

/// An outside press names presented authority, never client coordinates.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PresentedContentDismissal {
    pub grant: ContentGrant,
    pub output: ContentOutputId,
    pub candidate_generation: u64,
    pub presentation_epoch: u64,
    pub interaction_generation: u64,
    pub allocation: ContentAllocationId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PresentedContentBinding {
    pub grant: ContentGrant,
    pub output: ContentOutputId,
    pub candidate_generation: u64,
    pub presentation_epoch: u64,
    pub interaction_generation: u64,
    pub transform: PresentedContentTransform,
    /// False means retained shell pixels without current input authority, not
    /// empty content. Such a projection consumes new presses until replaced.
    pub authority_current: bool,
    pub targets: Vec<PresentedContentTarget>,
    pub popouts: Vec<PresentedContentPopout>,
    pub allocations: Vec<(ContentAllocationId, ContentLogicalRect, ContentPixelRect)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ContentCapture {
    device: DeviceId,
    button: u32,
    target: PresentedContentTarget,
    transform: PresentedContentTransform,
    invalidated: Option<ContentPointerCause>,
    drag: Option<ContentDragValue>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct QuarantinedDevice {
    pressed: [u64; BUTTON_WORDS],
    clears_only_on_removal: bool,
}

impl Default for QuarantinedDevice {
    fn default() -> Self {
        Self {
            pressed: [0; BUTTON_WORDS],
            clears_only_on_removal: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GlobalQuarantine {
    pressed: [u8; BUTTON_CODES],
    clears_only_on_reset: bool,
}

impl Default for GlobalQuarantine {
    fn default() -> Self {
        Self {
            pressed: [0; BUTTON_CODES],
            clears_only_on_reset: false,
        }
    }
}

/// A seat can have an initial position before its first packet. After a
/// device leaves, its last position is unusable until fresh input arrives.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PointerSource {
    Device(DeviceId),
    Departed,
    Quarantined,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContentCaptureState {
    captures: BTreeMap<SeatId, ContentCapture>,
    wheels: BTreeMap<SeatId, Wheel>,
    hovered: BTreeMap<SeatId, Hover>,
    pointer_sources: BTreeMap<SeatId, PointerSource>,
    dismissals: BTreeMap<SeatId, Dismissal>,
    suppressed: BTreeSet<(SeatId, DeviceId, u32)>,
    quarantined: BTreeMap<DeviceId, QuarantinedDevice>,
    global_quarantine: Option<GlobalQuarantine>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ContentPointerDisposition {
    Pass,
    Consumed,
    Captured,
    Cancelled,
    Activated(PresentedContentTarget),
    OutsideDismiss(PresentedContentDismissal),
}

impl ContentCaptureState {
    /// Input saturation blocks this device, independently of any press
    /// captured by another device on the same seat.
    pub fn quarantines_motion(&self, device: DeviceId) -> bool {
        self.global_quarantine.is_some() || self.quarantined.contains_key(&device)
    }

    /// Whether pointer motion from this seat and device belongs to content
    /// before any application: a capture in progress, or a quarantine. The
    /// same quarantine test the router applies to the motion itself.
    pub fn holds_motion(&self, seat: SeatId, device: DeviceId) -> bool {
        self.captures.contains_key(&seat) || self.quarantines_motion(device)
    }

    /// The target of the outstanding press, even when its continuity has
    /// been revoked and the reducer still owes its end.
    pub fn captured_content_target(&self, seat: SeatId) -> Option<&PresentedContentTarget> {
        self.captures.get(&seat).map(|capture| &capture.target)
    }

    /// Whether content must see this release even while focus is changing.
    /// Global quarantine retains a count per button across devices.
    pub fn owes_content_release(&self, seat: SeatId, device: DeviceId, button: u32) -> bool {
        if self
            .captures
            .get(&seat)
            .is_some_and(|c| c.device == device && c.button == button)
            || self.suppressed.contains(&(seat, device, button))
        {
            return true;
        }
        let code = button as usize;
        if let Some(global) = &self.global_quarantine {
            return global
                .pressed
                .get(code)
                .map_or(global.clears_only_on_reset, |count| *count != 0);
        }
        self.quarantined.get(&device).is_some_and(|state| {
            if button > MAX_TRACKED_BUTTON_CODE {
                return state.clears_only_on_removal;
            }
            state.pressed[code / 64] & (1_u64 << (code % 64)) != 0
        })
    }

    /// After cancelling content on takeover, consume input until the visible
    /// launcher gains focus. A new press still owes its release if the cover
    /// goes away first. No hit testing or feedback happens here.
    pub fn consume_covered_pointer(
        &mut self,
        seat: SeatId,
        device: DeviceId,
        kind: InputEventKind,
    ) {
        let blocked = self.quarantines_motion(device);
        let taken = self.route_existing_sequence(seat, device, kind);
        if blocked {
            self.quarantine_position(seat);
        } else if taken.is_none()
            && let InputEventKind::PointerButton {
                button,
                pressed: true,
            } = kind
        {
            self.remember_suppressed(seat, device, button);
        }
    }

    /// Record placed motion even when another route consumes it. This
    /// neither resolves a target nor produces feedback under a cover.
    pub fn observe_pointer_motion(&mut self, seat: SeatId, device: DeviceId) {
        // Placement has already moved the cursor. Keeping the previous
        // device here would let a refresh use the new point on its behalf.
        if self.quarantines_motion(device) {
            self.quarantine_position(seat);
        } else {
            self.record_source(seat, PointerSource::Device(device));
        }
    }

    fn record_source(&mut self, seat: SeatId, source: PointerSource) {
        if self.pointer_sources.len() < MAX_CONTENT_CAPTURE_SEATS
            || self.pointer_sources.contains_key(&seat)
        {
            self.pointer_sources.insert(seat, source);
        }
    }

    fn quarantine_position(&mut self, seat: SeatId) {
        self.record_source(seat, PointerSource::Quarantined);
        if let Some(hover) = self.hovered.get_mut(&seat) {
            hover.invalidated = Some(ContentPointerCause::Interrupted);
        }
        if let Some(wheel) = self.wheels.get_mut(&seat) {
            wheel.invalidated = true;
        }
    }

    pub fn revoke_targets(&mut self) {
        for hover in self.hovered.values_mut() {
            hover.invalidated = Some(ContentPointerCause::Interrupted);
        }
        for wheel in self.wheels.values_mut() {
            wheel.invalidated = true;
        }
        for capture in self.captures.values_mut() {
            capture.invalidated = Some(ContentPointerCause::Interrupted);
        }
    }

    /// Ends every press held in a component other than the popout's owner,
    /// even if the popout is gone again before the next event.
    pub fn popouts_opened(&mut self, opened: OpenedPopouts) {
        if opened == OpenedPopouts::None {
            return;
        }
        for wheel in self.wheels.values_mut() {
            wheel.invalidated = true;
        }
        for (seat, hover) in &mut self.hovered {
            if !self.captures.get(seat).is_some_and(|capture| {
                opened == OpenedPopouts::Of(capture.target.grant)
                    && content_target_continues(&capture.target, &hover.target)
            }) {
                hover
                    .invalidated
                    .get_or_insert(ContentPointerCause::Transient);
            }
        }
        for capture in self.captures.values_mut() {
            let kept = match opened {
                OpenedPopouts::None => true,
                OpenedPopouts::Of(owner) => capture.target.grant == owner,
                OpenedPopouts::OfSeveral => false,
            };
            if !kept {
                capture
                    .invalidated
                    .get_or_insert(ContentPointerCause::Transient);
            }
        }
    }

    pub fn remove_device(&mut self, device: DeviceId) {
        // Covered routes come here directly after cancelling feedback.
        for (seat, source) in &mut self.pointer_sources {
            if *source == PointerSource::Device(device) {
                *source = PointerSource::Departed;
                self.hovered.remove(seat);
            }
        }
        self.captures.retain(|_, capture| capture.device != device);
        self.suppressed
            .retain(|(_, suppressed_device, _)| *suppressed_device != device);
        self.quarantined.remove(&device);
        // Losing this device settles its buttons. A dismissed popout may
        // still be visible and must stay inert until it is withdrawn.
        self.wheels.retain(|_, wheel| wheel.remove_device(device));
    }

    pub fn reset(&mut self) {
        self.captures.clear();
        self.wheels.clear();
        self.hovered.clear();
        self.pointer_sources.clear();
        self.dismissals.clear();
        self.suppressed.clear();
        self.quarantined.clear();
        self.global_quarantine = None;
    }

    fn remember_suppressed(&mut self, seat: SeatId, device: DeviceId, button: u32) {
        let seat_count = self
            .suppressed
            .iter()
            .filter(|(candidate, _, _)| *candidate == seat)
            .count();
        if seat_count >= MAX_CONTENT_SUPPRESSED_BUTTONS_PER_SEAT {
            self.quarantine(device, button, true);
            self.quarantine_position(seat);
            return;
        }
        self.suppressed.insert((seat, device, button));
    }

    fn quarantine(&mut self, device: DeviceId, button: u32, pressed: bool) {
        if self.quarantined.len() >= MAX_CONTENT_CAPTURE_SEATS
            && !self.quarantined.contains_key(&device)
        {
            self.enter_global_quarantine(button, pressed);
            return;
        }
        let state = self.quarantined.entry(device).or_default();
        if button > MAX_TRACKED_BUTTON_CODE {
            state.clears_only_on_removal = true;
            return;
        }
        let index = button as usize / 64;
        let mask = 1_u64 << (button % 64);
        if pressed {
            state.pressed[index] |= mask;
        } else {
            state.pressed[index] &= !mask;
        }
        if !state.clears_only_on_removal && state.pressed.iter().all(|word| *word == 0) {
            self.quarantined.remove(&device);
        }
    }

    fn enter_global_quarantine(&mut self, button: u32, pressed: bool) {
        let mut global = GlobalQuarantine::default();
        for capture in self.captures.values() {
            global_button(&mut global, capture.button, true);
        }
        for (_, _, suppressed) in &self.suppressed {
            global_button(&mut global, *suppressed, true);
        }
        for quarantined in self.quarantined.values() {
            global.clears_only_on_reset |= quarantined.clears_only_on_removal;
            for (word_index, word) in quarantined.pressed.iter().enumerate() {
                for bit in 0..64 {
                    if word & (1_u64 << bit) != 0 {
                        let code = word_index * 64 + bit;
                        if code < BUTTON_CODES {
                            global.pressed[code] = global.pressed[code].saturating_add(1);
                        }
                    }
                }
            }
        }
        global_button(&mut global, button, pressed);
        self.global_quarantine = Some(global);
        self.revoke_targets();
        for source in self.pointer_sources.values_mut() {
            *source = PointerSource::Quarantined;
        }
    }

    fn route_existing_sequence(
        &mut self,
        seat: SeatId,
        device: DeviceId,
        kind: InputEventKind,
    ) -> Option<ContentPointerDisposition> {
        let InputEventKind::PointerButton { button, pressed } = kind else {
            return self
                .quarantines_motion(device)
                .then_some(ContentPointerDisposition::Consumed);
        };
        // Entries recorded before overflow still owe their exact releases.
        let key = (seat, device, button);
        let suppressed = if pressed {
            self.suppressed.contains(&key)
        } else {
            self.suppressed.remove(&key)
        };
        if let Some(global) = &mut self.global_quarantine {
            global_button(global, button, pressed);
            if !global.clears_only_on_reset && global.pressed.iter().all(|count| *count == 0) {
                self.global_quarantine = None;
            }
            // This release can also settle a bit recorded before the
            // quarantine grew to cover all devices.
            if !pressed && self.quarantined.contains_key(&device) {
                self.quarantine(device, button, false);
            }
            return Some(ContentPointerDisposition::Consumed);
        }
        if self.quarantined.contains_key(&device) {
            self.quarantine(device, button, pressed);
            return Some(ContentPointerDisposition::Consumed);
        }
        suppressed.then_some(ContentPointerDisposition::Consumed)
    }
}

fn global_button(global: &mut GlobalQuarantine, button: u32, pressed: bool) {
    let Ok(index) = usize::try_from(button) else {
        global.clears_only_on_reset = true;
        return;
    };
    let Some(count) = global.pressed.get_mut(index) else {
        global.clears_only_on_reset = true;
        return;
    };
    if pressed {
        *count = count.saturating_add(1);
    } else {
        *count = count.saturating_sub(1);
    }
}

/// Select from the trusted back-to-front presented stack. Geometry is already
/// output-local; only the captured committed transform translates the pointer.
/// Stale pixels conservatively occlude the selected output: their retained
/// transform may no longer describe its current location. An empty target list is not permission to click through.
pub fn content_binding_at_point(
    bindings: &[PresentedContentBinding],
    position: Option<Point>,
) -> Option<&PresentedContentBinding> {
    let position = position?;
    bindings.iter().rev().find(|binding| {
        !binding.authority_current
            || (!binding.popouts.is_empty() && binding.transform.local(position).is_some())
            || covers(binding, position)
    })
}

fn covers(binding: &PresentedContentBinding, position: Point) -> bool {
    binding.transform.local(position).is_some_and(|local| {
        binding
            .allocations
            .iter()
            .any(|(_, rect, _)| logical_contains(*rect, local))
            || binding
                .targets
                .iter()
                .any(|target| target_contains(target, local))
    })
}

fn logical_contains(rect: ContentLogicalRect, point: Point) -> bool {
    point.x >= f64::from(rect.x)
        && point.y >= f64::from(rect.y)
        && point.x < f64::from(rect.x) + f64::from(rect.width)
        && point.y < f64::from(rect.y) + f64::from(rect.height)
}

fn target_contains(target: &PresentedContentTarget, point: Point) -> bool {
    let logical = target.allocation_logical;
    let physical = target.allocation_pixel;
    if !logical_contains(logical, point) || logical.width == 0 || logical.height == 0 {
        return false;
    }
    let x = ((point.x - f64::from(logical.x)) * f64::from(physical.width)
        / f64::from(logical.width))
    .floor();
    let y = ((point.y - f64::from(logical.y)) * f64::from(physical.height)
        / f64::from(logical.height))
    .floor();
    let bounds = target.bounds_px;
    x >= f64::from(bounds.x)
        && y >= f64::from(bounds.y)
        && x < f64::from(bounds.x) + f64::from(bounds.width)
        && y < f64::from(bounds.y) + f64::from(bounds.height)
}
