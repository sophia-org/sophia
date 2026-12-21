//! Frame-only trial for one headless CPU output and a fixed X witness.
use super::*;
use sophia_backend_live::LivePresentedInputProjection;
use sophia_renderer_live::LiveCpuComposedFrame;

pub(super) struct Reader {
    control: DesktopControl,
    pending: Option<(LivePresentedInputProjection, LiveCpuComposedFrame)>,
    published: bool,
}

impl Reader {
    pub(super) fn start(streams: OperatorStreams) -> TrialResult<(Self, Event)> {
        require(
            streams.input.is_none() && streams.commands.is_none() && streams.inspection.is_none(),
            "unexpected frame authority",
        )?;
        let (control, streams) = streams.desktop.ok_or("missing frame grant")?.open(
            1,
            sophia_protocol::SeatId::from_raw(1),
            sophia_protocol::DeviceId::from_raw(99),
        )?;
        require(streams.input.is_none(), "unexpected input grant")?;
        let stream = streams.frames.ok_or("missing frames")?;
        Ok((
            Self {
                control,
                pending: None,
                published: false,
            },
            Event::Frame(stream),
        ))
    }

    pub(super) fn composed(
        &mut self,
        heads: &[LivePresentedInputProjection],
        frame: Option<&LiveCpuComposedFrame>,
    ) {
        self.pending = match (heads, frame) {
            ([head], Some(frame)) => Some((head.clone(), frame.clone())),
            _ => {
                self.control.stop();
                None
            }
        };
    }

    pub(super) fn turn(&mut self, scene: Option<DriverScene<'_>>) -> TrialResult {
        let scene = scene.ok_or("frame scene lost")?;
        require(
            scene.committed.len() == 2
                && scene.head.layers.len() == 2
                && scene.head.layers.iter().all(|l| {
                    scene
                        .routes
                        .admission_for_surface(l.surface)
                        .is_some_and(|a| {
                            a.namespace.profile == NamespaceProfile::Confined
                                && a.namespace.id.raw() == 2
                                && l.namespace == Some(a.namespace.id)
                                && scene.committed.iter().any(|s| s.surface == l.surface)
                        })
                }),
            "frame witness replaced",
        )?;
        if let Some((mut head, frame)) = self.pending.take() {
            require(&head == scene.head, "frame projection replaced")?;
            // Completed software composition in this turn. No physical presentation.
            head.frame_completed = true;
            self.control.publish(1, &head, &frame)?;
            self.published = true;
        }
        self.control.pump()?;
        Ok(())
    }

    pub(super) fn finish(mut self) -> TrialResult {
        self.control.stop();
        require(self.published, "no frame published")?;
        Ok(())
    }
}
