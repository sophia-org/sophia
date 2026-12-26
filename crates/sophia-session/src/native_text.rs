//! Opt-in native text focus. The owner supplies a fresh scene before any
//! dispatch. Ordinary shell grants and application attaches never enter here.
use crate::session_keyboard::{
    SESSION_CLIENT_PRESSED_KEY_CAPACITY, SessionClientKeyState, SessionClientPressedKey,
};
use sophia_9p_authority::text::{Edit, Stroke, TextService, Transition};
pub use sophia_9p_authority::text::{End, Participant};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_engine::{
    FocusedInputRoute, InputFocusState, KeyRepeatConfig, KeyRepeatState, KeyRepeatTarget,
    MappedTextKey, PresentedKeyboardScope, TextKeyboard,
};
use sophia_protocol::{
    AuthorityClientSurfaceRoutes, AuthorityRoutedInputOrigin, ClientAdmissionContext,
    CommittedSurfaceState, DeviceId, InputEventKind, InputEventPacket, OutputId, SeatId, SurfaceId,
};
use std::collections::BTreeSet;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

/// Only Session assembles these observations. An absent output, a new
/// security interval, a modal cover or a disappeared route ends the lease.
pub struct TextScene<'a> {
    pub routes: &'a AuthorityClientSurfaceRoutes,
    pub focused: &'a InputFocusState,
    pub committed: &'a [CommittedSurfaceState],
    pub presented: Option<&'a LivePresentedInputProjection>,
    pub output_generation: u64,
    /// None during lock, seat loss or shutdown.
    pub security_epoch: Option<u64>,
    pub method: Option<ClientAdmissionContext>,
}

struct Binding {
    editor: ClientAdmissionContext,
    method: Option<ClientAdmissionContext>,
    surface: SurfaceId,
    output: OutputId,
    generation: u64,
    epoch: u64,
    security: u64,
}

impl Binding {
    fn check(&self, seat: SeatId, scene: &TextScene<'_>) -> Result<(), End> {
        let head = scene.presented.ok_or(End::OutputLost)?;
        if !head.output.is_valid()
            || head.output != self.output
            || scene.output_generation != self.generation
            || self.generation == 0
        {
            return Err(End::OutputLost);
        }
        if scene.security_epoch != Some(self.security)
            || self.security == 0
            || (self.method.is_some() && self.method != scene.method)
            || head.presented_keyboard != PresentedKeyboardScope::None
            || scene.routes.admission_for_surface(self.surface) != Some(self.editor)
        {
            return Err(End::Revoked);
        }
        if scene.focused.focused_surface(seat) != Some(self.surface)
            || !head.frame_completed
            || head.epoch == 0
            || head.epoch != self.epoch
            || !scene.committed.iter().any(|c| c.surface == self.surface)
            || !head.layers.iter().any(|l| {
                l.surface == self.surface
                    && l.namespace == Some(self.editor.namespace.id)
                    && l.output.is_none_or(|output| output == self.output)
                    && l.opacity > 0.0
            })
        {
            return Err(End::Replaced);
        }
        Ok(())
    }
}

/// One seat retains unmatched presses across grant and surface replacement.
pub struct NativeTextSeat {
    seat: SeatId,
    keyboard: TextKeyboard,
    repeat: KeyRepeatState,
    repeated: Option<MappedTextKey>,
    keys: SessionClientKeyState,
    suppressed: BTreeSet<(DeviceId, u32)>,
    binding: Option<Binding>,
    service: Option<TextService>,
}

impl NativeTextSeat {
    pub fn new(seat: SeatId, keyboard: TextKeyboard, config: KeyRepeatConfig) -> Self {
        Self {
            seat,
            keyboard,
            repeat: KeyRepeatState::new(config),
            repeated: None,
            keys: SessionClientKeyState::default(),
            suppressed: BTreeSet::new(),
            binding: None,
            service: None,
        }
    }

    /// Both endpoints must already have been authenticated and assigned by Session.
    pub fn present(
        &mut self,
        scene: &TextScene<'_>,
        editor: Participant,
        physical_keys: bool,
        method: Option<Participant>,
        now: u64,
    ) -> io::Result<()> {
        self.check(scene);
        let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
        let head = scene.presented.ok_or_else(denied)?;
        let surface = scene
            .focused
            .focused_surface(self.seat)
            .ok_or_else(denied)?;
        let binding = Binding {
            editor: editor.admission,
            method: method.as_ref().map(|p| p.admission),
            surface,
            output: head.output,
            generation: scene.output_generation,
            epoch: head.epoch,
            security: scene.security_epoch.ok_or_else(denied)?,
        };
        binding.check(self.seat, scene).map_err(|_| denied())?;
        // Seats may serve the same editor at once. Their receipts must be distinct.
        static NEXT_LEASE: AtomicU64 = AtomicU64::new(1);
        let serial = NEXT_LEASE
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| denied())?;
        let service = TextService::start(serial, editor, physical_keys, method, now)?;
        self.retire(End::Replaced);
        self.binding = Some(binding);
        self.service = Some(service);
        Ok(())
    }

    pub fn ended(&self) -> Option<End> {
        self.service.as_ref()?.ended()
    }

    pub fn receipt_deadline(&self) -> Option<u64> {
        self.service.as_ref()?.deadline()
    }

    fn check(&mut self, scene: &TextScene<'_>) {
        if let Some(binding) = &self.binding
            && let Err(reason) = binding.check(self.seat, scene)
        {
            self.retire(reason);
        }
    }

    pub fn retire(&mut self, reason: End) {
        let Some(binding) = self.binding.take() else {
            return;
        };
        if let Some(wire) = &mut self.service {
            wire.end(reason);
        }
        self.stop_repeat();
        self.keyboard.reset_pressed();
        let mut down = Vec::new();
        self.keys.copy_all_keys(&mut down);
        self.suppressed
            .extend(down.into_iter().map(|k| (k.device, k.keycode)));
        self.keys.clear_surface(binding.surface);
    }

    pub fn device_removed(&mut self, device: DeviceId) {
        self.retire(End::DeviceRemoved);
        self.suppressed.retain(|(d, _)| *d != device);
    }

    fn stop_repeat(&mut self) {
        self.repeated = None;
        self.repeat.cancel_seat(self.seat);
    }

    /// Runs after the lock, WM and shell have claimed their shortcuts.
    /// A consumed press and its release cannot be reinterpreted as text.
    pub fn key(
        &mut self,
        scene: &TextScene<'_>,
        event: InputEventPacket,
        origin: AuthorityRoutedInputOrigin,
        consumed: bool,
        now: u64,
    ) {
        self.check(scene);
        let InputEventKind::Key { keycode, pressed } = event.kind else {
            return;
        };
        if origin != AuthorityRoutedInputOrigin::Physical
            || event.seat != self.seat
            || !event.device.is_valid()
            || !(1..=767).contains(&keycode)
        {
            return;
        }
        let pair = (event.device, keycode);
        if self.suppressed.contains(&pair) {
            if !pressed {
                self.suppressed.remove(&pair);
            }
            return;
        }
        let Some(binding) = &self.binding else {
            // Keep a held shortcut out of the next editor even if it began between leases.
            if pressed && self.suppressed.len() < SESSION_CLIENT_PRESSED_KEY_CAPACITY {
                self.suppressed.insert(pair);
            }
            return;
        };
        let key = SessionClientPressedKey {
            seat: self.seat,
            surface: binding.surface,
            device: event.device,
            keycode,
        };
        if self.keys.is_pressed(key) == pressed {
            return;
        }
        if pressed
            && self.keys.pending_len() + self.suppressed.len()
                >= SESSION_CLIENT_PRESSED_KEY_CAPACITY
        {
            self.retire(End::Pressure);
            return;
        }
        // A modifier from an earlier owner cannot turn a chord into plain text.
        if pressed
            && (consumed
                || self
                    .suppressed
                    .iter()
                    .any(|(_, code)| sophia_engine::is_modifier_keycode(*code)))
        {
            self.suppressed.insert(pair);
            self.stop_repeat();
            return;
        }
        let source_time_msec = event.time_msec;
        let route = scene.focused.route_keyboard_event(event, scene.committed);
        if !matches!(route, FocusedInputRoute::Routed(e) if e.target_surface == Some(key.surface)) {
            return;
        }
        self.keys.record_routed(key, pressed);
        let mapped = self.keyboard.map_text_key(pair.0, keycode, pressed);
        let transition = if pressed {
            Transition::Press
        } else {
            Transition::Release
        };
        let repeatable = self.send(key, &mapped, transition, now);
        if !pressed {
            if self.repeat.release(self.seat, key.device, keycode) {
                self.repeated = None;
            } else if self
                .repeated
                .as_ref()
                .is_some_and(|active| active.modifiers != mapped.modifiers)
            {
                self.stop_repeat();
            }
        } else if repeatable {
            self.repeat.arm(
                KeyRepeatTarget {
                    surface: key.surface,
                    seat: self.seat,
                    device: key.device,
                    keycode,
                    source_time_msec,
                },
                now,
                true,
            );
            self.repeated = Some(mapped);
        } else if mapped.repeatable || mapped.modifiers != 0 || keycode == 1 {
            self.stop_repeat();
        }
    }

    fn send(
        &mut self,
        key: SessionClientPressedKey,
        mapped: &MappedTextKey,
        transition: Transition,
        now: u64,
    ) -> bool {
        let edit = if transition == Transition::Release || mapped.modifiers & 0b1110 != 0 {
            None
        } else {
            match key.keycode {
                1 => Some(Edit::Cancel),
                105 => Some(Edit::MoveOrDelete(1)),
                106 => Some(Edit::MoveOrDelete(2)),
                102 => Some(Edit::MoveOrDelete(3)),
                107 => Some(Edit::MoveOrDelete(4)),
                14 => Some(Edit::MoveOrDelete(5)),
                111 => Some(Edit::MoveOrDelete(6)),
                _ => mapped.text.clone().map(Edit::Insert),
            }
        };
        let repeatable =
            mapped.repeatable && matches!(edit, Some(Edit::Insert(_) | Edit::MoveOrDelete(_)));
        let stroke = Stroke {
            transition,
            device: key.device.raw(),
            keycode: key.keycode,
            keysym: mapped.keysym,
            modifiers: mapped.modifiers,
            edit,
        };
        let Some(wire) = &mut self.service else {
            return false;
        };
        if let Err(reason) = wire.input(now, stroke) {
            self.retire(reason);
            return false;
        }
        repeatable
    }

    /// One nonblocking visit. Retired peers can drain only their End.
    pub fn turn(&mut self, scene: &TextScene<'_>, now: u64) -> io::Result<()> {
        self.check(scene);
        if let Some(pulse) = self.repeat.take_due(self.seat, now)
            && let Some(mapped) = self.repeated.take()
        {
            let t = pulse.target;
            let key = SessionClientPressedKey {
                seat: t.seat,
                surface: t.surface,
                device: t.device,
                keycode: t.keycode,
            };
            if self.keys.is_pressed(key) && self.send(key, &mapped, Transition::Repeat, now) {
                self.repeated = Some(mapped);
            } else {
                self.stop_repeat();
            }
        }
        if let Some(wire) = &mut self.service {
            let result = wire.turn(now);
            if let Some(reason) = wire.ended() {
                self.retire(reason);
            }
            result?;
        }
        Ok(())
    }
}
