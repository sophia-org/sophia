//! File and fid lifecycle for one semantic lease. Each stream reaches its
//! own file alone. The parent owns every record and all lease state.
use super::*;
use sophia_9p::{
    Access, AttachContext, Attachment, DirEntry, Entry, Epoch, Export, NodeKind, OpenFlags,
    ReadOutcome, WalkName,
};

const EBUSY: Errno = Errno(16);

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Node {
    role: Role,
    file: bool,
}

impl Files {
    fn peer(&mut self, role: Role) -> &mut Peer {
        match role {
            Role::Producer => &mut self.producer,
            Role::Recipient => &mut self.recipient,
        }
    }

    fn role(&self, connection: ConnectionId) -> Result<Role, Errno> {
        if self.producer.connection == Some(connection) {
            Ok(Role::Producer)
        } else if self.recipient.connection == Some(connection) {
            Ok(Role::Recipient)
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
        if !context.uname.is_empty() || !context.aname.is_empty() {
            return Err(Errno::EACCES);
        }
        if !self.live() {
            return Err(Errno::ESTALE);
        }
        if std::mem::replace(&mut self.peer(role).attached, true) {
            return Err(EBUSY);
        }
        Ok(Attachment {
            root: Node { role, file: false },
            epoch: Epoch(self.lease),
        })
    }

    fn wire_reset(&mut self, connection: ConnectionId) {
        if let Ok(role) = self.role(connection)
            && self.peer(role).attached
        {
            self.ended = true;
        }
    }

    fn connection_closed(&mut self, connection: ConnectionId) {
        if let Ok(role) = self.role(connection) {
            self.peer(role).connection = None;
            self.ended = true;
        }
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        if !self.live()
            || access.epoch != Epoch(self.lease)
            || self.role(access.connection) != Ok(access.node.role)
        {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }

    fn guard_read_delivery(&self, node: &Node) -> bool {
        node.file
    }

    // `check` refuses once the lease has ended, so a buffered record is
    // never released after that.
    fn with_delivery<T>(
        &mut self,
        access: &Access<'_, Node>,
        deliver: impl FnOnce() -> T,
    ) -> Result<T, Errno> {
        self.check(access)?;
        Ok(deliver())
    }

    fn lookup(&mut self, directory: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        if directory.file || name != WalkName::Child(directory.role.name()) {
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
        if flags.0 != if node.file { 2 } else { 0 } {
            return Err(Errno::EACCES);
        }
        if node.file && std::mem::replace(&mut self.peer(node.role).opened, true) {
            return Err(EBUSY);
        }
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
        if offset != 0 || count as usize != SIZE {
            return Err(Errno::EINVAL);
        }
        Ok(ReadOutcome::Ready(self.read_record(node.role)?.to_vec()))
    }

    fn write(&mut self, node: &Node, _: &mut (), offset: u64, data: &[u8]) -> Result<u32, Errno> {
        if !node.file {
            return Err(Errno::EISDIR);
        }
        if offset != 0 || data.len() != SIZE {
            return Err(Errno::EINVAL);
        }
        self.write_record(node.role, data)?;
        Ok(SIZE as u32)
    }

    fn readdir(
        &mut self,
        directory: &Node,
        _: &mut (),
        cookie: u64,
        max_entries: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        if directory.file {
            return Err(Errno::ENOTDIR);
        }
        if cookie != 0 || max_entries == 0 {
            return Ok(Vec::new());
        }
        Ok(vec![DirEntry {
            name: directory.role.name().to_vec(),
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

    // The core releases every fid on clunk, wire reset and disconnect alike.
    fn release(&mut self, node: Node, handle: Option<()>) {
        if node.file && handle.is_some() {
            self.ended = true;
        }
    }
}
