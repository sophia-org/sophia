//! Desktop trial for one headless CPU output and a fixed X witness.
use super::*;
use sophia_9p_authority::driver::{Outcome, Target};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_renderer_live::LiveCpuComposedFrame;
use sophia_x_authority::XWindowIngress;

pub(super) struct Reader {
    control: DesktopControl,
    generation: NonZeroU64,
    frames: bool,
    pending: Option<(LivePresentedInputProjection, Option<LiveCpuComposedFrame>)>,
    published: Option<LivePresentedInputProjection>,
    ingress: Option<XWindowIngress>,
    bound: Option<[Target; 2]>,
    applied: Option<u64>,
    pub(super) interrupted: bool,
}

impl Reader {
    pub(super) fn start(
        streams: OperatorStreams,
        access: DesktopAccess,
        ingress: Option<XWindowIngress>,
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
            streams.frames.is_some() == access.frames(),
            "wrong frame grant",
        )?;
        Ok((
            Self {
                control,
                generation,
                frames: access.frames(),
                pending: None,
                published: None,
                ingress,
                bound: None,
                applied: access.input().then_some(0),
                interrupted: false,
            },
            Event::Desktop(streams),
        ))
    }

    pub(super) fn composed(
        &mut self,
        heads: &[LivePresentedInputProjection],
        frame: Option<&LiveCpuComposedFrame>,
    ) {
        self.pending = match (heads, frame) {
            ([head], Some(frame)) => Some((head.clone(), self.frames.then(|| frame.clone()))),
            _ => {
                self.control.stop();
                None
            }
        };
    }

    pub(super) fn turn(
        &mut self,
        scene: Option<DriverScene<'_>>,
        seat: &mut AuthenticatedSeat,
        interrupt: bool,
    ) -> TrialResult {
        if self.interrupted {
            self.stop();
            return Ok(());
        }
        let scene = scene.ok_or("frame scene lost")?;
        let [a, b] = scene.committed else {
            return Err("expected two witness surfaces".into());
        };
        let application = scene
            .routes
            .admission_for_surface(a.surface)
            .ok_or("missing surface admission")?;
        let targets = [a.surface, b.surface].map(|surface| Target {
            surface,
            application,
        });
        require(
            a.surface != b.surface
                && application.namespace.profile == NamespaceProfile::Confined
                && application.namespace.id.raw() == 2
                && scene.routes.admission_for_surface(b.surface) == Some(application)
                && scene.head.layers.len() == 2
                && targets.iter().all(|t| {
                    scene.head.layers.iter().any(|l| {
                        l.surface == t.surface && l.namespace == Some(application.namespace.id)
                    })
                })
                && self
                    .bound
                    .is_none_or(|old| targets.iter().all(|t| old.contains(t))),
            "frame witness replaced",
        )?;
        self.bound = Some(targets);
        if let Some(ingress) = self.ingress.take() {
            self.control.bind_x(ingress, &targets)?;
        }
        if let Some((mut head, frame)) = self.pending.take() {
            require(&head == scene.head, "frame projection replaced")?;
            // Completed software composition in this turn. No physical presentation.
            head.frame_completed = true;
            if let Some(frame) = frame {
                self.control.publish(1, &head, &frame)?;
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
                if interrupt && *applied == 4 && self.control.drag_motion_pending() {
                    // The test peer asks for a result only after seeing the full Rwrite.
                    if !self.control.result_requested()? {
                        return Ok(());
                    }
                    require(seat.needs_notice(), "grant already ended")?;
                    // Model an ordinary event at the local poll boundary. It
                    // must remain available for local routing after takeover.
                    let motion = sophia_protocol::InputEventPacket {
                        kind: sophia_protocol::InputEventKind::PointerMotion,
                        global_position: Some(sophia_protocol::Point { x: 1., y: 1. }),
                        ..crate::live_session::operator_trial_display::pause(257, false)
                    };
                    let mut events = vec![motion.clone()];
                    crate::live_session::preempt_operator(
                        Some(seat),
                        &mut Default::default(),
                        &mut events,
                    );
                    require(events == [motion], "local motion swallowed")?;
                    require(
                        !seat.needs_notice() && self.control.commit(&[scene]).is_err(),
                        "motion survived interruption",
                    )?;
                    self.interrupted = true;
                } else if let Some((serial, outcome)) = self.control.commit(&[scene])? {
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
            self.control.pump()?;
        }
        Ok(())
    }

    pub(super) fn stop(&mut self) -> bool {
        self.control.stop()
    }

    pub(super) fn finish(self, interrupt: bool) -> TrialResult {
        require(self.published.is_some(), "no completed projection")?;
        require(self.interrupted == interrupt, "missing interruption")?;
        if let Some(n) = self.applied {
            require(
                n == if !self.frames {
                    2
                } else if interrupt {
                    4
                } else {
                    6
                },
                "incomplete desktop input",
            )?;
            let suffix = if interrupt {
                " interrupted=drag takeover=supplied-motion"
            } else {
                ""
            };
            eprintln!(
                "operator_trial desktop_input=pass applied={n} origin=synthetic grant={}{suffix}",
                self.generation
            );
        }
        Ok(())
    }
}
