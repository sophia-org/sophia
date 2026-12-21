//! The owner serializes presentation changes, input, deadlines and withdrawal.
//! Each first press reserves room for its final release in the same mailbox.
use super::*;
use sophia_protocol::InputEventKind::{self, Key, PointerButton, PointerMotion};

const EVENTS: usize = 128;

/// Current committed state, borrowed only for this delivery. Exclude trusted
/// surfaces, grabs directed elsewhere and any action reserved by Session.
pub trait Presented {
    fn keyboard(&self, seat: SeatId) -> Option<Target>;
    fn protected(&self, target: Target, kind: InputEventKind) -> bool;
    /// Translate through the current presentation. Unless captured, Engine's
    /// hit test must resolve to this target at the supplied local point.
    fn pointer(
        &self,
        target: Target,
        request: &RoutedInputRequest,
        captured: bool,
    ) -> Option<Point>;
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Source {
    Desktop,
    Driver(ConnectionId),
    Device(DeviceId),
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Control {
    Key(u32),
    Button(u32),
}

impl Control {
    fn release(self) -> InputEventKind {
        match self {
            Self::Key(keycode) => Key {
                keycode,
                pressed: false,
            },
            Self::Button(button) => PointerButton {
                button,
                pressed: false,
            },
        }
    }
}

#[derive(Clone, Default)]
struct Mailbox {
    events: VecDeque<Transition>,
    holds: BTreeMap<Control, BTreeSet<Source>>,
    pointer: (i32, i32),
}

impl Mailbox {
    fn apply(&mut self, source: Source, request: &RoutedInputRequest) -> Outcome {
        let (x, y) = (
            request.local_position.x as i32,
            request.local_position.y as i32,
        );
        let event = Transition {
            kind: request.kind,
            repeat: false,
            x,
            y,
        };
        let (control, down) = match request.kind {
            Key { keycode, pressed } => (Control::Key(keycode), pressed),
            PointerButton { button, pressed } => (Control::Button(button), pressed),
            PointerMotion | InputEventKind::PointerAxis { .. } => {
                if source != Source::Desktop && request.kind != PointerMotion {
                    return Outcome::Unavailable;
                }
                if self.events.len() + self.holds.len() >= EVENTS {
                    return Outcome::Unavailable;
                }
                self.pointer = (x, y);
                self.events.push_back(event);
                return Outcome::Applied;
            }
            _ => return Outcome::Unavailable,
        };
        if down {
            if let Some(sources) = self.holds.get_mut(&control) {
                if sources.contains(&source) {
                    return Outcome::NotTargetable;
                }
                if sources.len() >= EVENTS {
                    return Outcome::Unavailable;
                }
                sources.insert(source);
                return Outcome::Applied;
            }
            if self.events.len() + self.holds.len() + 2 > EVENTS {
                return Outcome::Unavailable;
            }
            self.holds.insert(control, BTreeSet::from([source]));
        } else {
            let Some(sources) = self.holds.get_mut(&control) else {
                return Outcome::NotTargetable;
            };
            if !sources.remove(&source) {
                return Outcome::NotTargetable;
            }
            if !sources.is_empty() {
                return Outcome::Applied;
            }
            self.holds.remove(&control);
        }
        if matches!(control, Control::Button(_)) {
            self.pointer = (x, y);
        }
        self.events.push_back(event);
        Outcome::Applied
    }

    fn release(&mut self, remove: impl Fn(Source) -> bool) {
        self.holds.retain(|&control, sources| {
            sources.retain(|s| !remove(*s));
            if !sources.is_empty() {
                return true;
            }
            let (x, y) = match control {
                Control::Key(_) => (0, 0),
                Control::Button(_) => self.pointer,
            };
            self.events.push_back(Transition {
                kind: control.release(),
                repeat: false,
                x,
                y,
            });
            false
        });
    }

    fn reserved(&self, kind: InputEventKind) -> bool {
        let Key {
            keycode,
            pressed: true,
        } = kind
        else {
            return false;
        };
        let held = |code| code == keycode || self.holds.contains_key(&Control::Key(code));
        let ctrl = held(29) || held(97);
        let alt = held(56) || held(100);
        // evdev Ctrl-Alt-Backspace and Ctrl-Alt-F1..F12, in any order.
        ctrl && alt && (held(14) || (59..=68).any(held) || held(87) || held(88))
    }
}

/// One aggregate press. The serial distinguishes a later press of the same key.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct HeldKey {
    window: Window,
    serial: u64,
    source: ConnectionId,
    pub keycode: u32,
    pub seat: SeatId,
    pub device: DeviceId,
    pub surface: SurfaceId,
    pub time_msec: u64,
}

#[derive(Default)]
pub(super) struct Delivery {
    boxes: BTreeMap<Window, Mailbox>,
    repeated: Option<HeldKey>,
}

impl Delivery {
    pub(super) fn cleanup_pending(&self, window: Window) -> bool {
        self.boxes
            .get(&window)
            .is_some_and(|m| !m.events.is_empty())
    }

    pub(super) fn release_driver(&mut self, id: ConnectionId) {
        self.repeated.take_if(|key| key.source == id);
        for mailbox in self.boxes.values_mut() {
            mailbox.release(|s| s == Source::Driver(id));
        }
    }

    pub(super) fn release_all(&mut self) {
        self.repeated = None;
        for mailbox in self.boxes.values_mut() {
            mailbox.release(|_| true);
        }
    }

    pub(super) fn retire(&mut self, window: Window) {
        self.repeated.take_if(|key| key.window == window);
        self.boxes.remove(&window);
    }

    fn captured(&self, source: Source) -> Option<Window> {
        self.boxes.iter().find_map(|(&window, mailbox)| {
            mailbox
                .holds
                .iter()
                .any(|(control, sources)| {
                    matches!(control, Control::Button(_)) && sources.contains(&source)
                })
                .then_some(window)
        })
    }
}

struct NativeDelivery<'a> {
    window: Window,
    target: Target,
    enqueue: &'a mut dyn FnMut(Transition) -> io::Result<()>,
}

impl Files {
    pub(super) fn drain_releases(&mut self) {
        let time = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        for (window, output) in &mut self.outputs {
            let Some(mailbox) = self.delivery.boxes.get_mut(window) else {
                continue;
            };
            while let Some(event) = mailbox.events.front() {
                if !output.release(event.kind, time) {
                    break;
                }
                mailbox.events.pop_front();
            }
        }
    }

    fn commit(
        &mut self,
        p: &mut Pending,
        scene: &impl Presented,
        native: Option<NativeDelivery<'_>>,
    ) -> Option<Outcome> {
        let peer = &self.peers[&p.connection];
        if !peer.live() {
            return Some(Outcome::GrantEnded);
        }
        if !self.active || p.epoch != self.epoch {
            return Some(Outcome::EpochChanged);
        }
        if Instant::now() >= p.deadline {
            return Some(Outcome::Expired);
        }
        let Some(&target) = self.windows.get(&p.window) else {
            return Some(Outcome::TargetRetired);
        };
        if self.native.contains(&p.window) != native.is_some() {
            return Some(Outcome::NotTargetable);
        }
        if let Some(app) = &native
            && (app.window != p.window || app.target != target || peer.only != Some(p.window))
        {
            return Some(Outcome::NotTargetable);
        }
        let r = &mut p.route.request;
        if target.surface != r.target_surface
            || target.application.namespace.id != peer.grant.namespace
        {
            return Some(Outcome::TargetRetired);
        }
        let source = Source::Driver(p.connection);
        if scene.protected(target, r.kind) {
            return Some(Outcome::Protected);
        }
        match r.kind {
            Key { .. } if scene.keyboard(r.seat) != Some(target) => {
                return Some(Outcome::NotTargetable);
            }
            Key { .. } => {}
            PointerMotion | PointerButton { .. } => {
                let drag = self.delivery.captured(source);
                if drag.is_some_and(|w| w != p.window) {
                    return Some(Outcome::NotTargetable);
                }
                let captured =
                    drag.is_some() && !matches!(r.kind, PointerButton { pressed: true, .. });
                let Some(point) = scene.pointer(target, r, captured) else {
                    return Some(Outcome::NotTargetable);
                };
                if !point.x.is_finite() || !point.y.is_finite() {
                    return Some(Outcome::NotTargetable);
                }
                r.global_position = point;
            }
            _ => return Some(Outcome::Unavailable),
        }
        let mailbox = self.delivery.boxes.entry(p.window).or_default();
        if mailbox.reserved(r.kind) {
            return Some(Outcome::Protected);
        }
        // Scene resolution can take time. The timer need not have run, and
        // the owner may have ended the grant. Apply under its fence.
        let applied = peer.fenced(|| {
            if !peer.connected() {
                return Some(Outcome::GrantEnded);
            }
            let now = Instant::now();
            if now >= peer.deadline {
                return Some(Outcome::GrantEnded);
            }
            if now >= p.deadline {
                return Some(Outcome::Expired);
            }
            let output = self.outputs.get_mut(&p.window);
            if output.is_none() && native.is_none() {
                return Some(mailbox.apply(source, r));
            }
            // A queued release or physical event belongs to the old source.
            if native.is_some() && !mailbox.events.is_empty() {
                return None;
            }
            // Stage only the isolated hold ledger until the writer accepts.
            // A busy or refused writer must leave no press or capture behind.
            let mut staged = mailbox.clone();
            let outcome = staged.apply(source, r);
            if outcome != Outcome::Applied {
                return Some(outcome);
            }
            let outcome = if let Some(app) = native {
                // A second holder changes the ledger without another edge.
                match staged.events.front().map(|&event| (app.enqueue)(event)) {
                    None | Some(Ok(())) => Outcome::Applied,
                    Some(Err(e)) if e.kind() == io::ErrorKind::WouldBlock => return None,
                    Some(Err(_)) => Outcome::Unavailable,
                }
            } else if let Some(output) = output.filter(|_| staged.events.len() == 1) {
                output.commit(r.global_position)?
            } else {
                Outcome::Unavailable
            };
            if outcome == Outcome::Applied {
                staged.events.clear();
                *mailbox = staged;
            }
            Some(outcome)
        });
        let result = applied.unwrap_or(Some(Outcome::GrantEnded))?;
        if result == Outcome::Applied
            && !self.outputs.contains_key(&p.window)
            && let Key { keycode, pressed } = r.kind
        {
            self.delivery.repeated = (pressed && mailbox.holds[&Control::Key(keycode)].len() == 1)
                .then_some(HeldKey {
                    window: p.window,
                    serial: r.serial,
                    source: p.connection,
                    keycode,
                    seat: r.seat,
                    device: r.device,
                    surface: r.target_surface,
                    time_msec: r.time_msec,
                });
        }
        Some(result)
    }
}

impl DriverService {
    /// Notify on every focus replacement, even when no driver writes.
    pub fn focus_lost(&mut self, window: Window) {
        let f = self.0.export_mut();
        f.delivery.repeated.take_if(|key| key.window == window);
        while let Some(i) = f.pending.iter().position(|p| p.window == window) {
            let p = f.pending.remove(i).unwrap();
            f.finish(p, Outcome::NotTargetable);
        }
        if let Some(mailbox) = f.delivery.boxes.get_mut(&window) {
            mailbox.release(|s| matches!(s, Source::Driver(_)));
        }
        f.drain_releases();
    }

    /// Commit one queued record. Never retarget a stale request.
    pub fn commit_next(&mut self, scene: &impl Presented) -> Option<Outcome> {
        self.commit_front(scene, None)
    }

    /// Commit directly to the original native frontend's bounded event cell.
    /// The owner resolves the current client and surface before each call.
    /// Enqueue must never block or retain a refused event. WouldBlock retries
    /// the whole decision. Drain owed releases separately with next_event.
    pub(crate) fn commit_native(
        &mut self,
        scene: &impl Presented,
        window: Window,
        target: Target,
        mut enqueue: impl FnMut(Transition) -> io::Result<()>,
    ) -> Option<Outcome> {
        self.commit_front(
            scene,
            Some(NativeDelivery {
                window,
                target,
                enqueue: &mut enqueue,
            }),
        )
    }

    fn commit_front(
        &mut self,
        scene: &impl Presented,
        native: Option<NativeDelivery<'_>>,
    ) -> Option<Outcome> {
        let f = self.0.export_mut();
        let mut request = f.pending.pop_front()?;
        let connection = request.connection;
        let window = request.window;
        let Some(outcome) = f.commit(&mut request, scene, native) else {
            f.pending.push_front(request);
            return None;
        };
        f.finish(request, outcome);
        if outcome == Outcome::GrantEnded {
            f.revoke(connection);
        }
        f.advance(Instant::now());
        if outcome == Outcome::TargetRetired {
            self.retire(window);
        }
        Some(outcome)
    }

    /// Already resolved seat input from the trusted frontend shares only the
    /// target's delivered state. Drivers never enter physical shortcut policy.
    pub fn physical(&mut self, window: Window, route: &AuthorityRoutedInput) -> Outcome {
        let f = self.0.export_mut();
        let r = &route.request;
        if !f.active
            || f.outputs.contains_key(&window)
            || route.origin != AuthorityRoutedInputOrigin::Physical
            || route.mode != AuthorityRoutedInputMode::Deliver
            || !r.device.is_valid()
            || r.device == f.device
            || r.seat != f.seat
            || f.windows
                .get(&window)
                .is_none_or(|t| t.surface != r.target_surface)
        {
            return Outcome::NotTargetable;
        }
        if matches!(r.kind, Key { .. }) {
            f.delivery.repeated = None;
        }
        f.delivery
            .boxes
            .entry(window)
            .or_default()
            .apply(Source::Device(r.device), r)
    }

    pub fn device_removed(&mut self, device: DeviceId) {
        for mailbox in self.0.export_mut().delivery.boxes.values_mut() {
            mailbox.release(|source| source == Source::Device(device));
        }
    }

    pub fn held_key(&self) -> Option<HeldKey> {
        self.0.export().delivery.repeated
    }

    /// Called only by the seat's repeat clock. Never retarget a pulse.
    pub fn repeat(&mut self, key: HeldKey, scene: &impl Presented) -> bool {
        let f = self.0.export_mut();
        if f.delivery.repeated != Some(key) {
            return false;
        }
        let kind = Key {
            keycode: key.keycode,
            pressed: true,
        };
        let target = f.windows[&key.window];
        if scene.keyboard(f.seat) != Some(target) || scene.protected(target, kind) {
            self.focus_lost(key.window);
            return false;
        }
        let peer = &f.peers[&key.source];
        let mailbox = f.delivery.boxes.get_mut(&key.window).unwrap();
        // None: the grant ended, possibly while the scene was consulted.
        let delivered = peer.fenced(|| {
            if !peer.connected() || !peer.current() {
                return None;
            }
            if mailbox.events.len() + mailbox.holds.len() >= EVENTS || mailbox.reserved(kind) {
                return Some(false);
            }
            mailbox.events.push_back(Transition {
                kind,
                repeat: true,
                x: 0,
                y: 0,
            });
            Some(true)
        });
        match delivered.flatten() {
            None => f.revoke(key.source),
            Some(false) => f.delivery.repeated = None,
            Some(true) => return true,
        }
        false
    }

    /// The frontend consumes only an application event. No driver identity,
    /// synthetic bit, global position or device crosses this boundary.
    pub fn next_event(&mut self, window: Window) -> Option<Transition> {
        if self.0.export().outputs.contains_key(&window) {
            return None;
        }
        self.0
            .export_mut()
            .delivery
            .boxes
            .get_mut(&window)?
            .events
            .pop_front()
    }
}

/// Reserved releases use the same accounting as the window driver. One
/// isolated operator can hold controls in only one application at a time.
#[derive(Default)]
pub struct DesktopMailbox {
    target: Option<Target>,
    queue: Mailbox,
    outputs: Vec<(Target, Box<dyn WindowOutput>)>,
    pending: Option<(Target, u64, Point, InputEventKind)>,
}

impl DesktopMailbox {
    /// Install the complete immutable destination list before the first turn.
    pub fn bind(&mut self, outputs: Vec<(Target, Box<dyn WindowOutput>)>) -> Result<(), Errno> {
        if self.target.is_some()
            || !self.outputs.is_empty()
            || !(1..=WINDOWS).contains(&outputs.len())
            || outputs.iter().enumerate().any(|(i, (t, _))| {
                !t.application.is_valid()
                    || t.application.namespace.profile
                        != sophia_protocol::NamespaceProfile::Confined
                    || !t.surface.is_valid()
                    || outputs[..i].iter().any(|(p, _)| p.surface == t.surface)
            })
        {
            return Err(Errno::EINVAL);
        }
        self.outputs = outputs;
        Ok(())
    }

    pub fn captured(&self) -> Option<Target> {
        self.target.filter(|_| {
            self.queue
                .holds
                .keys()
                .any(|k| matches!(k, Control::Button(_)))
        })
    }

    pub fn deliver(
        &mut self,
        target: Target,
        event: AuthorityRoutedInput,
        deadline: Instant,
    ) -> Option<Outcome> {
        let r = &event.request;
        if event.origin != AuthorityRoutedInputOrigin::Synthetic
            || event.mode != AuthorityRoutedInputMode::Deliver
            || r.target_surface != target.surface
            || !target.application.is_valid()
            || !target.surface.is_valid()
            || target.application.namespace.profile != sophia_protocol::NamespaceProfile::Confined
        {
            return Some(Outcome::NotTargetable);
        }
        if !self.queue.events.is_empty() {
            return Some(Outcome::Unavailable);
        }
        if !self.queue.holds.is_empty() && self.target != Some(target) {
            return Some(Outcome::NotTargetable);
        }
        if self.queue.reserved(r.kind) {
            return Some(Outcome::Protected);
        }
        let mut next = self.queue.clone();
        let result = next.apply(Source::Desktop, r);
        if result != Outcome::Applied {
            return Some(result);
        }
        if !self.outputs.is_empty() {
            let Some((_, out)) = self.outputs.iter_mut().find(|(t, _)| *t == target) else {
                return Some(Outcome::TargetRetired);
            };
            let bound = (target, r.serial, r.local_position, r.kind);
            if let Some(prior) = self.pending {
                if prior != bound {
                    return Some(Outcome::EpochChanged);
                }
            } else {
                match out.submit(event, deadline) {
                    Ok(()) => self.pending = Some(bound),
                    Err(Errno::EAGAIN) => return Some(Outcome::Unavailable),
                    Err(Errno::ESTALE) => return Some(Outcome::TargetRetired),
                    Err(_) => return Some(Outcome::Protected),
                }
                // The route has to return through the owner's ingress first.
                return None;
            }
            let result = out.commit(r.global_position)?;
            if result != Outcome::Applied {
                return Some(result);
            }
            next.events.clear();
        }
        self.target = Some(target);
        self.queue = next;
        Some(Outcome::Applied)
    }

    pub fn drag_motion_pending(&self) -> bool {
        self.captured().is_some()
            && matches!(self.pending, Some((.., InputEventKind::PointerMotion)))
    }

    pub fn finish(&mut self) {
        if let Some((target, ..)) = self.pending.take()
            && let Some((_, out)) = self.outputs.iter_mut().find(|(t, _)| *t == target)
        {
            out.finish();
        }
    }

    pub fn take(&mut self) -> Option<(Target, Transition)> {
        if !self.outputs.is_empty() {
            return None;
        }
        Some((self.target?, self.queue.events.pop_front()?))
    }

    pub fn release(&mut self, time_msec: u64) -> bool {
        self.finish();
        self.queue.release(|_| true);
        if let Some((_, out)) = self
            .outputs
            .iter_mut()
            .find(|(t, _)| Some(*t) == self.target)
        {
            while let Some(event) = self.queue.events.front() {
                if !out.release(event.kind, time_msec) {
                    return false;
                }
                self.queue.events.pop_front();
            }
        }
        true
    }
}
