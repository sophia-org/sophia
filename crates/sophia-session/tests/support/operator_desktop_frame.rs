//! Desktop trial for one headless CPU output and a fixed X witness.
use super::*;
use sophia_9p_authority::driver::{Outcome, Target};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_renderer_live::LiveCpuComposedFrame;
use sophia_x_authority::XWindowIngress;

pub(super) struct Reader {
    control: Control,
    state: State,
}

enum Control {
    Local(Box<DesktopControl>),
    Remote(Box<locked::Active>),
}

struct State {
    generation: NonZeroU64,
    frames: bool,
    pending: Option<(LivePresentedInputProjection, Option<LiveCpuComposedFrame>)>,
    published: Option<LivePresentedInputProjection>,
    ingress: Option<XWindowIngress>,
    bound: Option<Vec<Target>>,
    single: bool,
    applied: Option<u64>,
    interrupted: bool,
}

impl Reader {
    pub(super) fn needs_frame(&self) -> bool {
        self.state.pending.is_none() && self.state.published.is_none()
    }

    pub(super) fn start(
        streams: OperatorStreams,
        access: DesktopAccess,
        ingress: Option<XWindowIngress>,
        single: bool,
    ) -> TrialResult<(Self, Event)> {
        require(
            streams.input.is_none() && streams.commands.is_none() && streams.inspection.is_none(),
            "unexpected frame authority",
        )?;
        let grant = streams.desktop.ok_or("missing frame grant")?;
        let generation = grant.generation();
        let (control, streams) = grant.open(
            1,
            sophia_protocol::SeatId::from_raw(1),
            sophia_protocol::DeviceId::from_raw(99),
        )?;
        require(
            streams.input.is_some() == access.input() && ingress.is_some() == access.input(),
            "unexpected input grant",
        )?;
        require(
            streams.frames.is_some() == access.pixels(),
            "wrong frame grant",
        )?;
        let mut reader = Self::new(
            Control::Local(Box::new(control)),
            generation,
            access,
            ingress,
        );
        reader.state.single = single;
        Ok((reader, Event::Desktop(streams)))
    }

    pub(super) fn locked(active: Box<locked::Active>, ingress: XWindowIngress) -> Self {
        Self::new(
            Control::Remote(active),
            NonZeroU64::MIN,
            DesktopAccess::InputAndFrames,
            Some(ingress),
        )
    }

    fn new(
        control: Control,
        generation: NonZeroU64,
        access: DesktopAccess,
        ingress: Option<XWindowIngress>,
    ) -> Self {
        Self {
            control,
            state: State {
                generation,
                frames: access.pixels(),
                pending: None,
                published: None,
                ingress,
                bound: None,
                single: false,
                applied: access.input().then_some(0),
                interrupted: false,
            },
        }
    }

    pub(super) fn remote(&self) -> bool {
        matches!(self.control, Control::Remote(_))
    }

    pub(super) fn disconnected(&self) -> bool {
        matches!(&self.control, Control::Remote(remote) if remote.disconnected)
    }

    pub(super) fn check_generation(&self, generation: u64) -> TrialResult {
        if let Control::Remote(remote) = &self.control {
            require(remote.generation == generation, "remote catalog changed")?;
        }
        Ok(())
    }

    pub(super) fn interrupted(&self) -> bool {
        self.state.interrupted
    }

    pub(super) fn composed(
        &mut self,
        heads: &[LivePresentedInputProjection],
        frame: Option<&LiveCpuComposedFrame>,
    ) {
        self.state.pending = match (heads, frame) {
            ([head], Some(frame)) => Some((head.clone(), self.state.frames.then(|| frame.clone()))),
            _ => {
                self.stop();
                None
            }
        };
    }

    pub(super) fn turn(
        &mut self,
        scene: Option<DriverScene<'_>>,
        seat: &mut AuthenticatedSeat,
        interrupt: bool,
        change: Option<DisplayChange>,
    ) -> TrialResult {
        if self.state.interrupted {
            if let Control::Remote(active) = &mut self.control
                && active.expiring
            {
                return active.wait_for_expiry();
            }
            self.stop();
            return Ok(());
        }
        match &mut self.control {
            Control::Local(control) => self.state.turn(control, scene, Some(seat), interrupt),
            Control::Remote(active) => {
                active.turn(|control| self.state.turn(control, scene, None, interrupt))?;
                if self.state.interrupted && !active.expiring {
                    if let Some(change) = change {
                        return active.replace_display(change);
                    }
                    let motion = supplied_motion();
                    let mut events = vec![motion.clone()];
                    active.preempt(&mut events)?;
                    require(events == [motion], "lock motion swallowed")?;
                }
                Ok(())
            }
        }
    }

    pub(super) fn stop(&mut self) -> bool {
        match &mut self.control {
            Control::Local(control) => control.stop(),
            Control::Remote(active) => active.stop(),
        }
    }

    pub(super) fn finish(self, interrupt: bool, change: Option<DisplayChange>) -> TrialResult {
        if let Control::Remote(active) = self.control {
            require(!active.expiring, "peer ended before expiry")?;
        }
        self.state.finish(interrupt, change)
    }
}

fn supplied_motion() -> sophia_protocol::InputEventPacket {
    sophia_protocol::InputEventPacket {
        kind: sophia_protocol::InputEventKind::PointerMotion,
        global_position: Some(sophia_protocol::Point { x: 1., y: 1. }),
        ..crate::live_session::operator_trial_display::pause(257, false)
    }
}

impl State {
    fn turn(
        &mut self,
        control: &mut DesktopControl,
        scene: Option<DriverScene<'_>>,
        local: Option<&mut AuthenticatedSeat>,
        interrupt: bool,
    ) -> TrialResult {
        let scene = scene.ok_or("frame scene lost")?;
        let first = match scene.committed {
            [a] if self.single => a,
            [a, b] if !self.single && a.surface != b.surface => a,
            _ => return Err("unexpected frame surfaces".into()),
        };
        let application = scene
            .routes
            .admission_for_surface(first.surface)
            .ok_or("missing surface admission")?;
        let targets = self.bound.get_or_insert_with(|| {
            scene
                .committed
                .iter()
                .map(|s| Target {
                    surface: s.surface,
                    application,
                })
                .collect()
        });
        require(
            application.namespace.profile == NamespaceProfile::Confined
                && application.namespace.id.raw() == 2
                && scene.head.layers.len() == targets.len()
                && targets.iter().all(|t| {
                    t.application == application
                        && scene.committed.iter().any(|s| s.surface == t.surface)
                        && scene.routes.admission_for_surface(t.surface) == Some(application)
                        && scene.head.layers.iter().any(|l| {
                            l.surface == t.surface && l.namespace == Some(application.namespace.id)
                        })
                }),
            "frame witness replaced",
        )?;
        if let Some(ingress) = self.ingress.take() {
            control.bind_x(ingress, targets)?;
        }
        if let Some((mut head, frame)) = self.pending.take() {
            require(&head == scene.head, "frame projection replaced")?;
            // Completed software composition in this turn. No physical presentation.
            head.frame_completed = true;
            if self.single {
                let presented = DriverScene {
                    head: &head,
                    ..scene
                };
                require(
                    presented.semantic_target(sophia_protocol::SeatId::from_raw(1))
                        == Some(targets[0]),
                    "application target not focused and exposed",
                )?;
            }
            if let Some(frame) = frame {
                control.publish(1, &head, &frame)?;
            }
            head.frame_completed = scene.head.frame_completed;
            self.published = Some(head);
        }
        if let Some(current) = &self.published {
            require(current == scene.head, "no matching completed frame")?;
            if let Some(applied) = &mut self.applied {
                let mut head = current.clone();
                head.frame_completed = true;
                let scene = DriverScene {
                    head: &head,
                    ..scene
                };
                if interrupt && *applied == 4 && control.drag_motion_pending() {
                    // The test peer asks for a result only after seeing the full Rwrite.
                    if !control.result_requested()? {
                        return Ok(());
                    }
                    self.interrupted = true;
                    let Some(seat) = local else {
                        return Ok(());
                    };
                    require(seat.needs_notice(), "grant already ended")?;
                    let motion = supplied_motion();
                    let mut events = vec![motion.clone()];
                    crate::live_session::preempt_operator(
                        Some(seat),
                        &mut Default::default(),
                        &mut events,
                    );
                    require(events == [motion], "local motion swallowed")?;
                    require(
                        !seat.needs_notice() && control.commit(&[scene]).is_err(),
                        "motion survived interruption",
                    )?;
                } else if let Some((serial, outcome)) = control.commit(&[scene])? {
                    if outcome != Outcome::Applied || serial != *applied + 1 {
                        eprintln!(
                            "operator_trial desktop_input=refused outcome={outcome:?} sequence={serial}"
                        );
                        return Err("desktop delivery failed".into());
                    }
                    *applied = serial;
                }
                return Ok(());
            }
        }
        if self.published.is_some() {
            control.pump()?;
        }
        Ok(())
    }

    fn finish(self, interrupt: bool, change: Option<DisplayChange>) -> TrialResult {
        require(self.published.is_some(), "no completed projection")?;
        require(self.interrupted == interrupt, "missing interruption")?;
        if let Some(n) = self.applied {
            require(
                n == if self.single && !self.frames {
                    1
                } else if !self.frames {
                    2
                } else if interrupt {
                    4
                } else {
                    6
                },
                "incomplete desktop input",
            )?;
            let suffix = match change {
                Some(DisplayChange::Rebind) => " interrupted=drag display=supplied-rebind",
                Some(DisplayChange::Suspend) => " interrupted=drag display=supplied-suspend",
                None if interrupt && locked::expiry_trial() => " interrupted=drag lease=expired",
                None if interrupt => " interrupted=drag takeover=supplied-motion",
                None => "",
            };
            let line = format!(
                "operator_trial desktop_input=pass applied={n} origin=synthetic grant={}{suffix}\n",
                self.generation
            );
            std::io::stderr().write_all(line.as_bytes())?;
        }
        Ok(())
    }
}
