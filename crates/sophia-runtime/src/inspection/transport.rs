use super::*;
use crate::local_transport::{
    Pool,
    grant::{self, Binding, GrantFiles},
};
use std::os::fd::OwnedFd;

impl InspectionConnection {
    pub fn matches_transport(&self, name: &[u8]) -> bool {
        !self.closed && grant::matches(&self.server, name)
    }
    pub fn bind_transport(
        &mut self,
        pool: &Pool,
        grant: &crate::EndpointGrantLease,
        side: OwnedFd,
    ) -> io::Result<()> {
        grant::bind(&mut self.server, pool, grant, side)
    }
}

impl GrantFiles for InspectionExport {
    const AUDIENCE: u64 = 5;
    fn live_connection(&self) -> Option<sophia_9p::ConnectionId> {
        self.attached.filter(|_| self.authorized())
    }
    fn binding(&self) -> Option<&Binding> {
        self.transport.as_ref()
    }
    fn binding_slot(&mut self) -> &mut Option<Binding> {
        &mut self.transport
    }
}
