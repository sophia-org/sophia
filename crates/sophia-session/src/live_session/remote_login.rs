//! One operation on a dedicated post-PAM login. Admission is separate from
//! both the ordinary Assistant and the authenticator which unlocks this seat.
use super::*;
use crate::operator::{
    AuthenticatedSeat, DriverScene, OperatorDisplay, Progress, RemoteStartup,
    remote::{
        self, Cover,
        registered::{Confirmation, Registration, Selection},
    },
};
use crate::session_lock::{SessionLockPhase, SessionLockState};
use sophia_backend_live::{LiveLockedOffscreen, LivePresentedInputProjection, LiveSessionNotice};
use sophia_factotum::{client::SessionClient, operator::Purpose};
use sophia_protocol::{ControlCatalog, InputEventKind, InputEventPacket};
use sophia_x_authority::XOffscreenWindows;
use std::{
    collections::BTreeSet, fs::File, io, num::NonZeroU64, os::fd::OwnedFd, sync::mpsc::Receiver,
};

mod admission;
mod agent;
use agent::Agent;
mod exchange;
#[cfg(all(test, feature = "operator-trial"))]
#[path = "../../tests/support/operator_remote_login.rs"]
mod tests;
use exchange::{Exchange, Response};

type ResultBox<T> = Result<T, Box<dyn std::error::Error>>;

fn denied() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

pub fn run_remote_session(args: &[String], input: OwnedFd) -> ResultBox<()> {
    let entry = RemoteStartup::receive(input)?;
    run_session(
        args,
        &mut crate::diagnostics::SessionRunStage::Startup,
        SessionEntry::Remote(Box::new(entry)),
        LiveMetadataBroker::start,
    )
}

pub(super) fn validate(entry: &RemoteStartup, c: &PersistentXtermSessionConfig) -> ResultBox<()> {
    if !c.native_scanout
        || (c.input_seat.is_none() && c.input_devices.is_empty())
        || c.factotum
            .as_ref()
            .is_none_or(|f| f.user != entry.user || f.pam_service != "sophia-lock")
        || c.development_seat.is_some()
        || c.lock_provider.is_some()
        || c.admit_xtest
        || c.inject_session_lock
        || c.inject_text.is_some()
        || c.expect_physical_text.is_some()
        || c.expect_physical_pointer
        || c.namespace_profile != NamespaceProfile::Confined
        || c.control_access == sophia_config::DesktopControlAccess::HostAdmin
        || c.inspection_access == sophia_config::DesktopInspectionAccess::HostAdmin
        || c.wm_process.is_none()
    {
        return Err(
            "remote review requires a confined native login and an independent lock".into(),
        );
    }
    Ok(())
}

pub(super) struct Owner {
    admission: Admission,
    node: File,
    windows: Option<XOffscreenWindows>,
    active: Option<Active>,
    checkpoint: Receiver<Box<AuthenticatedSeat>>,
    _verifier: Option<lock_authenticator::FactotumProcess>,
}

struct Admission {
    step: Step,
    keyboard: Option<Confirmation>,
    exchange: Exchange,
    selection: Selection,
    agent: Option<Agent>,
    user: String,
    identity: Option<(NonZeroU64, NonZeroU64, u64)>,
    installed: bool,
    input_epoch: Option<u64>,
}

enum Step {
    Waiting(Registration, Option<Box<SessionClient>>),
    Enroll(Registration, Instant),
    Signing(Registration, Instant, Option<u64>),
    Confirm(Registration, crate::operator::Principal),
    Acknowledging(Registration, Instant),
    Review(Box<remote::Review<'static>>),
    Armed(Box<remote::Approval<'static>>, BTreeSet<(DeviceId, u32)>),
    Connecting(Box<remote::Approval<'static>>, Cover),
    Verify(Box<remote::Attempt<'static>>),
    Presenting(Box<remote::Attempt<'static>>, LiveSessionNotice),
    Active,
    Ended,
}

struct Active {
    holder: remote::Offscreen<'static>,
    view: remote::View,
    pixels: LiveLockedOffscreen,
    projection: Option<LivePresentedInputProjection>,
    dirty: bool,
}

/// Only the native owner can supply these observations, after draining input.
pub(super) struct Turn<'a> {
    pub lock: &'a SessionLockState,
    pub catalog: &'a ControlCatalog,
    pub topology: NonZeroU64,
    pub owner: NonZeroU64,
    pub cover: Option<Cover>,
    pub seat: SeatId,
    pub applied_epoch: u64,
    pub routes: &'a AuthorityClientSurfaceRoutes,
    pub focus: &'a sophia_engine::InputFocusState,
}

impl Owner {
    pub(super) fn new(
        startup: RemoteStartup,
        launches: &mut crate::launch_authentication::LaunchCoordinator,
        lock_service: &SessionFactotum,
        wake: sophia_wake::Notifier,
        namespace: Option<u64>,
        bubblewrap: &std::path::Path,
    ) -> ResultBox<Box<Self>> {
        let (verifier, pam, purpose) = if startup.resume() {
            let mut service = lock_service.clone();
            service.pam_service = "sophia-remote".into();
            let (agent, client) =
                service.connect(Duration::from_secs(3), Some(Duration::from_secs(30)))?;
            (Some(agent), Some(Box::new(client)), Purpose::Admit)
        } else {
            (None, None, Purpose::Enroll)
        };
        let user = startup.user.clone();
        let selection = startup.selection;
        let agent = match (selection.agent, namespace) {
            (Some(pins), Some(id)) if pins.namespace.get() == id => {
                Some(Agent::launch(launches, pins, bubblewrap)?)
            }
            (None, None) => None,
            _ => return Err(denied().into()),
        };
        let intent = remote::pair::Intent {
            selection,
            resume: startup.resume(),
        };
        let client = agent.as_ref().map(|a| a.wire.try_clone()).transpose()?;
        let (seat, node, channel) = startup.open(launches)?;
        seat.set_owner_wake(wake.clone());
        let (registration, checkpoint) = Registration::new(seat)?;
        Ok(Box::new(Self {
            admission: Admission {
                step: Step::Waiting(registration, pam),
                keyboard: None,
                exchange: Exchange::new(channel, purpose, wake, intent, client)?,
                agent,
                selection,
                user,
                identity: None,
                installed: false,
                input_epoch: None,
            },
            _verifier: verifier,
            node,
            windows: None,
            active: None,
            checkpoint,
        }))
    }

    pub(super) fn select_keyboard(
        &mut self,
        seat: SeatId,
        inventory: &[sophia_backend_live::NativeLibinputDeviceRecord],
        resolve: impl FnOnce(&File) -> Vec<DeviceId>,
    ) -> io::Result<()> {
        self.admission.keyboard = Some(Confirmation::new(seat, &resolve(&self.node), inventory)?);
        Ok(())
    }

    pub(super) fn attach(&mut self, windows: XOffscreenWindows) {
        self.windows = Some(windows);
    }

    pub(super) fn armed(&self) -> bool {
        matches!(self.admission.step, Step::Armed(..)) && self.admission.input_epoch.is_none()
    }

    pub(super) fn lock_started(&mut self, epoch: u64) {
        self.admission.input_epoch = Some(epoch);
    }

    pub(super) fn waiting(&self) -> bool {
        matches!(self.admission.step, Step::Waiting(..))
    }

    pub(super) fn needs_service(&self) -> bool {
        self.active.is_some() || matches!(self.admission.step, Step::Signing(..) | Step::Verify(_))
    }

    pub(super) fn produced(&mut self) {
        if let Some(active) = &mut self.active {
            active.dirty = true;
        }
    }

    pub(super) fn stop(&mut self) {
        self.admission.step = Step::Ended;
        self.admission.exchange.cancel();
        if let Some(agent) = &self.admission.agent {
            agent.disconnect();
        }
        self.drain();
    }

    // A contended release outlives the input epoch, cover and relay.
    pub(super) fn drain(&mut self) {
        if matches!(self.admission.step, Step::Ended)
            && self
                .active
                .as_mut()
                .is_some_and(|active| active.holder.stop())
        {
            self.active = None;
        }
    }

    pub(super) fn finish(mut self: Box<Self>) -> io::Result<()> {
        self.stop();
        self.checkpoint
            .try_recv()
            .map_err(|_| denied())?
            .finish_session()
    }

    pub(super) fn preempt(
        &mut self,
        held: &mut BTreeSet<(DeviceId, u32)>,
        events: &mut Vec<InputEventPacket>,
    ) {
        if events.is_empty() || matches!(self.admission.step, Step::Ended) {
            return;
        }
        if let Some(active) = &mut self.active {
            active.holder.preempt(held, events);
        } else if self.admission.local_input(held, events) {
            return;
        }
        self.stop();
    }

    /// A remote failure cannot take the local lock or its input path down.
    pub(super) fn turn(&mut self, display: &mut NativeOperatorDisplay<'_>, turn: Option<Turn<'_>>) {
        if !matches!(self.admission.step, Step::Ended) {
            match turn {
                Some(ctx) => {
                    if self.progress(display, ctx).is_err() {
                        self.stop();
                    }
                }
                None if self.waiting() => (),
                None => self.stop(),
            }
        }
        if matches!(self.admission.step, Step::Ended)
            && self.admission.installed
            && display.set_notice(None).is_ok()
        {
            self.admission.installed = false;
        }
    }

    fn progress(
        &mut self,
        display: &mut NativeOperatorDisplay<'_>,
        ctx: Turn<'_>,
    ) -> io::Result<()> {
        if let Some(agent) = &mut self.admission.agent {
            agent.check()?;
        }
        let generation = ctx.catalog.generation;
        if self.waiting() && display.runtime.locked_offscreen_output().is_none() {
            return Err(denied());
        }
        let identity = (ctx.topology, ctx.owner, generation);
        if *self.admission.identity.get_or_insert(identity) != identity {
            return Err(denied());
        }
        if let Some(active) = &mut self.active {
            if Some(ctx.applied_epoch) != self.admission.input_epoch {
                return Err(denied());
            }
            return active.turn(display, ctx);
        }
        let Some((attempt, notice)) =
            self.admission
                .advance(display, ctx.lock, ctx.catalog, ctx.cover)?
        else {
            return Ok(());
        };
        let cover = ctx.cover.ok_or_else(denied)?;
        if Some(ctx.applied_epoch) != self.admission.input_epoch {
            return Err(denied());
        }
        let pixels = display
            .runtime
            .begin_locked_offscreen(display.native, &notice, ctx.owner.get(), cover.presented)
            .ok_or_else(denied)?;
        let receipt = display.presented().ok_or_else(denied)?;
        let recipient = self.admission.agent.as_ref().map(|a| &a.wire);
        let (mut holder, streams) = attempt.open(
            ctx.lock,
            cover,
            generation,
            receipt,
            (ctx.seat, DeviceId::from_raw(99)),
            recipient,
        )?;
        let view = match (&streams, recipient) {
            (None, Some(_)) => holder.view(None)?,
            (Some(_), None) => holder.view(Some((
                self.windows.take().ok_or_else(denied)?,
                ctx.applied_epoch,
            )))?,
            _ => return Err(denied()),
        };
        self.admission.exchange.finish(streams)?;
        self.active = Some(Active {
            holder,
            view,
            pixels,
            projection: None,
            dirty: true,
        });
        Ok(())
    }
}

impl Active {
    fn turn(&mut self, display: &mut NativeOperatorDisplay<'_>, ctx: Turn<'_>) -> io::Result<()> {
        self.holder
            .turn(ctx.lock, ctx.cover, ctx.catalog.generation, |control| {
                use sophia_backend_live::LiveLockedOffscreenRefusal::{Ended, Unavailable};
                let result = if self.dirty {
                    display
                        .runtime
                        .compose_locked_offscreen(display.native, display.scene, &mut self.pixels)
                        .map(Some)
                } else {
                    display
                        .runtime
                        .check_locked_offscreen(display.native, &mut self.pixels)
                        .map(|()| None)
                };
                let frame = match result {
                    Ok(Some(frame)) => {
                        self.projection = Some(frame.projection);
                        self.dirty = false;
                        Some(frame.image)
                    }
                    Ok(None) => None,
                    Err(Unavailable(_)) => {
                        self.dirty = true;
                        return control.pump();
                    }
                    Err(Ended) => return Err(denied()),
                };
                // The owner excludes application grabs before constructing Turn.
                self.view
                    .turn(
                        control,
                        ctx.topology,
                        DriverScene {
                            routes: ctx.routes,
                            focused: ctx.focus,
                            committed: display.runtime.committed_surfaces(),
                            head: self.projection.as_ref().ok_or_else(denied)?,
                            keyboard_grab: None,
                            pointer_grab: None,
                            shared_groups: false,
                        },
                        frame.as_ref(),
                    )
                    .map(drop)
            })
    }
}
