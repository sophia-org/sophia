//! A test owner drives both streams under one takeover and revocation fence.
use super::window::Fence;
use super::*;
use sophia_9p_authority::desktop::{Frame, Request as Input, Service, View};
use sophia_9p_authority::driver::{
    DesktopMailbox, DriverFence, Outcome, Presented, Target, Transition,
};
use sophia_protocol::{
    AuthorityRoutedInput, AuthorityRoutedInputMode, AuthorityRoutedInputOrigin, DeviceId,
    InputEventKind, InputEventPacket, Point, RoutedInputRequest, SeatId,
};

#[must_use]
pub struct DesktopGrant {
    pub(super) access: DesktopAccess,
    pub(super) generation: NonZeroU64,
    pub(super) deadline: Instant,
    pub(super) fence: Fence,
}

pub struct DesktopStreams {
    pub input: Option<UnixStream>,
    pub frames: Option<UnixStream>,
}

#[cfg(feature = "operator-trial")]
pub(crate) struct LaunchControl {
    fence: Fence,
    service: Service,
    preparing: bool,
}

#[cfg(feature = "operator-trial")]
impl LaunchControl {
    /// Only the test owner can create or advance the pending child. This guard
    /// also covers polling the pre-exec gate, not just taking the request.
    pub(crate) fn turn(
        &mut self,
        mut advance: impl FnMut() -> Option<sophia_9p_authority::desktop::LaunchOutcome>,
    ) -> io::Result<()> {
        let mut result = Err(denied());
        self.fence.with_live(&mut || {
            result = self.service.pump().and_then(|()| {
                self.preparing |= self.service.claim_launch();
                if self.preparing
                    && let Some(outcome) = advance()
                {
                    self.preparing = false;
                    self.service.finish_launch(outcome)?;
                }
                Ok(())
            });
        });
        if result.is_err() {
            self.fence.revoke();
        }
        result
    }
}

pub struct DesktopControl {
    fence: Fence,
    service: Option<Service>,
    mailbox: DesktopMailbox,
    seat: SeatId,
    device: DeviceId,
    started: Instant,
}

impl DesktopGrant {
    #[cfg(feature = "operator-trial")]
    pub(crate) fn open_launch(self) -> io::Result<(LaunchControl, UnixStream)> {
        if self.access != DesktopAccess::LaunchWitness {
            return Err(denied());
        }
        let mut live = false;
        self.fence.with_live(&mut || live = true);
        if !live {
            return Err(denied());
        }
        let (server, client) = UnixStream::pair()?;
        let service = Service::launch(self.generation.get(), self.deadline, server)?;
        Ok((
            LaunchControl {
                fence: self.fence,
                service,
                preparing: false,
            },
            client,
        ))
    }
    #[cfg(feature = "operator-trial")]
    pub(crate) fn generation(&self) -> NonZeroU64 {
        self.generation
    }

    pub fn open(
        self,
        topology: u64,
        seat: SeatId,
        device: DeviceId,
    ) -> io::Result<(DesktopControl, DesktopStreams)> {
        if self.access == DesktopAccess::LaunchWitness || !seat.is_valid() || !device.is_valid() {
            return Err(denied());
        }
        let mut live = false;
        self.fence.with_live(&mut || live = true);
        if !live {
            return Err(denied());
        }
        let (input, keys) = self
            .access
            .input()
            .then(UnixStream::pair)
            .transpose()?
            .unzip();
        let (frames, view) = self
            .access
            .pixels()
            .then(UnixStream::pair)
            .transpose()?
            .unzip();
        let service = if self.access == DesktopAccess::Capture {
            Service::capture(
                self.generation.get(),
                self.deadline,
                topology,
                frames.ok_or_else(denied)?,
            )?
        } else {
            Service::new(
                self.generation.get(),
                self.deadline,
                topology,
                input,
                frames,
            )?
        };
        Ok((
            DesktopControl {
                fence: self.fence,
                service: Some(service),
                mailbox: DesktopMailbox::default(),
                seat,
                device,
                started: Instant::now(),
            },
            DesktopStreams {
                input: keys,
                frames: view,
            },
        ))
    }
}

impl DesktopControl {
    fn guarded<T>(
        &mut self,
        mut action: impl FnMut(&mut Service, &mut DesktopMailbox) -> io::Result<T>,
    ) -> io::Result<T> {
        let service = self.service.as_mut().ok_or_else(denied)?;
        let mut result = Err(denied());
        self.fence.with_live(&mut || {
            result = action(service, &mut self.mailbox);
        });
        if result.is_err() {
            self.stop();
        }
        result
    }

    /// Pump each turn. Service physical input before applying any submitted effect.
    pub fn pump(&mut self) -> io::Result<()> {
        self.guarded(|service, _| service.pump())
    }

    /// Supply the matching projection and cursor-free ordinary composition
    /// from the same owner turn. Never pass a lock or review composition.
    pub fn publish(
        &mut self,
        topology: u64,
        head: &sophia_backend_live::LivePresentedInputProjection,
        image: &sophia_renderer_live::LiveCpuComposedFrame,
    ) -> io::Result<()> {
        if !ordinary(head)
            || head.chrome_occlusion.is_some()
            || head.descriptor_occlusion.is_some()
            || !head.tab_occlusions.is_empty()
            || !head.chrome_targets.is_empty()
            || !head.descriptor_targets.is_empty()
            || image.format != sophia_renderer_live::LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888
            || image.size.width <= 0
            || image.size.height <= 0
            || (image.size.width as u32).checked_mul(4) != Some(image.stride)
            || image.bytes.len() > sophia_9p_authority::desktop::MAX_BYTES
            || image.stride.checked_mul(image.size.height as u32) != Some(image.bytes.len() as u32)
        {
            self.stop();
            return Err(denied());
        }
        if self.service.as_ref().is_some_and(Service::capture_complete) {
            return self.guarded(|_, _| Ok(()));
        }
        // XR24 leaves one undefined byte per pixel. Do not export it, even
        // from the direct CPU path where the application owns the buffer.
        let mut pixels = image.bytes.as_ref().clone();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let mut next = Some(Frame {
            view: View {
                topology,
                scene: head.epoch,
                output: head.output.raw(),
            },
            width: image.size.width as u32,
            height: image.size.height as u32,
            pixels: Arc::new(pixels),
        });
        self.guarded(|service, _| service.publish(next.take().ok_or_else(denied)?))
    }

    pub fn resync(&mut self, topology: u64) -> io::Result<()> {
        let elapsed = self.started.elapsed().as_millis() as u64;
        self.guarded(|service, m| {
            if !m.release(elapsed) {
                return Err(denied());
            }
            service.resync(topology)
        })
    }

    /// Call before lock, takeover, review, loss of coverage or an untrusted scene.
    /// Authority ends immediately. Retry on later turns until release delivery drains.
    pub fn stop(&mut self) -> bool {
        self.fence.revoke();
        self.service = None;
        self.mailbox
            .release(self.started.elapsed().as_millis() as u64)
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn drag_motion_pending(&self) -> bool {
        self.mailbox.drag_motion_pending()
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn result_requested(&mut self) -> io::Result<bool> {
        self.guarded(|service, _| {
            service.pump()?;
            service.result_requested()
        })
    }

    /// Bind every destination before processing either stream. Any refusal
    /// binds none of them. Only `WouldBlock` may be tried again.
    #[cfg(any(feature = "operator-trial", feature = "remote-login"))]
    pub(crate) fn bind_x(
        &mut self,
        ingress: sophia_x_authority::XWindowIngress,
        targets: &[Target],
        wrap: impl Fn(
            Box<dyn sophia_9p_authority::driver::WindowOutput>,
        ) -> Box<dyn sophia_9p_authority::driver::WindowOutput>,
    ) -> io::Result<()> {
        let mut outputs = Vec::with_capacity(targets.len());
        for target in targets {
            let out = crate::live_session::window_driver::x_output(*target, ingress.clone())
                .map_err(|e| match e {
                    sophia_9p::Errno::EAGAIN => io::ErrorKind::WouldBlock.into(),
                    _ => denied(),
                })?;
            outputs.push((*target, wrap(out)));
        }
        self.mailbox.bind(outputs).map_err(|_| denied())
    }

    pub fn take(&mut self) -> Option<(Target, Transition)> {
        self.mailbox.take()
    }

    /// The owner supplies the complete set of current, completed projections.
    /// The same owner consumes the event at this decision, before its next turn.
    pub fn commit(&mut self, heads: &[DriverScene<'_>]) -> io::Result<Option<(u64, Outcome)>> {
        if heads.is_empty()
            || heads.len() > sophia_9p_authority::desktop::MAX_OUTPUTS
            || heads.iter().enumerate().any(|(i, s)| {
                !ordinary(s.head)
                    || s.keyboard_grab.is_some()
                    || s.pointer_grab.is_some()
                    || heads[..i]
                        .iter()
                        .any(|prior| prior.head.output == s.head.output)
            })
        {
            self.stop();
            return Err(denied());
        }
        let seat = self.seat;
        let device = self.device;
        let elapsed = self.started.elapsed().as_millis() as u64;
        self.guarded(|service, mailbox| {
            service.input_views(heads.iter().map(|s| (s.head.epoch, s.head.output.raw())))?;
            service.pump()?;
            let result = service.try_commit(|input, serial, deadline| {
                let Some(scene) = heads.iter().find(|s| {
                    s.head.output.raw() == input.view.output && s.head.epoch == input.view.scene
                }) else {
                    return Some(Outcome::EpochChanged);
                };
                if matches!(input.kind, InputEventKind::Key { .. })
                    && heads.iter().filter(|s| s.keyboard(seat).is_some()).count() != 1
                {
                    return Some(Outcome::NotTargetable);
                }
                let Some((target, event)) = resolve(
                    scene,
                    seat,
                    device,
                    elapsed,
                    serial,
                    input,
                    mailbox.captured(),
                ) else {
                    return Some(Outcome::NotTargetable);
                };
                if scene.protected(target, input.kind) {
                    return Some(Outcome::Protected);
                }
                mailbox.deliver(target, event, deadline)
            });
            if result.is_some() {
                mailbox.finish();
            }
            Ok(result)
        })
    }
}

fn resolve(
    scene: &DriverScene<'_>,
    seat: SeatId,
    device: DeviceId,
    time_msec: u64,
    serial: u64,
    input: Input,
    capture: Option<Target>,
) -> Option<(Target, AuthorityRoutedInput)> {
    let kind = input.kind;
    let mut point = Point::default();
    let mut local = Point::default();
    let keyboard = matches!(kind, InputEventKind::Key { .. });
    let target = if keyboard {
        scene.keyboard(seat)?
    } else {
        point = Point {
            x: f64::from(input.x),
            y: f64::from(input.y),
        };
        let packet = InputEventPacket {
            seat,
            device,
            serial,
            time_msec,
            kind,
            global_position: Some(point),
            target_surface: None,
            local_position: None,
        };
        let route = if let Some(target) = capture {
            sophia_engine::route_scene_surface_for_input(
                &packet,
                &scene.head.layers,
                target.surface,
            )
        } else {
            sophia_engine::hit_test_scene_surface_for_input(&packet, &scene.head.layers)
        };
        let surface = route.target_surface?;
        local = route.local_position?;
        let target = Target {
            surface,
            application: scene.routes.admission_for_surface(surface)?,
        };
        if capture.is_some_and(|prior| prior != target) {
            return None;
        }
        target
    };
    let request = RoutedInputRequest {
        serial,
        seat,
        device,
        time_msec,
        target_surface: target.surface,
        kind,
        global_position: point,
        local_position: local,
    };
    if !keyboard && scene.pointer(target, &request, capture.is_some()) != Some(point) {
        return None;
    }
    Some((
        target,
        AuthorityRoutedInput {
            origin: AuthorityRoutedInputOrigin::Synthetic,
            mode: AuthorityRoutedInputMode::Deliver,
            route_lease: None,
            delivery: None,
            request,
            seat_layout: None,
        },
    ))
}

fn ordinary(head: &sophia_backend_live::LivePresentedInputProjection) -> bool {
    head.frame_completed
        && head.output.is_valid()
        && head.epoch != 0
        && !head.policy_visible
        && head.content.is_empty()
        && head.presented_keyboard == sophia_engine::PresentedKeyboardScope::None
}
