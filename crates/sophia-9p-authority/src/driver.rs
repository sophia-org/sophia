//! Private driver file service. The trusted owner supplies current admission,
//! window lifetimes and the commit path. No client can create a grant.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use sophia_9p::{ConnectionId, Errno, Limits, unix::Server};
use sophia_protocol::{
    AuthorityRoutedInput, AuthorityRoutedInputMode, AuthorityRoutedInputOrigin,
    ClientAdmissionContext, ClientAdmissionId, DeviceId, NamespaceId, NamespaceProfile, Point,
    RoutedInputRequest, SeatId, SurfaceId,
};

mod delivery;
mod files;
mod record;
#[cfg(all(test, unix))]
#[path = "../tests/support/driver.rs"]
mod tests;
pub use delivery::{DesktopMailbox, HeldKey, Presented};
pub use files::Launched;
pub use record::{Kind, Outcome, Transition};

use sophia_input_authority::{InjectionSeat, InjectionSwitch, InjectorSlot};
const INJECTORS: usize = sophia_input_authority::Capacity::PLANNED.grants;
const WINDOWS: usize = 1024;
const JOURNAL: usize = 256;

// A 9P connection number is local to one Server. Owner handles and late
// timer pulses can outlive that server, including within the same Session.
static NEXT_WINDOW: AtomicU64 = AtomicU64::new(1);
static NEXT_GRANT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Window(u64);

impl Window {
    pub fn name(self) -> String {
        format!("{:016x}", self.0)
    }

    /// The inverse of `name`. Only the canonical spelling parses.
    pub fn parse(name: &[u8]) -> Option<Self> {
        if name.len() != 16
            || !name
                .iter()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return None;
        }
        let raw = u64::from_str_radix(std::str::from_utf8(name).ok()?, 16).ok()?;
        (raw != 0).then_some(Self(raw))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target {
    pub application: ClientAdmissionContext,
    pub surface: SurfaceId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Grant {
    connection: ConnectionId,
    pub session: u64,
    pub driver: ClientAdmissionId,
    pub namespace: NamespaceId,
    pub seat: SeatId,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Refused(Errno),
    Finished { sequence: u64, outcome: Outcome },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JournalEntry {
    pub grant: Grant,
    pub origin: AuthorityRoutedInputOrigin,
    pub window: Window,
    pub kind: Option<Kind>,
    pub decision: Decision,
}

/// The owner's liveness lock for one signed grant. Call `action` exactly
/// once while the grant is live and never after it ends. An ended grant
/// stays ended. The service never calls `with_live` from inside `action`.
pub trait DriverFence: Send + Sync {
    fn with_live(&self, action: &mut dyn FnMut());
}

/// One exclusive frontend binding for an isolated, signed window trial.
/// Submit only reserves a place. Only commit may apply an ordinary event.
pub trait WindowOutput: Send {
    fn submit(&mut self, route: AuthorityRoutedInput, deadline: Instant) -> Result<(), Errno>;
    /// None leaves the ticket pending. The owner repeats all scene checks.
    fn commit(&mut self, global: Point) -> Option<Outcome>;
    /// Discard any outstanding ticket, including on expiry or disconnect.
    fn finish(&mut self);
    /// False means retry the owed release before accepting another input.
    fn release(&mut self, kind: sophia_protocol::InputEventKind, time_msec: u64) -> bool;
}

enum Scope {
    /// Every ordinary window of the granted namespace.
    Namespace,
    /// This window alone, and only under the owner's fence.
    Window(Window),
    /// The windows that the owner has shared, whatever namespace each is in.
    Shared(BTreeSet<Window>),
}

impl Scope {
    fn names(&self, window: Window) -> bool {
        match self {
            Self::Namespace => false,
            Self::Window(only) => *only == window,
            Self::Shared(windows) => windows.contains(&window),
        }
    }
}

struct Peer {
    transport: UnixStream,
    grant: Grant,
    scope: Scope,
    /// Only a host program has this file.
    launch: Option<files::Launch>,
    /// Only one with the whole desktop has this file.
    act: Option<files::Launch>,
    /// It comes with `act`.
    capture: Option<files::Launch>,
    /// Dropped at revocation, which lets the owner end its side.
    fence: Option<Box<dyn DriverFence>>,
    attached: bool,
    slot: Option<InjectorSlot>,
    deadline: Instant,
    sequence: u64,
    cell: Option<Cell>,
    /// It has not read `windows` since the last pause.
    unread: bool,
}

impl Peer {
    /// A hangup can precede the next server turn, even with unread bytes.
    fn connected(&self) -> bool {
        // A host that cannot answer gets no input.
        matches!(
            sophia_linux_peer::peer_gone(self.transport.as_fd()),
            Ok(false)
        )
    }

    fn current(&self) -> bool {
        self.slot.as_ref().is_some_and(InjectorSlot::active) && Instant::now() < self.deadline
    }

    fn live(&self) -> bool {
        self.current() && self.fenced(|| ()).is_some()
    }

    /// Run under the owner's fence, if any. None once that grant has ended.
    /// Do not call `live` or `fenced` from `action`.
    fn fenced<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        let Some(fence) = &self.fence else {
            return (!matches!(self.scope, Scope::Window(_))).then(action);
        };
        let (mut action, mut result) = (Some(action), None);
        fence.with_live(&mut || {
            if let Some(run) = action.take() {
                result = Some(run());
            }
        });
        result
    }
}

#[derive(Clone, Copy)]
struct Cell {
    window: Window,
    sequence: u64,
    open: Option<u64>,
    result: Option<Outcome>,
}

struct Pending {
    connection: ConnectionId,
    window: Window,
    route: AuthorityRoutedInput,
    epoch: u64,
    deadline: Instant,
}

struct Files {
    seat: SeatId,
    device: DeviceId,
    started: Instant,
    delivery: delivery::Delivery,
    outputs: BTreeMap<Window, Box<dyn WindowOutput>>,
    native: BTreeSet<Window>,
    session: u64,
    epoch: u64,
    active: bool,
    paused: bool,
    injection: InjectionSeat,
    peers: BTreeMap<ConnectionId, Peer>,
    windows: BTreeMap<Window, Target>,
    /// What the owner tells a host program about a window that it shares.
    about: BTreeMap<Window, String>,
    pending: VecDeque<Pending>,
    capacity: usize,
    timeout: Duration,
    journal: VecDeque<JournalEntry>,
    overwritten: u64,
    opens: u64,
    serial: u64,
}

impl Files {
    fn visible(&self, peer: &Peer, window: Window) -> bool {
        self.windows
            .get(&window)
            .is_some_and(|target| self.covers(peer, window, target))
            && (peer.scope.names(window) || !self.exclusive(window))
    }

    fn covers(&self, peer: &Peer, window: Window, target: &Target) -> bool {
        let namespace = target.application.namespace.id == peer.grant.namespace;
        match &peer.scope {
            Scope::Namespace => namespace,
            Scope::Window(_) => namespace && peer.scope.names(window),
            Scope::Shared(_) => peer.scope.names(window),
        }
    }

    /// An exclusive window has one driver at a time.
    fn taken(&self, window: Window) -> bool {
        self.exclusive(window)
            && self
                .peers
                .values()
                .any(|p| p.scope.names(window) && p.slot.is_some())
    }

    fn exclusive(&self, window: Window) -> bool {
        self.native.contains(&window) || self.outputs.contains_key(&window)
    }

    fn record(
        &mut self,
        connection: ConnectionId,
        window: Window,
        kind: Option<Kind>,
        decision: Decision,
    ) {
        if self.journal.len() == JOURNAL {
            self.journal.pop_front();
            self.overwritten = self.overwritten.saturating_add(1);
        }
        self.journal.push_back(JournalEntry {
            grant: self.peers[&connection].grant,
            origin: AuthorityRoutedInputOrigin::Synthetic,
            window,
            kind,
            decision,
        });
    }

    fn accept(
        &mut self,
        connection: ConnectionId,
        window: Window,
        open: u64,
        transition: Option<Transition>,
    ) -> Result<(), Errno> {
        let transition = transition.ok_or(Errno::EINVAL)?;
        let peer = self.peers.get(&connection).ok_or(Errno::ESTALE)?;
        if !peer.live() || !self.visible(peer, window) {
            return Err(Errno::ESTALE);
        }
        if !self.active {
            return Err(Errno::EACCES);
        }
        if self.paused {
            return Err(Errno(16));
        }
        if peer.unread {
            return Err(Errno::EAGAIN);
        }
        if peer.cell.is_some() || self.pending.len() == self.capacity {
            return Err(Errno::EAGAIN);
        }
        let now = Instant::now();
        let deadline = now.checked_add(self.timeout).ok_or(Errno::EIO)?;
        let sequence = peer.sequence.checked_add(1).ok_or(Errno::EIO)?;
        self.serial = self.serial.checked_add(1).ok_or(Errno::EIO)?;
        let route = AuthorityRoutedInput {
            origin: AuthorityRoutedInputOrigin::Synthetic,
            mode: AuthorityRoutedInputMode::Deliver,
            route_lease: None,
            delivery: None,
            request: RoutedInputRequest {
                serial: self.serial,
                seat: self.seat,
                device: self.device,
                time_msec: u64::try_from((now - self.started).as_millis()).unwrap_or(u64::MAX),
                target_surface: self.windows[&window].surface,
                global_position: Point::default(),
                local_position: Point {
                    x: f64::from(transition.x),
                    y: f64::from(transition.y),
                },
                kind: transition.kind,
            },
            seat_layout: None,
        };
        if let Some(output) = self.outputs.get_mut(&window) {
            if self.delivery.cleanup_pending(window) {
                return Err(Errno::EAGAIN);
            }
            output.submit(route.clone(), deadline.min(peer.deadline))?;
        }
        let peer = self.peers.get_mut(&connection).unwrap();
        peer.sequence = sequence;
        peer.cell = Some(Cell {
            window,
            sequence: peer.sequence,
            open: Some(open),
            result: None,
        });
        self.pending.push_back(Pending {
            connection,
            window,
            route,
            epoch: self.epoch,
            deadline,
        });
        Ok(())
    }

    fn finish(&mut self, request: Pending, outcome: Outcome) {
        if let Some(output) = self.outputs.get_mut(&request.window) {
            output.finish();
        }
        let peer = self
            .peers
            .get_mut(&request.connection)
            .expect("queued driver");
        let cell = peer.cell.as_mut().expect("reserved result");
        let sequence = cell.sequence;
        if cell.open.is_none() || peer.slot.is_none() || outcome == Outcome::TargetRetired {
            peer.cell = None;
        } else {
            cell.result = Some(outcome);
        }
        self.record(
            request.connection,
            request.window,
            Some(Kind::of(request.route.request.kind)),
            Decision::Finished { sequence, outcome },
        );
    }

    fn revoke(&mut self, connection: ConnectionId) {
        let Some(peer) = self.peers.get_mut(&connection) else {
            return;
        };
        if peer.slot.take().is_none() {
            return;
        }
        peer.fence = None;
        self.delivery.release_driver(connection);
        self.drain_releases();
        if let Some(index) = self.pending.iter().position(|p| p.connection == connection) {
            let request = self.pending.remove(index).unwrap();
            self.finish(request, Outcome::GrantEnded);
        }
        let peer = self.peers.get_mut(&connection).unwrap();
        peer.cell = None;
        peer.launch = None;
        peer.act = None;
        peer.capture = None;
    }

    /// Whatever was accepted before never comes to a window.
    fn new_epoch(&mut self) {
        self.delivery.release_all();
        self.drain_releases();
        self.epoch = self.epoch.checked_add(1).expect("seat epoch exhausted");
        while let Some(request) = self.pending.pop_front() {
            self.finish(request, Outcome::EpochChanged);
        }
    }

    fn advance(&mut self, now: Instant) {
        self.drain_releases();
        while let Some((&id, _)) = self
            .peers
            .iter()
            .find(|(_, p)| p.slot.is_some() && (p.deadline <= now || p.fenced(|| ()).is_none()))
        {
            self.revoke(id);
        }
        while self.pending.front().is_some_and(|p| p.deadline <= now) {
            let request = self.pending.pop_front().unwrap();
            self.finish(request, Outcome::Expired);
        }
    }
}

/// One seat, driven by its owning event loop. The queue is independent of
/// output buffering. Service the next deadline even if delivery is stalled.
pub struct DriverService(Server<Files>);

impl DriverService {
    pub fn new(
        seat: SeatId,
        device: DeviceId,
        session: u64,
        capacity: usize,
        timeout: Duration,
    ) -> io::Result<Self> {
        if !seat.is_valid()
            || !device.is_valid()
            || session == 0
            || !(1..=INJECTORS).contains(&capacity)
            || timeout.is_zero()
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let files = Files {
            seat,
            device,
            started: Instant::now(),
            delivery: delivery::Delivery::default(),
            outputs: BTreeMap::new(),
            native: BTreeSet::new(),
            session,
            epoch: 0,
            active: false,
            paused: false,
            injection: InjectionSeat::new(seat),
            peers: BTreeMap::new(),
            windows: BTreeMap::new(),
            about: BTreeMap::new(),
            pending: VecDeque::with_capacity(capacity),
            capacity,
            timeout,
            journal: VecDeque::with_capacity(JOURNAL),
            overwritten: 0,
            opens: 0,
            serial: 0,
        };
        let limits = Limits::new(8192, 1024, 32, 16, 32768, INJECTORS).expect("driver limits");
        Server::new(files, limits).map(Self)
    }

    pub fn seat(&self) -> SeatId {
        self.0.export().seat
    }

    pub fn set_active(&mut self, active: bool) {
        let f = self.0.export_mut();
        if f.active == active {
            return;
        }
        f.active = active;
        f.new_epoch();
        let requests = f.peers.values_mut();
        for asked in requests
            .flat_map(|p| [&mut p.launch, &mut p.act, &mut p.capture])
            .flatten()
        {
            asked.drop_asked(Launched::Failed);
        }
    }

    /// The person uses the desktop. What waits or is held ends once, and nothing of
    /// it comes later. A host program has to read `windows` after it, since the
    /// focus can be anywhere by then. Only `capture` goes on.
    pub fn pause(&mut self, paused: bool) {
        let f = self.0.export_mut();
        if std::mem::replace(&mut f.paused, paused) == paused || !paused {
            return;
        }
        f.new_epoch();
        for peer in f.peers.values_mut() {
            peer.unread = true;
            for asked in [&mut peer.launch, &mut peer.act].into_iter().flatten() {
                asked.drop_asked(Launched::Busy);
            }
        }
    }

    /// Operator grants end at lock. Resuming the seat cannot revive them.
    pub fn lock(&mut self) {
        self.set_active(false);
        let f = self.0.export_mut();
        while let Some((&id, _)) = f.peers.iter().find(|(_, p)| p.slot.is_some()) {
            f.revoke(id);
        }
    }

    pub fn allow(&mut self, namespace: NamespaceId, allow: bool) -> Result<(), Errno> {
        let f = self.0.export_mut();
        if !namespace.is_valid() {
            return Err(Errno::EINVAL);
        }
        if allow {
            f.injection.enable(namespace).ok_or(Errno::ENOSPC)?;
        } else {
            f.injection.disable(namespace);
            while let Some((&id, _)) = f
                .peers
                .iter()
                .find(|(_, p)| p.grant.namespace == namespace && p.slot.is_some())
            {
                f.revoke(id);
            }
        }
        Ok(())
    }

    /// Share this generation with a separately authorized X policy.
    pub fn injection_switch(&self, namespace: NamespaceId) -> Option<InjectionSwitch> {
        self.0.export().injection.switch(namespace)
    }

    pub fn register(&mut self, target: Target) -> Result<Window, Errno> {
        if target.application.namespace.profile != NamespaceProfile::Confined {
            return Err(Errno::EINVAL);
        }
        self.insert(target)
    }

    fn insert(&mut self, target: Target) -> Result<Window, Errno> {
        let f = self.0.export_mut();
        if !target.application.is_valid()
            || target.application.auth_provenance.session_generation != f.session
            || !target.surface.is_valid()
            || f.windows.values().any(|t| t.surface == target.surface)
        {
            return Err(Errno::EINVAL);
        }
        if f.windows.len() == WINDOWS {
            return Err(Errno::ENOSPC);
        }
        // The low two QID bits distinguish the window and its input file.
        let next = NEXT_WINDOW
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n <= u64::MAX >> 2).then_some(n + 1)
            })
            .map_err(|_| Errno::ENOSPC)?;
        let id = Window(next);
        f.windows.insert(id, target);
        Ok(id)
    }

    /// Resolve the original owner handle without granting input to the caller.
    pub fn active_target(&self, window: Window) -> Option<(Target, u64)> {
        let f = self.0.export();
        if f.active {
            f.windows.get(&window).map(|t| (*t, f.epoch))
        } else {
            None
        }
    }

    /// The application frontend must participate in every commit.
    pub fn register_native(&mut self, target: Target) -> Result<Window, Errno> {
        let window = self.register(target)?;
        self.0.export_mut().native.insert(window);
        Ok(window)
    }

    /// A window of any X group, for a host program alone. Its frontend
    /// participates in every commit as a native one's does.
    pub fn register_shared(&mut self, target: Target) -> Result<Window, Errno> {
        let window = self.insert(target)?;
        self.0.export_mut().native.insert(window);
        Ok(window)
    }

    /// Only a single-window grant can discover or drive this target.
    pub fn register_output(
        &mut self,
        target: Target,
        output: Box<dyn WindowOutput>,
    ) -> Result<Window, Errno> {
        let window = self.register(target)?;
        self.0.export_mut().outputs.insert(window, output);
        Ok(window)
    }

    pub fn retire(&mut self, window: Window) {
        let f = self.0.export_mut();
        if f.windows.remove(&window).is_none() {
            return;
        }
        f.about.remove(&window);
        f.delivery.retire(window);
        while let Some(i) = f.pending.iter().position(|p| p.window == window) {
            let request = f.pending.remove(i).unwrap();
            f.finish(request, Outcome::TargetRetired);
        }
        for peer in f.peers.values_mut() {
            if peer.cell.is_some_and(|c| c.window == window) {
                peer.cell = None;
            }
            if let Scope::Shared(windows) = &mut peer.scope {
                windows.remove(&window);
            }
        }
        f.outputs.remove(&window);
        f.native.remove(&window);
        while let Some((&id, _)) = f.peers.iter().find(|(_, p)| {
            p.slot.is_some() && matches!(p.scope, Scope::Window(only) if only == window)
        }) {
            f.revoke(id);
        }
    }

    /// The owner has already authenticated, confined and authorized this
    /// driver. No attach argument supplies any of these facts.
    pub fn admit(
        &mut self,
        driver: ClientAdmissionContext,
        namespace: NamespaceId,
        deadline: Instant,
        stream: UnixStream,
    ) -> io::Result<Grant> {
        if driver.namespace.id == namespace {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.grant(
            driver,
            NamespaceProfile::Confined,
            namespace,
            deadline,
            stream,
            Scope::Namespace,
            None,
        )
    }

    /// For one program of the user, outside every application's namespace. It
    /// starts with no window: the owner shares each by name, and nothing else
    /// about the desktop is visible. The owner has switched injection on for the
    /// program's own namespace, and ends the grant itself. That namespace must
    /// have a number of its own: one that an X group uses would give the group's
    /// XTEST and this program the same switch.
    pub fn admit_host(
        &mut self,
        driver: ClientAdmissionContext,
        deadline: Instant,
        stream: UnixStream,
    ) -> io::Result<Grant> {
        let mut peers = self.0.export().peers.values();
        if peers.any(|p| p.slot.is_some() && matches!(p.scope, Scope::Shared(_))) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        self.grant(
            driver,
            NamespaceProfile::ClassicShared,
            driver.namespace.id,
            deadline,
            stream,
            Scope::Shared(BTreeSet::new()),
            None,
        )
    }

    /// Give a host program one more window, until the window or the grant ends.
    /// Only a native one: an ordinary window belongs to a namespace grant, and an
    /// output to a signed one. The program's own switch is what allows its input.
    /// The switch of the window's namespace is for confined drivers there.
    pub fn share(&mut self, grant: Grant, window: Window) -> Result<(), Errno> {
        let f = self.0.export_mut();
        if !f.windows.contains_key(&window) {
            return Err(Errno::ENOENT);
        }
        if !f.native.contains(&window) {
            return Err(Errno::EACCES);
        }
        if f.taken(window) {
            return Err(Errno(16));
        }
        let peer = f.peers.get_mut(&grant.connection).ok_or(Errno::ESTALE)?;
        if peer.grant != grant || !peer.live() {
            return Err(Errno::ESTALE);
        }
        let Scope::Shared(windows) = &mut peer.scope else {
            return Err(Errno::EACCES);
        };
        windows.insert(window);
        Ok(())
    }

    /// What follows the window's name in `windows`, which only a host program has.
    /// It is part of one line.
    pub fn describe(&mut self, window: Window, about: String) -> Result<(), Errno> {
        let f = self.0.export_mut();
        if !f.windows.contains_key(&window) {
            return Err(Errno::ENOENT);
        }
        if about.chars().any(char::is_control) {
            return Err(Errno::EINVAL);
        }
        f.about.insert(window, about);
        Ok(())
    }

    /// Give a host program the files `act` and `capture` as well. Call it before the first turn
    /// after its admission, so that the program sees one root.
    pub fn allow_acts(&mut self, grant: Grant) -> Result<(), Errno> {
        let peer = self.0.export_mut().peers.get_mut(&grant.connection);
        let peer = peer.filter(|p| p.grant == grant && p.launch.is_some());
        let peer = peer.ok_or(Errno::ESTALE)?;
        peer.act = Some(files::Launch::default());
        peer.capture = Some(files::Launch::default());
        Ok(())
    }

    /// As `take_launch`, for what a host program writes to `act`.
    pub fn take_act(&mut self) -> Option<(Grant, String)> {
        self.take(|p| p.act.as_mut())
    }

    /// Something waits for `take_act`.
    pub fn act_asked(&self) -> bool {
        let mut peers = self.0.export().peers.values();
        peers.any(|p| matches!(p.act, Some(files::Launch::Asked(..))))
    }

    /// The answer to what `take_act` gave.
    pub fn acted(&mut self, grant: Grant, result: Launched) {
        let peer = self.0.export_mut().peers.get_mut(&grant.connection);
        let peer = peer.filter(|p| p.grant == grant);
        if let Some(act) = peer.and_then(|p| p.act.as_mut()) {
            act.finish(result);
        }
    }

    /// As `take_launch`, for the screen that a host program writes to `capture`.
    pub fn take_capture(&mut self) -> Option<(Grant, String)> {
        self.take(|p| p.capture.as_mut())
    }

    /// The answer to what `take_capture` gave.
    pub fn captured(&mut self, grant: Grant, result: Launched) {
        let peer = self.0.export_mut().peers.get_mut(&grant.connection);
        let peer = peer.filter(|p| p.grant == grant);
        if let Some(capture) = peer.and_then(|p| p.capture.as_mut()) {
            capture.finish(result);
        }
    }

    /// The application that a host program asks for, while its input would be
    /// served too. It is told nothing until `launched`, and can ask for no other
    /// before that.
    pub fn take_launch(&mut self) -> Option<(Grant, String)> {
        self.take(|p| p.launch.as_mut())
    }

    fn take(
        &mut self,
        file: impl Fn(&mut Peer) -> Option<&mut files::Launch>,
    ) -> Option<(Grant, String)> {
        let f = self.0.export_mut();
        let active = f.active;
        let mut peers = f.peers.values_mut();
        peers.find_map(|p| {
            if !active || file(p).is_none() || !p.live() || !p.connected() {
                return None;
            }
            Some((p.grant, file(p)?.take()?))
        })
    }

    /// Ask right before doing what one of the three gave: the grant
    /// can have ended since.
    pub fn may_launch(&self, grant: Grant) -> bool {
        let f = self.0.export();
        let peer = f.peers.get(&grant.connection);
        f.active
            && peer.is_some_and(|p| {
                p.grant == grant && p.launch.is_some() && p.live() && p.connected()
            })
    }

    pub fn launched(&mut self, grant: Grant, result: Launched) {
        let peer = self.0.export_mut().peers.get_mut(&grant.connection);
        if let Some(launch) = peer
            .filter(|p| p.grant == grant)
            .and_then(|p| p.launch.as_mut())
        {
            launch.finish(result);
        }
    }

    /// As `admit`, for a signed permission to one window. The grant never
    /// widens to a sibling or a replacement and ends with the fence.
    pub fn admit_window(
        &mut self,
        driver: ClientAdmissionContext,
        namespace: NamespaceId,
        window: Window,
        deadline: Instant,
        stream: UnixStream,
        fence: Box<dyn DriverFence>,
    ) -> io::Result<Grant> {
        let mut live = false;
        fence.with_live(&mut || live = true);
        let f = self.0.export();
        let target = f.windows.get(&window);
        if f.taken(window) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if !live
            || driver.namespace.id == namespace
            || target.is_none_or(|t| t.application.namespace.id != namespace)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.grant(
            driver,
            NamespaceProfile::Confined,
            namespace,
            deadline,
            stream,
            Scope::Window(window),
            Some(fence),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn grant(
        &mut self,
        driver: ClientAdmissionContext,
        profile: NamespaceProfile,
        namespace: NamespaceId,
        deadline: Instant,
        stream: UnixStream,
        scope: Scope,
        fence: Option<Box<dyn DriverFence>>,
    ) -> io::Result<Grant> {
        let f = self.0.export();
        if !driver.is_valid()
            || driver.namespace.profile != profile
            || driver.auth_provenance.session_generation != f.session
            || f.peers
                .values()
                .any(|p| p.live() && p.grant.driver == driver.client_id)
            || !f.active
            || deadline <= Instant::now()
            || f.peers.len() == INJECTORS
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (seat, session, unread) = (f.seat, f.session, f.paused);
        let slot = f
            .injection
            .switch(namespace)
            .and_then(|s| s.reserve(seat, namespace))
            .ok_or(io::ErrorKind::PermissionDenied)?;
        let transport = stream.try_clone()?;
        let generation = NEXT_GRANT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| io::Error::other("driver grant generation exhausted"))?;
        let id = self.0.adopt(stream).map_err(|e| e.error)?;
        let grant = Grant {
            connection: id,
            seat,
            session,
            driver: driver.client_id,
            namespace,
            generation,
        };
        let launch = matches!(scope, Scope::Shared(_)).then(files::Launch::default);
        self.0.export_mut().peers.insert(
            id,
            Peer {
                transport,
                grant,
                scope,
                launch,
                act: None,
                capture: None,
                fence,
                deadline,
                attached: false,
                slot: Some(slot),
                cell: None,
                sequence: 0,
                unread,
            },
        );
        Ok(grant)
    }

    pub fn revoke(&mut self, grant: Grant) {
        let id = grant.connection;
        let f = self.0.export_mut();
        if f.peers.get(&id).is_some_and(|p| p.grant == grant) {
            f.revoke(id);
        }
    }

    /// Retire the grant and its transport when the owner has consumed the final result.
    pub fn close_grant(&mut self, grant: Grant) -> io::Result<()> {
        self.revoke(grant);
        if let Some(peer) = self.0.export().peers.get(&grant.connection)
            && peer.grant == grant
        {
            peer.transport.shutdown(std::net::Shutdown::Both)?;
        }
        Ok(())
    }

    /// Whether any grant is left.
    pub fn admitted(&self) -> bool {
        self.0.export().peers.values().any(|p| p.slot.is_some())
    }

    pub fn deadline(&self) -> Option<Instant> {
        let f = self.0.export();
        f.peers
            .values()
            .filter(|p| p.slot.is_some())
            .map(|p| p.deadline)
            .chain(f.pending.front().map(|p| p.deadline))
            .min()
    }

    /// Compare an owner-approved record with the queue front without disclosing
    /// the waiting event. Normal target, grant and presentation checks still
    /// apply at commit. The owner must not service the queue between the two.
    pub fn pending_matches(&self, grant: Grant, window: Window, bytes: &[u8]) -> bool {
        let files = self.0.export();
        let (Some(pending), Some(expected)) = (files.pending.front(), Transition::decode(bytes))
        else {
            return false;
        };
        let request = &pending.route.request;
        pending.window == window
            && files
                .peers
                .get(&pending.connection)
                .is_some_and(|peer| peer.grant == grant)
            && request.kind == expected.kind
            && request.local_position
                == Point {
                    x: expected.x.into(),
                    y: expected.y.into(),
                }
    }

    /// Whose event is next, for the owner to find its frontend.
    pub fn pending_window(&self) -> Option<Window> {
        self.0.export().pending.front().map(|p| p.window)
    }

    /// What a driver writes ends the owner's wait on these.
    pub fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(rustix::event::PollFd<'a>)) {
        self.0.visit_poll_fds(visit);
    }

    /// Keep the owner runnable while any delivery still needs a decision.
    pub fn pending(&self) -> bool {
        let f = self.0.export();
        !f.pending.is_empty() || f.outputs.keys().any(|w| f.delivery.cleanup_pending(*w))
    }

    pub fn turn(&mut self) -> io::Result<()> {
        self.0.export_mut().advance(Instant::now());
        self.0.turn(Some(Duration::ZERO))?;
        self.0.flush().map(|_| ())
    }

    pub fn journal(&self) -> (u64, impl Iterator<Item = &JournalEntry>) {
        let f = self.0.export();
        (f.overwritten, f.journal.iter())
    }
}
