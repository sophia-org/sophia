//! Private core-X trial. Session owns the window, scene and grant fence.
//! Only the bounded routed ingress can return a request for final delivery.
use super::*;
use XWindowRefusal::{Busy, Closed, Gone, Protected, Unavailable, Unfocused};
use sophia_protocol::{NamespaceProfile, Point, RoutedInputRequest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XWindowRefusal {
    Busy,
    Expired,
    Closed,
    Gone,
    Protected,
    Unavailable,
    Unfocused,
}

type Result<T> = std::result::Result<T, XWindowRefusal>;

#[derive(Clone)]
pub struct XWindowIngress {
    registry: XServerFrontendRouteRegistry,
    sender: XAuthorityRoutedInputSender,
    alive: std::sync::Weak<()>,
    access: Access,
}

#[derive(Debug, Clone)]
pub(super) enum Access {
    Desktop,
    Offscreen {
        epoch: u64,
        holder: std::sync::Weak<()>,
    },
}

impl Access {
    pub(super) fn admits(&self, ordinary: bool, current: u64) -> bool {
        match self {
            Self::Desktop => ordinary,
            Self::Offscreen { epoch, holder } => {
                !ordinary && *epoch == current && holder.strong_count() != 0
            }
        }
    }
}

#[derive(Debug)]
pub(super) struct Reply {
    pub(super) sender: SyncSender<Option<AuthorityRoutedInput>>,
    pub(super) access: Access,
}

/// The trusted Session owner keeps this for one verified holder. Dropping it
/// closes even queued tickets, without losing reserved cleanup releases.
pub struct XOffscreenWindows {
    ingress: Option<XWindowIngress>,
    holder: Arc<()>,
}

impl XOffscreenWindows {
    /// Take once after local approval, verification and lock coverage.
    /// The control epoch belongs to input, not the lock or the display.
    pub fn take(&mut self, epoch: u64) -> Result<XWindowIngress> {
        let mut ingress = self.ingress.take().ok_or(Closed)?;
        let sender = &ingress.sender;
        if epoch == 0
            || sender.control_gate.get().is_some()
            || sender.synthetic_admitted()
            || sender.control_epoch() != epoch
            || sender.applied_control_epoch() != epoch
        {
            return Err(Closed);
        }
        ingress.access = Access::Offscreen {
            epoch,
            holder: Arc::downgrade(&self.holder),
        };
        Ok(ingress)
    }
}

impl XServerFrontendRouteBroker {
    pub fn window_ingress(&self) -> XWindowIngress {
        XWindowIngress {
            registry: self.registry.clone(),
            sender: self.routed_input_sender(),
            alive: Arc::downgrade(&self.registry_identity),
            access: Access::Desktop,
        }
    }

    /// For the lock owner only. Ordinary ingress handles cannot issue one.
    pub fn offscreen_windows(&self) -> XOffscreenWindows {
        XOffscreenWindows {
            ingress: Some(self.window_ingress()),
            holder: Arc::new(()),
        }
    }
}

pub struct XWindowInput {
    ingress: XWindowIngress,
    binding: Arc<()>,
    surface: SurfaceId,
    row: XServerFrontendSurfaceRoute,
    connection: Arc<std::sync::OnceLock<PrivateAppliedClientState>>,
    held: BTreeMap<u32, (ProtocolSlot, RoutedInputRequest)>,
    buttons: u16,
    pointer: Option<RoutedInputRequest>,
    /// Where the first held button went. All pointer input follows it there.
    press: Option<PointerPlace>,
}

/// A window at or below the bound top-level, on the bound connection.
#[derive(Clone, Copy)]
struct PointerPlace {
    window: XResourceId,
    /// Offset of its origin from the top-level's.
    origin: (i32, i32),
    /// The child's creation, since X may reuse its id. None for the top-level,
    /// whose identity is the bound route.
    instance: Option<u64>,
}

impl XWindowIngress {
    /// Bind before approval. A replacement connection cannot inherit a grant.
    pub fn bind(self, surface: SurfaceId, app: ClientAdmissionContext) -> Result<XWindowInput> {
        if !surface.is_valid()
            || !app.is_valid()
            || app.namespace.profile != NamespaceProfile::Confined
            || self.sender.control_gate.get().is_some()
        {
            return Err(Protected);
        }
        let (row, connection) = {
            let clients = self.registry.clients.try_lock().map_err(|_| Busy)?;
            let surfaces = self.registry.surfaces.try_lock().map_err(|_| Busy)?;
            let row = *surfaces.get(&surface).ok_or(Gone)?;
            let client = clients.get(&row.client).ok_or(Gone)?;
            if row.admission != Some(app)
                || row.namespace != app.namespace.id
                || client.admission != Some(app)
                || client.namespace != Some(row.namespace)
                || client
                    .connection_state
                    .get()
                    .is_none_or(|c| c.namespace != row.namespace)
            {
                return Err(Gone);
            }
            (row, client.connection_state.clone())
        };
        Ok(XWindowInput {
            binding: Arc::new(()),
            ingress: self,
            surface,
            row,
            connection,
            held: BTreeMap::new(),
            buttons: 0,
            pointer: None,
            press: None,
        })
    }
}

pub struct XWindowTicket {
    receiver: Receiver<Option<AuthorityRoutedInput>>,
    reply: Option<Result<AuthorityRoutedInput>>,
    binding: Arc<()>,
    epoch: u64,
    deadline: Instant,
}

impl XWindowTicket {
    /// Dropping a ticket, even after a reply, leaves no effect to apply.
    pub fn ready(&mut self) -> bool {
        if self.reply.is_none() {
            self.reply = match self.receiver.try_recv() {
                Ok(route) => Some(route.ok_or(Closed)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(Gone)),
            };
        }
        self.reply.is_some()
    }
}

impl XWindowInput {
    fn current(&self, epoch: u64) -> Result<()> {
        let sender = &self.ingress.sender;
        if self.ingress.alive.strong_count() == 0
            || sender.control_gate.get().is_some()
            || !self
                .ingress
                .access
                .admits(sender.synthetic_admitted(), epoch)
            || sender.control_epoch() != epoch
            || sender.applied_control_epoch.load(Ordering::Acquire) != epoch
        {
            return Err(Closed);
        }
        Ok(())
    }

    pub fn submit(&self, route: AuthorityRoutedInput, deadline: Instant) -> Result<XWindowTicket> {
        let r = &route.request;
        if route.origin != AuthorityRoutedInputOrigin::Synthetic
            || route.mode != AuthorityRoutedInputMode::Deliver
            || route.delivery.is_some()
            || route.route_lease.is_some()
            || r.target_surface != self.surface
            || r.serial == 0
            || !r.seat.is_valid()
            || !r.device.is_valid()
        {
            return Err(Protected);
        }
        let sender = &self.ingress.sender;
        let stamp = sender.stamp().map_err(|_| Closed)?;
        self.current(stamp.control_epoch)?;
        let (reply, receiver) = sync_channel(1);
        sender
            .sender
            .try_send(XAuthorityEpochRoutedInput {
                window: Some(Reply {
                    sender: reply,
                    access: self.ingress.access.clone(),
                }),
                route,
                control_epoch: stamp.control_epoch,
                publication: stamp.publication,
                reservation: None,
                completion: None,
            })
            .map_err(|error| match error {
                TrySendError::Full(_) => Busy,
                TrySendError::Disconnected(_) => Gone,
            })?;
        Ok(XWindowTicket {
            receiver,
            reply: None,
            binding: self.binding.clone(),
            epoch: stamp.control_epoch,
            deadline,
        })
    }

    /// Call on the owner turn, under the same grant fence as the scene check.
    /// The owner resolves only the global point. All other fields came back
    /// through the ingress. Only Busy permits a retry with a fresh scene check.
    pub fn commit(&mut self, ticket: &mut XWindowTicket, global: Point) -> Result<()> {
        if Instant::now() >= ticket.deadline {
            ticket.reply = Some(Err(XWindowRefusal::Expired));
            return Err(XWindowRefusal::Expired);
        }
        if !ticket.ready() {
            return Err(Busy);
        }
        let route = ticket.reply.replace(Err(Gone)).ok_or(Gone)??;
        if !Arc::ptr_eq(&self.binding, &ticket.binding)
            || route.request.target_surface != self.surface
        {
            return Err(Gone);
        }
        let mut request = route.request.clone();
        request.global_position = global;
        let result = self.send(request, Some((ticket.epoch, ticket.deadline)));
        if result == Err(Busy) {
            ticket.reply = Some(Ok(route));
        }
        result
    }

    /// Only an outstanding release can spend the press's reserved slot.
    /// On contention the owner keeps it pending ahead of any fresh input.
    pub fn release(&mut self, kind: InputEventKind, time_msec: u64) -> Result<()> {
        let mut request = match kind {
            InputEventKind::Key {
                keycode,
                pressed: false,
            } => self.held.get(&keycode).map(|h| h.1.clone()),
            InputEventKind::PointerButton { pressed: false, .. } => self.pointer.clone(),
            _ => None,
        }
        .ok_or(Protected)?;
        request.kind = kind;
        request.time_msec = time_msec;
        self.send(request, None)
    }

    /// A registered window under the bound top-level, where it is now.
    fn child(
        &self,
        selections: &XCoreEventSelectionState,
        window: XResourceId,
    ) -> Option<PointerPlace> {
        let top = self.row.window;
        // An interrupted change leaves the tree unreliable.
        selections.applied_revision?;
        let instance = selections.windows.get(&window)?.instance;
        if instance == 0 || !selections.ancestors(window).contains(&top) {
            return None;
        }
        let (from, to) = (
            selections.root_origin(top)?,
            selections.root_origin(window)?,
        );
        Some(PointerPlace {
            window,
            origin: (to.0 - from.0, to.1 - from.1),
            instance: Some(instance),
        })
    }

    /// Core X delivery inside the bound top-level: the deepest mapped child at
    /// the point, then up to the first window that selects the event. A held
    /// button captures. None means its child was replaced or left the top-level.
    fn place(
        &self,
        selections: &XCoreEventSelectionState,
        r: &RoutedInputRequest,
        mask: u32,
    ) -> Result<Option<PointerPlace>> {
        let top = self.row.window;
        let whole = PointerPlace {
            window: top,
            origin: (0, 0),
            instance: None,
        };
        if matches!(r.kind, InputEventKind::Key { .. }) {
            return Ok(Some(whole));
        }
        if let Some(press) = self.press {
            return Ok(if press.instance.is_none() {
                Some(press)
            } else {
                self.child(selections, press.window)
                    .filter(|now| now.instance == press.instance)
            });
        }
        let x = coordinate(r.local_position.x).ok_or(Protected)?;
        let y = coordinate(r.local_position.y).ok_or(Protected)?;
        if !selections.surface_contains(top, x, y) {
            return Ok(Some(whole));
        }
        let mut window = selections.pointer_event_target(top, x, y);
        // The same bound as the descent. A longer chain refuses.
        for _ in 0..64 {
            if window == top {
                return Ok(Some(whole));
            }
            let selection = selections.windows.get(&window).copied().unwrap_or_default();
            if selection.mask & mask != 0 {
                return self.child(selections, window).ok_or(Unfocused).map(Some);
            }
            if selection.do_not_propagate_mask & mask != 0 {
                return Err(Unfocused);
            }
            window = selections.parent(window).ok_or(Unfocused)?;
        }
        Err(Unfocused)
    }

    fn send(&mut self, r: RoutedInputRequest, admission: Option<(u64, Instant)>) -> Result<()> {
        use InputEventKind::{Key, PointerButton, PointerMotion};
        let (mut event, mask) = window_event(self.row.window, &r, self.buttons).ok_or(Protected)?;
        let control = match r.kind {
            // shortcut: accept only unmodified letters, numbers and space in the
            // isolated trial until target-local XKB state is available.
            Key {
                keycode: code @ (2..=11 | 16..=25 | 30..=38 | 44..=50 | 57),
                pressed,
            }
            | PointerButton {
                button: code @ 272..=274,
                pressed,
            } => Some((code, pressed)),
            PointerMotion | InputEventKind::PointerAxis { .. } => None,
            _ => return Err(Protected),
        };
        let registry = &self.ingress.registry;
        let clients = registry.clients.try_lock().map_err(|_| Busy)?;
        let surfaces = registry.surfaces.try_lock().map_err(|_| Busy)?;
        let client = clients.get(&self.row.client).ok_or(Gone)?;
        if surfaces.get(&self.surface) != Some(&self.row)
            || !Arc::ptr_eq(&client.connection_state, &self.connection)
        {
            return Err(Gone);
        }
        let connection = self.connection.get().ok_or(Gone)?;
        let selections = connection.selections.try_lock().map_err(|_| Busy)?;
        let place = self.place(&selections, &r, mask)?;
        if let Some(place) = place.filter(|p| p.window != self.row.window) {
            let mut inside = r.clone();
            inside.local_position.x -= f64::from(place.origin.0);
            inside.local_position.y -= f64::from(place.origin.1);
            event = window_event(place.window, &inside, self.buttons)
                .ok_or(Protected)?
                .0;
        }
        let protocol = &client.protocol;
        let mut output = X11ProtocolEvent::untracked(event);
        let mut release = None;
        if matches!(r.kind, InputEventKind::PointerAxis { .. }) {
            // Reserve both halves before publishing either wheel event.
            let mut up = event;
            let XClientEvent::PointerButton {
                button,
                pressed,
                state,
                ..
            } = &mut up
            else {
                return Err(Protected);
            };
            *pressed = false;
            *state |= crate::XCorePointerMapper::new().axis_release_state(*button);
            let mut tail = X11ProtocolEvent::untracked(up);
            tail.slot = Some(protocol.reserve().ok_or(Unavailable)?);
            release = Some(tail);
        }
        let mut reservation = None;
        if let Some((code, pressed)) = control {
            if self.held.contains_key(&code) == pressed {
                return Err(Protected);
            }
            if pressed {
                reservation = Some(protocol.reserve().ok_or(Unavailable)?);
            }
        }
        let authority;
        if admission.is_some() {
            authority = registry.input_authority.try_lock().map_err(|_| Busy)?;
            let ns = self.row.namespace;
            if authority.has_passive_grab(ns)
                || authority.pointer_mapping(ns) != crate::XPointerButtonMapping::identity()
                || authority.keyboard_grab(ns).is_some()
                || authority.pointer_grab(ns).is_some()
                || authority.keyboard_frozen(ns)
                || authority.pointer_frozen(ns)
            {
                return Err(Unfocused);
            }
        }
        let window = self.row.window;
        let selected = place.is_some_and(|place| {
            selections.is_viewable(place.window)
                && selections.windows.get(&place.window).is_some_and(|s| {
                    if release.is_some() {
                        s.mask & mask == mask
                    } else {
                        s.mask & mask != 0
                    }
                })
        });
        if let Some((epoch, deadline)) = admission {
            if !selected
                || (matches!(r.kind, Key { .. })
                    && connection.focused_projection.load(Ordering::Acquire) != window.local.raw())
            {
                return Err(Unfocused);
            }
            self.current(epoch)?;
            if Instant::now() >= deadline {
                return Err(XWindowRefusal::Expired);
            }
        }
        if let Some((code, false)) = control {
            output.slot = Some(self.held.remove(&code).ok_or(Protected)?.0);
        }
        // Cleanup always retires the hold. Only a still-selected window
        // receives a release, even after a grab or control transition.
        if selected {
            let send = |message| {
                protocol.enqueue(message).map_err(|error| match error {
                    TrySendError::Full(_) => Unavailable,
                    TrySendError::Disconnected(_) => Gone,
                })
            };
            send(output)?;
            if let Some(up) = release {
                send(up)?;
            }
        }
        if let (Some((code, true)), Some(slot)) = (control, reservation) {
            self.held.insert(code, (slot, r.clone()));
        }
        if matches!(r.kind, PointerButton { .. })
            && let XClientEvent::PointerButton { button, .. } = event
        {
            self.buttons ^= 1 << (button + 7);
            self.press = if self.buttons == 0 {
                None
            } else {
                self.press.or(place)
            };
        }
        if matches!(r.kind, PointerButton { .. } | PointerMotion) {
            self.pointer = Some(r);
        }
        Ok(())
    }
}

/// Follow the routed floor rule but reject coordinates that would clamp.
fn coordinate(value: f64) -> Option<i16> {
    let wire = clamp_input_coordinate(value);
    (value.is_finite() && f64::from(wire) == value.floor()).then_some(wire)
}

/// Translate with the state before the event and require selection on this window.
fn window_event(
    window: XResourceId,
    request: &sophia_protocol::RoutedInputRequest,
    state: u16,
) -> Option<(XClientEvent, u32)> {
    let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
    if window == XResourceId::NONE || window == root {
        return None;
    }
    // X time is 32-bit milliseconds and wraps. Zero is CurrentTime, which no
    // event carries.
    let time = match request.time_msec as u32 {
        crate::X_CURRENT_TIME => 1,
        time => time,
    };
    match request.kind {
        InputEventKind::Key { keycode, pressed } => {
            // The trial's fixed mapping, as a repeat is mapped: no XKB.
            let keycode = u8::try_from(keycode.checked_add(8)?).ok()?;
            Some((
                XClientEvent::Key {
                    sequence: 0,
                    pressed,
                    keycode,
                    time,
                    root,
                    event: window,
                    // shortcut: a key carries no pointer position in the
                    // disposable trial, use the connection's pointer snapshot
                    // before any client that reads key coordinates.
                    root_x: 0,
                    root_y: 0,
                    event_x: 0,
                    event_y: 0,
                    state,
                },
                if pressed {
                    XCoreEventSelectionState::KEY_PRESS_MASK
                } else {
                    XCoreEventSelectionState::KEY_RELEASE_MASK
                },
            ))
        }
        InputEventKind::PointerButton { button, pressed } => {
            // Left, middle and right under the default mapping. The mapper
            // also knows side and injected wheel buttons, which are not
            // clicks.
            let (button, _) = crate::XCorePointerMapper::new().map_evdev_button(button, pressed)?;
            if !(1..=3).contains(&button) {
                return None;
            }
            // A press of a held button, or a release of one that is not.
            if (state & (1 << (button + 7)) != 0) == pressed {
                return None;
            }
            Some((
                XClientEvent::PointerButton {
                    sequence: 0,
                    pressed,
                    button,
                    time,
                    root,
                    event: window,
                    root_x: coordinate(request.global_position.x)?,
                    root_y: coordinate(request.global_position.y)?,
                    event_x: coordinate(request.local_position.x)?,
                    event_y: coordinate(request.local_position.y)?,
                    state,
                },
                if pressed {
                    XCoreEventSelectionState::BUTTON_PRESS_MASK
                } else {
                    XCoreEventSelectionState::BUTTON_RELEASE_MASK
                },
            ))
        }
        InputEventKind::PointerMotion => Some((
            XClientEvent::PointerMotion {
                sequence: 0,
                time,
                root,
                event: window,
                root_x: coordinate(request.global_position.x)?,
                root_y: coordinate(request.global_position.y)?,
                event_x: coordinate(request.local_position.x)?,
                event_y: coordinate(request.local_position.y)?,
                state,
            },
            // PointerMotion always; ButtonMotion and each held button's own
            // mask only while `state` holds one.
            XCoreEventSelectionState::motion_selection_mask(state),
        )),
        InputEventKind::PointerAxis {
            horizontal_v120: h,
            vertical_v120: v,
        } => {
            if !matches!((h, v), (0, 120 | -120) | (120 | -120, 0)) {
                return None;
            }
            let button = crate::XCorePointerMapper::map_axis_to_button(h, v)?;
            Some((
                XClientEvent::PointerButton {
                    sequence: 0,
                    pressed: true,
                    button,
                    time,
                    root,
                    event: window,
                    root_x: coordinate(request.global_position.x)?,
                    root_y: coordinate(request.global_position.y)?,
                    event_x: coordinate(request.local_position.x)?,
                    event_y: coordinate(request.local_position.y)?,
                    state,
                },
                XCoreEventSelectionState::BUTTON_PRESS_MASK
                    | XCoreEventSelectionState::BUTTON_RELEASE_MASK,
            ))
        }
        InputEventKind::DeviceAdded { .. }
        | InputEventKind::DeviceRemoved
        | InputEventKind::TouchContact { .. } => None,
    }
}
