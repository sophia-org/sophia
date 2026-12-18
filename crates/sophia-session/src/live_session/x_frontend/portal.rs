use super::*;

pub(crate) struct LiveClipboardPolicy {
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub rings: sophia_runtime::local_transport::Pool,
    pub registry: Arc<Mutex<NamespaceRegistry>>,
    pub pairs: Vec<(NamespaceId, NamespaceId)>,
}
impl sophia_x_authority::XClipboardPortalPolicy for LiveClipboardPolicy {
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
        transfer.kind == sophia_protocol::PortalTransferKind::Clipboard
            && self
                .pairs
                .contains(&(transfer.source_namespace, transfer.target_namespace))
    }
}
