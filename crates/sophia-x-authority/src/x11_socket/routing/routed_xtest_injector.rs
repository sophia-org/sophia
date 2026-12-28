// An XTEST injector that submits to the shared routed ingress.
//
// WHAT THIS IS FOR. The private instance issues injectors bound to its own
// runtime, order and custody. A live session has none of those: its routed
// input goes down one channel into one registry, physical and synthetic
// alike, and the only thing an XTEST client is owed beyond that is the
// ordering FakeInput promises its next request -- not until the work was
// accepted, but until the registry has taken the effect. This type keeps that
// promise with the barrier the connection installs and the completion slot
// the routed envelope carries, and nothing else. It decides no policy: who
// may hold one is the issuing policy's question, and the reserved chord is
// refused where the seat's modifiers are known, on the delivery path.

/// Submits synthetic input to the routed ingress and answers the barrier
/// after the registry has applied it.
pub struct RoutedXTestInjector {
    slot: Option<std::sync::Arc<sophia_input_authority::InjectorSlot>>,
    sender: XAuthorityRoutedInputSender,
    seat: sophia_protocol::SeatId,
    device: sophia_protocol::DeviceId,
    /// Ticks from the moment this injector was issued. A timestamp base of
    /// its own, since the shared ingress carries no clock a client could be
    /// handed; per-client ordering holds regardless, because the registry
    /// applies routes in the order the one channel delivers them.
    started: std::time::Instant,
    serial: std::sync::atomic::AtomicU64,
    /// Numbers the requests this injector arms on its barrier. The connection
    /// serialises FakeInput, so at most one is ever armed, but the barrier
    /// still asks for a number and a stale slot is disarmed by a new one.
    requests: std::sync::atomic::AtomicU64,
    /// Installed once by the connection that owns this injector, before its
    /// first request. `None` only between issue and that installation, when
    /// nothing can be submitted yet.
    barrier: std::sync::OnceLock<PrivateRequestBarrier>,
    /// What this client pressed and did not release.
    down: Mutex<Vec<AuthorityRoutedInput>>,
}

/// The client has gone, or may inject no more.
impl Drop for RoutedXTestInjector {
    fn drop(&mut self) {
        let down = self.down.get_mut().unwrap_or_else(|e| e.into_inner());
        for release in down.drain(..) {
            self.sender.release_synthetic(&release);
        }
    }
}

impl RoutedXTestInjector {
    pub fn new(
        sender: XAuthorityRoutedInputSender,
        seat: sophia_protocol::SeatId,
        device: sophia_protocol::DeviceId,
    ) -> Self {
        Self {
            slot: None,
            sender,
            seat,
            device,
            started: std::time::Instant::now(),
            serial: std::sync::atomic::AtomicU64::new(1),
            requests: std::sync::atomic::AtomicU64::new(1),
            barrier: std::sync::OnceLock::new(),
            down: Mutex::default(),
        }
    }

    /// Keep the Session reservation until this injector retires. A queued
    /// request only borrows the generation and cannot extend its lifetime.
    pub fn with_slot(mut self, slot: sophia_input_authority::InjectorSlot) -> Self {
        self.slot = Some(std::sync::Arc::new(slot));
        self
    }

    pub fn active(&self) -> bool {
        self.sender.synthetic_admitted() && self.slot.as_ref().is_none_or(|slot| slot.active())
    }

    fn submit(
        &self,
        target: sophia_protocol::SurfaceId,
        on_root: Option<NamespaceId>,
        global: sophia_protocol::Point,
        local: sophia_protocol::Point,
        kind: sophia_protocol::InputEventKind,
    ) -> Result<sophia_protocol::authority::InjectionAccepted, sophia_protocol::authority::InjectionRefusal> {
        let Some(barrier) = self.barrier.get() else {
            return Err(sophia_protocol::authority::InjectionRefusal::Unavailable);
        };
        // A locked seat takes no synthetic input; delivery checks again.
        if !self.active() {
            return Err(sophia_protocol::authority::InjectionRefusal::Denied);
        }
        let serial = self
            .serial
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let route = AuthorityRoutedInput {
            request: sophia_protocol::RoutedInputRequest {
                serial,
                seat: self.seat,
                device: self.device,
                time_msec: u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
                target_surface: target,
                global_position: global,
                local_position: local,
                kind,
            },
            route_lease: None,
            // NO DELIVERY TRACKING. A delivery id enters the recovery ledger,
            // which the session's own input phase already numbers from its
            // counter and settles from its receipts; a second numbering would
            // collide with it or answer receipts it never issued. With none,
            // routing begins and finishes as a no-op in that ledger, and what
            // says this work finished is the barrier, not a receipt.
            delivery: None,
            mode: AuthorityRoutedInputMode::Deliver,
            origin: AuthorityRoutedInputOrigin::Synthetic,
            seat_layout: None,
        };
        if let Some(release) = release_of(&route) {
            let mut down = self.down.lock().unwrap_or_else(|e| e.into_inner());
            down.retain(|held| !same_control(held, &release));
            if route != release {
                down.push(release);
            }
        }
        let request = self
            .requests
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut ticket = barrier.arm(request);
        ticket.injector = self.slot.as_ref().map(std::sync::Arc::downgrade);
        // A refused send has already answered the ticket, so the connection
        // does not wait on it; the refusal names a dead receiver, which no
        // retry mends.
        self.sender
            .send_ticketed(route, on_root, ticket)
            .map(|()| sophia_protocol::authority::InjectionAccepted { sequence: None })
            .map_err(|_| sophia_protocol::authority::InjectionRefusal::Disconnected)
    }
}

impl crate::XTestInjector for RoutedXTestInjector {
    fn report_completions_to(&self, barrier: PrivateRequestBarrier) -> bool {
        self.barrier.set(barrier).is_ok()
    }

    fn submit_key(
        &self,
        target: sophia_protocol::SurfaceId,
        keycode: u32,
        pressed: bool,
    ) -> Result<sophia_protocol::authority::InjectionAccepted, sophia_protocol::authority::InjectionRefusal> {
        self.submit(
            target,
            None,
            sophia_protocol::Point::default(),
            sophia_protocol::Point::default(),
            sophia_protocol::InputEventKind::Key { keycode, pressed },
        )
    }

    fn submit_root_key(
        &self,
        namespace: NamespaceId,
        keycode: u32,
        pressed: bool,
    ) -> Result<sophia_protocol::authority::InjectionAccepted, sophia_protocol::authority::InjectionRefusal> {
        self.submit(
            crate::ROOT_POINTER_SURFACE,
            Some(namespace),
            sophia_protocol::Point::default(),
            sophia_protocol::Point::default(),
            sophia_protocol::InputEventKind::Key { keycode, pressed },
        )
    }

    fn submit_root_motion(
        &self,
        namespace: NamespaceId,
        global: sophia_protocol::Point,
    ) -> Result<sophia_protocol::authority::InjectionAccepted, sophia_protocol::authority::InjectionRefusal> {
        self.submit(
            crate::ROOT_POINTER_SURFACE,
            Some(namespace),
            global,
            global,
            sophia_protocol::InputEventKind::PointerMotion,
        )
    }

    fn submit_button(
        &self,
        target: sophia_protocol::SurfaceId,
        button: u32,
        pressed: bool,
        global: sophia_protocol::Point,
        local: sophia_protocol::Point,
    ) -> Result<sophia_protocol::authority::InjectionAccepted, sophia_protocol::authority::InjectionRefusal> {
        // The routed event is delivered at the position it carries, so a
        // button must carry the pointer's; the origin put every press there.
        self.submit(
            target,
            None,
            global,
            local,
            sophia_protocol::InputEventKind::PointerButton { button, pressed },
        )
    }

    fn submit_motion(
        &self,
        target: sophia_protocol::SurfaceId,
        global: sophia_protocol::Point,
        local: sophia_protocol::Point,
    ) -> Result<sophia_protocol::authority::InjectionAccepted, sophia_protocol::authority::InjectionRefusal> {
        self.submit(
            target,
            None,
            global,
            local,
            sophia_protocol::InputEventKind::PointerMotion,
        )
    }
}
