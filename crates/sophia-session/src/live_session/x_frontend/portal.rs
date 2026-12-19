use super::*;

/// Only the current physical hit is visible to X. A client-supplied point
/// cannot query another part of the scene.
#[derive(Default)]
pub(crate) struct LiveDragTargets(Mutex<Option<(Point, SurfaceId)>>);

impl LiveDragTargets {
    pub(crate) fn observe(
        &self,
        ready: bool,
        pass: &application_cursor::CursorPass,
        hit: impl FnOnce() -> Option<application_cursor::PresentedCursorTarget>,
    ) {
        // A routed grab can still name the source under a different surface.
        let target = if ready
            && !pass.protected
            && !pass.taken
            && !pass.motion_held
            && matches!(pass.scene, (Some(_), 1.., None, _))
        {
            hit().map(|target| (target.global, target.surface))
        } else {
            None
        };
        self.replace(target);
    }

    pub(crate) fn clear(&self) {
        self.replace(None);
    }

    fn replace(&self, target: Option<(Point, SurfaceId)>) {
        if let Ok(mut current) = self.0.lock() {
            *current = target;
        }
    }
}

impl sophia_x_authority::XServerFrontendDragTargets for LiveDragTargets {
    fn presented_surface_at(&self, root_x: i16, root_y: i16) -> Option<SurfaceId> {
        let (point, surface) = (*self.0.try_lock().ok()?)?;
        (point.x.floor() == f64::from(root_x) && point.y.floor() == f64::from(root_y))
            .then_some(surface)
    }
}

pub(crate) struct LiveSelectionPolicy {
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub rings: sophia_runtime::local_transport::Pool,
    pub registry: Arc<Mutex<NamespaceRegistry>>,
    pub prompt: Option<(
        NamespaceId,
        NamespaceId,
        Arc<sophia_portal::coordinator::PortalPrompts>,
    )>,
    pub rules: Vec<(
        sophia_protocol::PortalTransferKind,
        NamespaceId,
        NamespaceId,
    )>,
}
impl sophia_x_authority::XClipboardPortalPolicy for LiveSelectionPolicy {
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn transport_pool(&self) -> Option<&sophia_runtime::local_transport::Pool> {
        Some(&self.rings)
    }
    fn namespace(&self, id: NamespaceId) -> Option<sophia_protocol::NamespaceContext> {
        self.registry.lock().ok()?.namespace(id)
    }
    fn allow(&self, request: &sophia_protocol::PortalRequest) -> bool {
        let transfer = &request.transfer;
        self.rules.contains(&(
            transfer.kind,
            transfer.source_namespace,
            transfer.target_namespace,
        ))
    }
    fn prompts(
        &self,
        transfer: &sophia_protocol::PortalTransfer,
    ) -> Option<&sophia_portal::coordinator::PortalPrompts> {
        let (source, target, desk) = self.prompt.as_ref()?;
        (transfer.kind == sophia_protocol::PortalTransferKind::Clipboard
            && transfer.source_namespace == *source
            && transfer.target_namespace == *target)
            .then_some(desk)
    }
}
