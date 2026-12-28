//! The windows that an agent sees, and the way of its events into them.
use super::*;

impl Shared {
    pub(super) fn about(&self) -> String {
        let mut about = match self.size {
            Some((width, height)) => format!("{} {width} {height}", self.name),
            None => self.name.clone(),
        };
        if self.focused {
            about += " focused";
        }
        about
    }
}

impl On {
    pub(super) fn dismiss(&mut self) {
        self.holding = None;
        self.picture = None;
        if let Some(acting) = self.acting.take() {
            acting.cancel();
        }
        if let Some(agent) = &self.agent {
            let _ = self.service.close_grant(agent.grant);
        }
    }

    /// The last agent has only just left. The next one waits at the door.
    pub(super) fn rests(&self) -> bool {
        self.agent.is_none() && self.left.is_some_and(|left| left.elapsed() < NEXT)
    }

    /// A window that loses the focus forgets what is down in it.
    pub(super) fn follow(&mut self, desktop: Option<&DemoDesktop<'_>>) {
        let Some(desktop) = desktop else { return };
        let now = desktop.focused.focused_surface(self.service.seat());
        let before = std::mem::replace(&mut self.focused, now);
        if before != now
            && let Some((_, old)) = before.and_then(|old| self.windows.get(&old))
        {
            self.service.focus_lost(old.window);
            self.holding = None;
        }
    }

    /// What the agent holds in any window, and what it still waits to do.
    pub(super) fn let_go(&mut self) {
        self.holding = None;
        for (_, shared) in self.windows.values() {
            self.service.focus_lost(shared.window);
        }
    }

    fn route(
        seat: SeatId,
        target: Target,
        started: Instant,
        event: Transition,
    ) -> AuthorityRoutedInput {
        AuthorityRoutedInput {
            request: RoutedInputRequest {
                // Those of the seat's own events start at 1.
                serial: 0,
                seat,
                device: DEVICE,
                time_msec: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                target_surface: target.surface,
                global_position: Point::default(),
                local_position: Point {
                    x: event.x.into(),
                    y: event.y.into(),
                },
                kind: event.kind,
            },
            route_lease: None,
            delivery: None,
            mode: AuthorityRoutedInputMode::Deliver,
            origin: AuthorityRoutedInputOrigin::Synthetic,
            seat_layout: None,
        }
    }

    pub(super) fn release(&mut self, started: Instant, input: &impl RoutedInputIngress) {
        let seat = self.service.seat();
        for (target, shared) in self.windows.values() {
            while let Some(owed) = self.service.next_event(shared.window) {
                let owed = Self::route(seat, *target, started, owed);
                if shared.x11 {
                    input.release_synthetic(&owed);
                } else {
                    // Taken by the native window, which was there a moment ago.
                    let _ = input.try_send(owed);
                }
            }
        }
    }

    /// At most one event in a turn.
    pub(super) fn deliver(
        &mut self,
        started: Instant,
        desktop: Option<&DemoDesktop<'_>>,
        input: &impl RoutedInputIngress,
    ) {
        let seat = self.service.seat();
        let paced = self.paced.is_none_or(|at| at.elapsed() >= PACE);
        let waiting = self.service.pending_window().filter(|_| paced);
        let mut windows = self.windows.values();
        let Some((target, window, x11)) = waiting.and_then(|window| {
            let (target, shared) = windows.find(|(_, shared)| shared.window == window)?;
            Some((*target, window, shared.x11))
        }) else {
            return;
        };
        // Without a scene the event waits, and expires.
        let Some(scene) = desktop.and_then(|desktop| desktop.driver(seat, target.surface)) else {
            return;
        };
        // Even a motion would end a drag of the person's in another window. While
        // the agent holds something they do not, since their input ends that.
        let free = |desktop: &DemoDesktop<'_>| desktop.leases.lease(seat).is_none();
        let accepts = self.holding.is_some()
            || if x11 {
                desktop.is_some_and(free)
            } else {
                input.accepts(target.surface)
            };
        let mut held = self.holding;
        let decided = self.service.commit_native(&scene, window, target, |event| {
            let button_or_key = match event.kind {
                InputEventKind::Key { pressed, .. }
                | InputEventKind::PointerButton { pressed, .. } => Some(pressed),
                _ => None,
            };
            // A second press waits as well. A release never does.
            let second = held.is_some() && button_or_key == Some(true);
            if button_or_key != Some(false) && (!accepts || second) {
                return Err(std::io::ErrorKind::WouldBlock.into());
            }
            let route = Self::route(seat, target, started, event);
            if x11 {
                x_windows::send(input, route)?;
            } else {
                // Taken by the native window, which was there a moment ago.
                let _ = input.try_send(route);
            }
            if let Some(pressed) = button_or_key {
                held = pressed.then_some(target.surface);
            }
            Ok(())
        });
        self.holding = held;
        if decided.is_some() {
            self.paced = Some(Instant::now());
        }
    }
}
