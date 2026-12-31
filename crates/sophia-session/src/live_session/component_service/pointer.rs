//! Make the admission decision before Engine sees the next packet in a batch.
use super::{ShellComponentService, ShellComponentSession};
use crate::shell_component_connections::ComponentConnectionKey;
use sophia_backend_live::LiveProductionVisualRuntime;
use sophia_engine::{
    ContentCaptureState, ContentPointerDisposition, ContentPointerEvent, ContentPointerInput,
    HeadlessOutput, OutputUnionPointerState,
};
use sophia_protocol::SeatId;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(in crate::live_session) struct BarInput<'a> {
    components: &'a mut ShellComponentSession,
    runtime: &'a LiveProductionVisualRuntime,
    key: ComponentConnectionKey,
}

impl<'a> BarInput<'a> {
    pub(in crate::live_session) fn new(
        components: Option<&'a mut ShellComponentSession>,
        runtime: Option<&'a LiveProductionVisualRuntime>,
    ) -> Result<Option<Self>> {
        let Some((components, runtime)) = components.zip(runtime) else {
            return Ok(None);
        };
        let Some((key, _)) = components
            .connected_roles()
            .into_iter()
            .flatten()
            .find(|(_, role)| *role == sophia_config::ShellComponentRole::Bar)
        else {
            return Ok(None);
        };
        if !components.with_service(key, |_, t| t.pointer_negotiated())? {
            return Ok(None);
        }
        Ok(Some(Self {
            components,
            runtime,
            key,
        }))
    }

    /// True means the disposition's activation was already handled here,
    /// including when it was refused. Never retry it as a legacy Action.
    pub(in crate::live_session) fn deliver(
        &mut self,
        captures: &mut ContentCaptureState,
        seat: SeatId,
        input: &ContentPointerInput,
        external: u16,
    ) -> Result<bool> {
        let activation = matches!(&input.disposition,
            ContentPointerDisposition::Activated(t) if t.grant == self.key.grant);
        let tentative = matches!(&input.event,
            Some(ContentPointerEvent::Press { target, .. }) if target.grant == self.key.grant);
        let sent = self
            .components
            .with_service(self.key, |service, transport| {
                let ShellComponentService::Bar(bar) = service else {
                    return Err("pointer input requires a bar".into());
                };
                bar.pointer_input(
                    transport,
                    self.runtime,
                    input,
                    captures.content_hover(seat),
                    external,
                )
            })?;
        let accepted = match sent {
            Ok(accepted) => accepted,
            Err(error) => {
                crate::session_eprintln!(
                    "sophia_shell_component schema=1 status=input_failed slot={} cause=pointer reason={error}",
                    self.key.slot,
                );
                self.components.stop_after_failure(self.key)?;
                false
            }
        };
        if tentative && !accepted {
            captures.refuse_content_press(seat);
        }
        Ok(activation)
    }

    pub(in crate::live_session) fn refresh(
        &mut self,
        captures: &mut ContentCaptureState,
        seat: SeatId,
        pointer: &OutputUnionPointerState,
        outputs: &[HeadlessOutput],
    ) -> Result<()> {
        let projections = self.runtime.input_projections();
        let output = pointer
            .output_index()
            .and_then(|i| outputs.get(i))
            .map(|o| o.id);
        let here = projections
            .iter()
            .find(|p| Some(p.output) == output)
            .map_or(&[][..], |p| p.content.as_slice());
        let elsewhere = projections
            .iter()
            .filter(|p| Some(p.output) != output)
            .flat_map(|p| &p.content)
            .find(|b| b.authority_current && !b.popouts.is_empty());
        let input = captures.refresh_content_pointer(seat, pointer.position(), here, elsewhere);
        self.deliver(captures, seat, &input, 6)?;
        Ok(())
    }
}
