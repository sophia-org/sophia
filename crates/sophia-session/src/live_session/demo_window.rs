//! The demo permission on Session's owner loop: which window it is for, what of
//! the desktop it may use now, and the way of its steps to the seat's input.
use super::*;
use crate::namespace_launch::native_windows::NativeWindows;
use crate::operator::{DemoInput, DriverScene, RecipeName, WindowGrant, WindowInput};
use sophia_9p_authority::driver::{DriverService, Target, Transition, Window};
use sophia_backend_live::{LivePresentedInputProjection, LiveSessionNotice};
use sophia_protocol::{
    AuthorityRoutedInputOrigin, ClientAdmissionContext, OutputId, RoutedInputRequest,
};
use std::{num::NonZeroU64, os::unix::net::UnixStream};

const DEVICE: DeviceId = DeviceId::from_raw(SESSION_DEMO_DEVICE_RAW);
const STEP_LIMIT: Duration = Duration::from_secs(2);

/// The desktop of this turn. The owner has none to give during a lock or without
/// a visible grant, nor when input has just arrived.
pub(super) struct DemoDesktop<'a> {
    pub routes: &'a AuthorityClientSurfaceRoutes,
    pub focused: &'a InputFocusState,
    pub committed: &'a [CommittedSurfaceState],
    pub heads: &'a [LivePresentedInputProjection],
    pub viewports: &'a [(OutputId, Rect)],
    pub leases: &'a ApplicationRouteLeaseState,
}

impl DemoDesktop<'_> {
    /// The one screen that shows all of the window, as input may use it now.
    pub(super) fn driver(&self, seat: SeatId, surface: SurfaceId) -> Option<DriverScene<'_>> {
        Some(DriverScene {
            routes: self.routes,
            focused: self.focused,
            committed: self.committed,
            head: DriverScene::showing(self.heads, self.viewports, surface)?,
            // Native windows have none, and an X client's cannot hold their keys.
            keyboard_grab: None,
            pointer_grab: self.leases.lease(seat).map(|lease| lease.target_surface),
            shared_groups: true,
        })
    }

    /// With the part of the window's screen below the line that says what runs.
    fn scene(&self, seat: SeatId, surface: SurfaceId) -> Option<(DriverScene<'_>, Rect)> {
        let scene = self.driver(seat, surface)?;
        let (_, screen) = self
            .viewports
            .iter()
            .find(|(id, _)| *id == scene.head.output)?;
        let line = LiveSessionNotice::height(1);
        let clear = Rect {
            y: screen.y + line,
            height: screen.height - line,
            ..*screen
        };
        Some((scene, clear))
    }
}

pub(super) struct DemoWindow {
    pub(super) service: DriverService,
    started: Instant,
    driver: ClientAdmissionContext,
    recipe: RecipeName,
    /// The only window that fits, as of the last turn.
    fits: Option<Target>,
    pub(super) offered: Option<(Window, Target)>,
    pub(super) running: Option<DemoInput>,
}

impl DemoWindow {
    pub(super) fn new(
        seat: SeatId,
        driver: ClientAdmissionContext,
        recipe: RecipeName,
    ) -> std::io::Result<Self> {
        let session = driver.auth_provenance.session_generation;
        let mut service = DriverService::new(seat, DEVICE, session, 1, STEP_LIMIT)?;
        service.set_active(true);
        Ok(Self {
            service,
            started: Instant::now(),
            driver,
            recipe,
            fits: None,
            offered: None,
            running: None,
        })
    }

    /// The window that a review may name now. Each has its own handle, and an
    /// earlier one is void from here on.
    pub(super) fn offer(&mut self) -> Option<WindowInput> {
        self.withdraw();
        let target = self.fits?;
        let namespace = target.application.namespace.id;
        self.service.allow(namespace, true).ok()?;
        let window = self.service.register_native(target).ok()?;
        self.offered = Some((window, target));
        Some(WindowInput {
            application_session: NonZeroU64::new(self.driver.auth_provenance.session_generation)?,
            seat: self.service.seat(),
            window,
            namespace,
            driver: self.driver.client_id,
            driver_namespace: self.driver.namespace.id,
            demo: Some(target.application.client_id),
        })
    }

    /// Ends whatever the window was offered for. Nothing is sent to it.
    fn withdraw(&mut self) {
        self.running = None;
        if let Some((window, _)) = self.offered.take() {
            self.service.retire(window);
        }
    }

    pub(super) fn open(
        &mut self,
        grant: WindowGrant,
        windows: &NativeWindows,
    ) -> std::io::Result<UnixStream> {
        let (demo, stream) = grant.open_demo(&mut self.service, windows, self.driver)?;
        self.running = Some(demo);
        Ok(stream)
    }

    /// False once nothing runs any more. Without a desktop it ends here, and what
    /// is still down comes up: call it so before physical input is routed.
    pub(super) fn turn(
        &mut self,
        windows: &NativeWindows,
        desktop: Option<&DemoDesktop<'_>>,
        input: &impl RoutedInputIngress,
    ) -> bool {
        self.fits = windows.only(self.recipe.as_str());
        let (Some(demo), Some((_, target))) = (&mut self.running, self.offered) else {
            return false;
        };
        // A window that has gone holds nothing, and its events are nobody's.
        if windows.recipe(target).is_none() {
            self.withdraw();
            return false;
        }
        let seat = self.service.seat();
        let scene = desktop.and_then(|desktop| desktop.scene(seat, target.surface));
        let time_msec = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let mut send = |event: Transition| {
            // Taken by the native window, which was there a moment ago.
            let _ = input.try_send(AuthorityRoutedInput {
                request: RoutedInputRequest {
                    // Those of the seat's own events start at 1.
                    serial: 0,
                    seat,
                    device: DEVICE,
                    time_msec,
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
            });
        };
        let accepts = input.accepts(target.surface);
        let scene = scene.as_ref().map(|(scene, clear)| (scene, *clear));
        let live = demo.turn(&mut self.service, scene, accepts, &mut send);
        if !live {
            self.withdraw();
        }
        live
    }
}
