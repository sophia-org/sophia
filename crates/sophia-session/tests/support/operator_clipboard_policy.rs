//! One private pair per disposable clipboard approval.
use sophia_portal::coordinator::PortalPolicy;
use sophia_protocol::{NamespaceContext, NamespaceId, PortalRequest, PortalTransferKind};

pub(super) struct Direction(pub NamespaceContext, pub NamespaceContext);

impl PortalPolicy for Direction {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        [self.0, self.1].into_iter().find(|ns| ns.id == id)
    }
    fn allow(&self, r: &PortalRequest) -> bool {
        r.transfer.kind == PortalTransferKind::Clipboard
            && r.transfer.source_namespace == self.0.id
            && r.transfer.target_namespace == self.1.id
    }
}
