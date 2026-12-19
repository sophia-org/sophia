//! File and fid lifecycle for a single text lease.
use super::*;
use sophia_9p::{
    Access, AttachContext, Attachment, DirEntry, Entry, Epoch, Export, NodeKind, OpenFlags,
    Operation, ReadOutcome, WalkName,
};
use sophia_text_protocol::MAX_FRAME;

const EBUSY: Errno = Errno(16);

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Node {
    role: Role,
    file: bool,
}

impl Files {
    fn peer(&mut self, role: Role) -> &mut Peer {
        match role {
            Role::Editor => &mut self.editor,
            Role::Method => &mut self.method,
        }
    }

    fn role(&self, connection: ConnectionId) -> Result<Role, Errno> {
        if self.editor.connection == Some(connection) {
            Ok(Role::Editor)
        } else if self.method.connection == Some(connection) {
            Ok(Role::Method)
        } else {
            Err(Errno::EACCES)
        }
    }
}

impl Export for Files {
    type Node = Node;
    type Handle = ();

    fn requires_authentication(&self) -> bool {
        true
    }

    fn attach(&mut self, context: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        let role = self.role(context.connection)?;
        if self.end.is_some() {
            return Err(Errno::ESTALE);
        }
        if self.peer(role).attached {
            return Err(EBUSY);
        }
        self.peer(role).attached = true;
        Ok(Attachment {
            root: Node { role, file: false },
            epoch: Epoch(self.lease),
        })
    }

    fn wire_reset(&mut self, connection: ConnectionId) {
        if let Ok(role) = self.role(connection)
            && self.peer(role).attached
        {
            self.retire(End::PeerLost);
        }
    }

    fn connection_closed(&mut self, connection: ConnectionId) {
        if let Ok(role) = self.role(connection) {
            self.peer(role).connection = None;
            self.retire(End::PeerLost);
        }
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        if access.epoch != Epoch(self.lease)
            || self.role(access.connection) != Ok(access.node.role)
            || (self.end.is_some()
                && !(access.node.file
                    && access.operation == Operation::Read
                    && self.peer(access.node.role).bound
                    && !self.peer(access.node.role).ended))
        {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }

    fn guard_read_delivery(&self, node: &Node) -> bool {
        node.file && self.end.is_none()
    }

    fn with_delivery<T>(
        &mut self,
        access: &Access<'_, Node>,
        deliver: impl FnOnce() -> T,
    ) -> Result<T, Errno> {
        // Allow a new End read, but never release an older buffered edit with it.
        if self.end.is_some() {
            return Err(Errno::ESTALE);
        }
        self.check(access)?;
        Ok(deliver())
    }

    fn lookup(&mut self, directory: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        if directory.file || name != WalkName::Child(directory.role.file()) {
            return Err(Errno::ENOENT);
        }
        Ok(Node {
            file: true,
            ..*directory
        })
    }

    fn describe(&self, node: &Node, _: Option<&()>) -> Entry {
        Entry {
            kind: if node.file {
                NodeKind::File
            } else {
                NodeKind::Directory
            },
            qid_path: (self.lease << 2) | ((node.role as u64) << 1) | u64::from(node.file),
            qid_version: 0,
            permissions: if node.file { 0o600 } else { 0o500 },
            size: 0,
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<(), Errno> {
        let access = flags.0 & (OpenFlags::ACCESS_MASK | OpenFlags::TRUNCATE | OpenFlags::APPEND);
        if !node.file {
            return if access == 0 {
                Ok(())
            } else {
                Err(Errno::EACCES)
            };
        }
        if access != 2 {
            return Err(Errno::EACCES);
        }
        let peer = self.peer(node.role);
        if peer.opened {
            return Err(EBUSY);
        }
        peer.opened = true;
        Ok(())
    }

    fn read(
        &mut self,
        node: &Node,
        _: &mut (),
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        if !node.file {
            return Err(Errno::EISDIR);
        }
        if offset != 0 || count < MAX_FRAME as u32 {
            return Err(Errno::EINVAL);
        }
        if !self.peer(node.role).bound {
            return Err(Errno::EACCES);
        }
        let bytes = if let Some(reason) = self.end {
            if self.peer(node.role).ended {
                return Err(Errno::ESTALE);
            }
            self.peer(node.role).ended = true;
            let mut terminal = Record::new(
                Kind::End,
                Identity {
                    lease: self.lease,
                    event: self.revision + 1,
                    revision: self.revision,
                },
            );
            terminal.code = reason as u16;
            terminal.encode()
        } else if let Some(next) = self.queue.front_mut()
            && next.recipient() == node.role
        {
            next.read = true;
            next.record.encode()
        } else {
            return Ok(ReadOutcome::Pending);
        };
        Ok(ReadOutcome::Ready(bytes.map_err(|_| Errno::EIO)?))
    }

    fn write(&mut self, node: &Node, _: &mut (), offset: u64, data: &[u8]) -> Result<u32, Errno> {
        if !node.file {
            return Err(Errno::EISDIR);
        }
        if offset != 0 {
            return Err(Errno::EINVAL);
        }
        let answer = Record::decode(data).map_err(|_| Errno::EINVAL)?;
        if !self.peer(node.role).bound {
            let flags = if node.role == Role::Editor {
                self.flags
            } else {
                TEXT | METHOD
            };
            if answer.kind != Kind::Bind || answer.flags != flags {
                return Err(Errno::EACCES);
            }
            self.peer(node.role).bound = true;
        } else if answer.kind == Kind::Bind {
            return Err(EBUSY);
        } else {
            self.answer(node.role, answer)?;
        }
        Ok(data.len() as u32)
    }

    fn readdir(
        &mut self,
        directory: &Node,
        _: &mut (),
        cookie: u64,
        max_entries: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        if cookie != 0 || max_entries == 0 {
            return Ok(Vec::new());
        }
        Ok(vec![DirEntry {
            name: directory.role.file().to_vec(),
            entry: self.describe(
                &Node {
                    file: true,
                    ..*directory
                },
                None,
            ),
            next: 1,
        }])
    }

    fn release(&mut self, node: Node, handle: Option<()>) {
        if node.file && handle.is_some() {
            self.retire(End::PeerLost);
        }
    }
}
