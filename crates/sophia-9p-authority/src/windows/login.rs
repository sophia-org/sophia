//! Attach by a verified login. `AuthenticatedFiles` owns the login and checks
//! it before every operation, so this side only says which connection may
//! attach. Its admission exists only once the login commits.
use super::{BTreeMap, Client, File, ImagePath, Node, WindowExport};
use sophia_9p::{AttachContext, Attachment, ConnectionId, Epoch, Errno};
use sophia_file_authentication::{PreparedFileRoot, ProtectedFiles};
use std::sync::Arc;

/// A root that is reserved while the login is not committed yet.
pub struct PreparedWindows<'a> {
    clients: &'a mut BTreeMap<ConnectionId, Client>,
    connection: ConnectionId,
    epoch: Epoch,
    images: ImagePath,
    keymap: Option<Arc<[u8]>>,
}

impl PreparedFileRoot for PreparedWindows<'_> {
    type Node = Node;

    fn publish(self) -> Attachment<Node> {
        let mut client = Client::new(self.epoch, self.images);
        client.keymap = self.keymap.map(|text| (1, text));
        self.clients.insert(self.connection, client);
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
    /// A build with `native-pixel-pull` alone gives a ring grant no pixel path.
    pub fn expect(&mut self, connection: ConnectionId, images: ImagePath) {
        #[cfg(all(
            feature = "native-pixel-pull",
            not(any(test, feature = "test-support"))
        ))]
        let images = match images {
            ImagePath::Granted(grant) if grant.uses_ring() => ImagePath::Unproved,
            images => images,
        };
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
            keymap: self.keymap.clone(),
        })
    }

    fn allocate_auth_qid(&mut self) -> Result<u64, Errno> {
        // `describe` gives no file the low bits 7.
        if self.logins >= u64::MAX >> 3 {
            return Err(Errno::ENOSPC);
        }
        self.logins += 1;
        Ok(self.logins << 3 | 7)
    }

    fn reset_authenticated_root(&mut self, connection: ConnectionId) {
        self.clients.remove(&connection);
    }
}
