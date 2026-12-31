//! Make the admission decision before Engine sees the next packet in a batch.
use super::{ShellComponentService, ShellComponentSession};
use crate::shell_component_connections::ComponentConnectionKey;
use sophia_backend_live::LivePresentedInputProjection;
use sophia_backend_live::LiveProductionVisualRuntime;
use sophia_engine::LauncherCapture;
use sophia_engine::{
    ContentCaptureState, ContentPointerDisposition, ContentPointerEvent, ContentPointerInput,
    HeadlessOutput, OutputUnionPointerState,
};
use sophia_protocol::{Point, SeatId};

// The same top layers that consume a physical packet also obscure
// stationary content. A tab bar only occupies space outside application layers.
fn chrome_at(scene: &LivePresentedInputProjection, point: Point) -> bool {
    let contains = |r: sophia_protocol::Rect| {
        point.x >= f64::from(r.x)
            && point.y >= f64::from(r.y)
            && point.x < f64::from(r.x.saturating_add(r.width))
            && point.y < f64::from(r.y.saturating_add(r.height))
    };
    scene.descriptor_occlusion.is_some_and(contains)
        || scene.chrome_occlusion.is_some_and(contains)
        || scene.chrome_targets.iter().any(|t| contains(t.geometry))
        || scene
            .descriptor_targets
            .iter()
            .any(|t| contains(t.geometry))
        || (scene.tab_occlusions.iter().copied().any(contains)
            && !scene.layers.iter().any(|layer| contains(layer.geometry)))
}

pub(in crate::live_session) struct PointerTurn<'a> {
    pub launcher: &'a LauncherCapture,
    pub application: bool,
    pub modal: bool,
}

impl PointerTurn<'_> {
    pub(in crate::live_session) fn resolve(
        &self,
        captures: &mut ContentCaptureState,
        seat: SeatId,
        position: Option<Point>,
        here: Option<&LivePresentedInputProjection>,
        elsewhere: Option<&sophia_engine::PresentedContentBinding>,
    ) -> Option<(ContentPointerInput, u16)> {
        // Native launcher rows and the bar share the seat's capture state.
        // A repaint replaces the picture and its focus lease. Engine checks
        // row continuity on release, using the current picture's identity.
        if self.launcher.active() {
            if let Some(focus) = self.launcher.native_binding()
                && let Some(t) = captures.captured_content_target(seat)
                && t.grant == focus.grant
                && t.output == focus.output
                && t.allocation == focus.allocation
                && t.interaction_generation == focus.interaction_generation
                && !self.application
                && !self.modal
            {
                return None;
            }
            return Some((captures.cancel_content_pointer(seat), 4));
        }
        if self.application {
            return Some((captures.cancel_content_pointer(seat), 5));
        }
        if self.modal
            || here
                .zip(position)
                .is_some_and(|(scene, point)| chrome_at(scene, point))
        {
            return Some((captures.cancel_content_pointer(seat), 3));
        }
        let bindings = here.map_or(&[][..], |p| p.content.as_slice());
        Some((
            captures.refresh_content_pointer(seat, position, bindings, elsewhere),
            6,
        ))
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(in crate::live_session) struct BarInput<'a> {
    components: &'a mut ShellComponentSession,
    runtime: &'a LiveProductionVisualRuntime,
    key: ComponentConnectionKey,
    launcher_presented: bool,
}

// Focus can arrive after the launcher's picture, or lapse during a repaint.
// Use only the retired projection, never a prepared picture or opening request.
pub(in crate::live_session) fn launcher_presented(
    grant: Option<sophia_protocol::ContentGrant>,
    scenes: &[LivePresentedInputProjection],
) -> bool {
    grant.is_some_and(|grant| {
        scenes
            .iter()
            .flat_map(|s| &s.content)
            .any(|b| b.grant == grant)
    })
}

impl<'a> BarInput<'a> {
    pub(in crate::live_session) fn new(
        components: Option<&'a mut ShellComponentSession>,
        runtime: Option<&'a LiveProductionVisualRuntime>,
    ) -> Result<Option<Self>> {
        let Some((components, runtime)) = components.zip(runtime) else {
            return Ok(None);
        };
        let roles = components.connected_roles();
        let Some((key, _)) = roles
            .iter()
            .flatten()
            .copied()
            .find(|(_, role)| *role == sophia_config::ShellComponentRole::Bar)
        else {
            return Ok(None);
        };
        if !components.with_service(key, |_, t| t.pointer_negotiated())? {
            return Ok(None);
        }
        let launcher = roles.iter().flatten().find_map(|(key, role)| {
            (*role == sophia_config::ShellComponentRole::ApplicationLauncher).then_some(key.grant)
        });
        Ok(Some(Self {
            components,
            runtime,
            key,
            launcher_presented: launcher_presented(launcher, runtime.input_projections()),
        }))
    }

    pub(in crate::live_session) fn launcher_presented(&self) -> bool {
        self.launcher_presented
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
        turn: PointerTurn<'_>,
    ) -> Result<()> {
        let projections = self.runtime.input_projections();
        let output = pointer
            .output_index()
            .and_then(|i| outputs.get(i))
            .map(|o| o.id);
        let here = projections.iter().find(|p| Some(p.output) == output);
        let elsewhere = projections
            .iter()
            .filter(|p| Some(p.output) != output)
            .flat_map(|p| &p.content)
            .find(|b| b.authority_current && !b.popouts.is_empty());
        if let Some((input, reason)) =
            turn.resolve(captures, seat, pointer.position(), here, elsewhere)
        {
            self.deliver(captures, seat, &input, reason)?;
        }
        Ok(())
    }
}
