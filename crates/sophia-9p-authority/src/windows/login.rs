//! Attach by a verified login. `AuthenticatedFiles` owns the login and checks
//! it before every operation, so this side only says which connection may
//! attach. Its admission exists only once the login commits.
use super::{BTreeMap, Client, File, ImagePath, Node, WindowExport};
use sophia_9p::{AttachContext, Attachment, ConnectionId, Epoch, Errno};
use sophia_file_authentication::{PreparedFileRoot, ProtectedFiles};

/// A root that is reserved while the login is not committed yet.
pub struct PreparedWindows<'a> {
    clients: &'a mut BTreeMap<ConnectionId, Client>,
    connection: ConnectionId,
    epoch: Epoch,
    images: ImagePath,
}

impl PreparedFileRoot for PreparedWindows<'_> {
    type Node = Node;

    fn publish(self) -> Attachment<Node> {
        self.clients
            .insert(self.connection, Client::new(self.epoch, self.images));
        Attachment {
            root: Node {
                connection: self.connection,
                epoch: self.epoch,
                file: File::Root,
            },
            epoch: self.epoch,
        }
    }
}

impl WindowExport {
    /// Lets a verified login attach `connection`, until `revoke` or its close.
    /// The owner calls it once for a connection, and never after `revoke`:
    /// that alone keeps a revocation final when the client resets the protocol.
    pub fn expect(&mut self, connection: ConnectionId, images: ImagePath) {
        self.expected.insert(connection, images);
    }
}

impl ProtectedFiles for WindowExport {
    type Prepared<'a> = PreparedWindows<'a>;

    fn prepare_authenticated_root(
        &mut self,
        context: &AttachContext<'_>,
    ) -> Result<PreparedWindows<'_>, Errno> {
        let connection = context.connection;
        let images = *self.expected.get(&connection).ok_or(Errno::EACCES)?;
        if self.clients.contains_key(&connection) {
            return Err(Errno::EACCES);
        }
        Ok(PreparedWindows {
            epoch: self.application.next_epoch().ok_or(Errno::ENOSPC)?,
            clients: &mut self.clients,
            connection,
            images,
        })
    }

    fn allocate_auth_qid(&mut self) -> Result<u64, Errno> {
        // `describe` gives no window file the low bits 3, and `keymap` is 3.
        // One number too many would come out as `keymap` again.
        if self.logins >= u64::MAX >> 2 {
            return Err(Errno::ENOSPC);
        }
        self.logins += 1;
        Ok(self.logins << 2 | 3)
    }

    fn reset_authenticated_root(&mut self, connection: ConnectionId) {
        self.clients.remove(&connection);
    }
}
