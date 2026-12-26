use super::*;
use sophia_9p::unix::Server;
use sophia_runtime::authenticated_files::{AuthenticatedFiles, ProtectedFiles};
use std::os::unix::net::UnixStream;

impl RoleFileFactory {
    /// Consume one factory and install authentication on the same accepted
    /// endpoint whose peer token will be checked. The pending export denies
    /// every request until install succeeds. Drop the server on any failure.
    pub fn adopt_darwin<E: ProtectedFiles>(
        mut self,
        server: &mut Server<AuthenticatedFiles<E>>,
        wire: UnixStream,
    ) -> Result<ConnectionId, Errno> {
        if self.grant.is_none() || server.connection_count() != 0 {
            return Err(Errno::EACCES);
        }
        self.wire = Some(wire.try_clone().map_err(|_| Errno::EIO)?);
        let id = server.adopt(wire).map_err(|_| Errno::EIO)?;
        let owner = self.create(id, Instant::now(), server.wake())?;
        server.export_mut().install(owner)?;
        Ok(id)
    }
}
