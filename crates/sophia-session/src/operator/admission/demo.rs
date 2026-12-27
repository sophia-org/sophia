//! One fixed sequence for one native demo window, the only window permission
//! that a personal desktop admits.
use super::*;
use sophia_9p_authority::driver::{
    DriverService, Grant, Outcome, Presented, Target, Transition, Window,
};
use sophia_protocol::{ClientAdmissionId, InputEventKind, Point, Rect, RoutedInputRequest, SeatId};

pub const MAX_DEMO_LEASE: Duration = Duration::from_secs(60);
/// For the driver to read the result of its last step.
const LAST_RESULT: Duration = Duration::from_secs(1);

/// The name of a launch recipe, padded with zeroes, which no name contains.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecipeName([u8; 64]);

impl RecipeName {
    pub fn new(name: &str) -> Option<Self> {
        let mut bytes = [0; 64];
        sophia_config::namespace_policy::valid_recipe_name(name)
            .then(|| bytes[..name.len()].copy_from_slice(name.as_bytes()))?;
        Some(Self(bytes))
    }

    pub fn as_str(&self) -> &str {
        let end = self.0.iter().position(|b| *b == 0).unwrap_or(64);
        std::str::from_utf8(&self.0[..end]).expect("checked by new")
    }

    pub(super) fn bytes(&self) -> &[u8; 64] {
        &self.0
    }
}

/// What the owner approves besides the window itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DemoSteps {
    /// Under which Session launched the application.
    pub recipe: RecipeName,
    pub application: ClientAdmissionId,
    /// The window's size at approval. The click means nothing at another one.
    pub size: (i32, i32),
    /// Window-local, inside `size`.
    pub click: (i32, i32),
}

impl DemoSteps {
    pub(super) fn valid(self, lease_ms: u64) -> bool {
        self.application.is_valid()
            && (0..self.size.0).contains(&self.click.0)
            && (0..self.size.1).contains(&self.click.1)
            && Duration::from_millis(lease_ms) <= MAX_DEMO_LEASE
    }

    /// The whole input, in order, as the driver file takes it: Space, Backspace
    /// and the left button, each down and up.
    pub fn records(self) -> [[u8; 16]; 6] {
        const KEY: u8 = 1;
        const BUTTON: u8 = 2;
        [
            (KEY, 57, 1),
            (KEY, 57, 0),
            (KEY, 14, 1),
            (KEY, 14, 0),
            (BUTTON, 272, 1),
            (BUTTON, 272, 0),
        ]
        .map(|(kind, code, pressed): (u8, u32, u8)| {
            let (x, y) = if kind == BUTTON { self.click } else { (0, 0) };
            let mut record = [0; 16];
            record[..4].copy_from_slice(&[16, 0, kind, pressed]);
            record[4..8].copy_from_slice(&code.to_le_bytes());
            record[8..12].copy_from_slice(&x.to_le_bytes());
            record[12..].copy_from_slice(&y.to_le_bytes());
            record
        })
    }
}

/// The approved steps on their way to the window.
pub struct DemoInput {
    grant: Grant,
    window: Window,
    target: Target,
    seat: SeatId,
    steps: DemoSteps,
    next: usize,
    ends: Option<Instant>,
}

impl DemoInput {
    pub(crate) fn new(
        grant: Grant,
        window: Window,
        target: Target,
        seat: SeatId,
        steps: DemoSteps,
    ) -> Self {
        Self {
            grant,
            window,
            target,
            seat,
            steps,
            next: 0,
            ends: None,
        }
    }

    /// When the owner has to turn this again, even if nothing happens.
    pub fn deadline(&self, service: &DriverService) -> Option<Instant> {
        self.ends.into_iter().chain(service.deadline()).min()
    }

    /// At most one step. False is final, and whatever the driver still held was
    /// sent up before. Without a scene, as on physical input or a lock, it ends.
    /// The scene comes with the part of its screen that no notice covers.
    /// `accepts` is the window's answer in this turn. It holds back a press only:
    /// the driver's own key makes it false until the release.
    pub fn turn(
        &mut self,
        service: &mut DriverService,
        scene: Option<(&DriverScene<'_>, Rect)>,
        accepts: bool,
        send: &mut dyn FnMut(Transition),
    ) -> bool {
        let live = scene.is_some_and(|(scene, clear)| {
            let size = self.steps.size;
            self.step(service, &View { scene, clear, size }, accepts, send)
        });
        if !live {
            service.revoke(self.grant);
        }
        while let Some(owed) = service.next_event(self.window) {
            send(owed);
        }
        live
    }

    fn step(
        &mut self,
        service: &mut DriverService,
        view: &View<'_>,
        accepts: bool,
        send: &mut dyn FnMut(Transition),
    ) -> bool {
        // The turn also ends a grant whose time, lease or driver has gone.
        if service.turn().is_err()
            || service.deadline().is_none()
            || self.ends.is_some_and(|ends| Instant::now() >= ends)
            || view.keyboard(self.seat) != Some(self.target)
        {
            return false;
        }
        if !service.pending() {
            return true;
        }
        let records = self.steps.records();
        let expected = records.get(self.next);
        if !expected.is_some_and(|r| service.pending_matches(self.grant, self.window, r)) {
            return false;
        }
        let outcome = service.commit_native(view, self.window, self.target, |event| {
            let press = matches!(
                event.kind,
                InputEventKind::Key { pressed: true, .. }
                    | InputEventKind::PointerButton { pressed: true, .. }
            );
            if press && !accepts {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            send(event);
            Ok(())
        });
        if outcome == Some(Outcome::Applied) {
            self.next += 1;
            self.ends = (self.next == records.len()).then(|| Instant::now() + LAST_RESULT);
        }
        matches!(outcome, None | Some(Outcome::Applied))
    }
}

/// The scene as these steps may use it: the window has its approved size, and
/// a click is not under a notice, which no projection lists.
struct View<'a> {
    scene: &'a DriverScene<'a>,
    clear: Rect,
    size: (i32, i32),
}

impl Presented for View<'_> {
    fn keyboard(&self, seat: SeatId) -> Option<Target> {
        let target = self.scene.keyboard(seat)?;
        let place = self.scene.place(target)?;
        ((place.width, place.height) == self.size).then_some(target)
    }

    fn protected(&self, target: Target, kind: InputEventKind) -> bool {
        self.scene.protected(target, kind)
    }

    fn pointer(
        &self,
        target: Target,
        request: &RoutedInputRequest,
        captured: bool,
    ) -> Option<Point> {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.clear;
        self.keyboard(request.seat).filter(|t| *t == target)?;
        self.scene
            .pointer(target, request, captured)
            .filter(|at| (f64::from(x)..f64::from(x) + f64::from(width)).contains(&at.x))
            .filter(|at| (f64::from(y)..f64::from(y) + f64::from(height)).contains(&at.y))
    }
}
