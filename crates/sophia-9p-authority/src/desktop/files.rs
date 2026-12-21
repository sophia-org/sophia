//! File and fid lifecycle for one desktop lease. Each right has its own
//! stream and reaches its own file alone. The parent owns every record,
//! the frame pin and all lease state.
use super::*;
use sophia_9p::{
    Access, AttachContext, Attachment, DirEntry, Entry, Epoch, Export, NodeKind, OpenFlags,
    WalkName,
};

const EBUSY: Errno = Errno(16);
const EVENT: usize = 48;
const RESULT: u32 = 16;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Node {
    role: Role,
    file: bool,
    /// Zero on every fid. Set only on the snapshot that guards a frames
    /// reply, so that reply cannot leave after the topology changes.
    topology: u64,
}

impl Files {
    fn peer(&mut self, role: Role) -> &mut Peer {
        match role {
            Role::Input => &mut self.input,
            Role::Frames => &mut self.frames,
        }
    }

    fn role(&self, connection: ConnectionId) -> Result<Role, Errno> {
        if self.input.connection == Some(connection) {
            Ok(Role::Input)
        } else if self.frames.connection == Some(connection) {
            Ok(Role::Frames)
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
            root: Node {
                role,
                file: false,
                topology: 0,
            },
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
        let node = access.node;
        if !self.live()
            || access.epoch != Epoch(self.lease)
            || self.role(access.connection) != Ok(node.role)
            || (node.topology != 0 && node.topology != self.topology)
        {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }

    fn guard_read_delivery(&self, node: &Node) -> bool {
        node.file
    }

    fn read_delivery_node(&self, node: &Node) -> Node {
        Node {
            topology: if node.role == Role::Frames {
                self.topology
            } else {
                0
            },
            ..*node
        }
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
            permissions: match (node.file, node.role) {
                (false, _) => 0o500,
                (true, Role::Input) => 0o600,
                (true, Role::Frames) => 0o400,
            },
            size: 0,
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<(), Errno> {
        let wanted = if node.file && node.role == Role::Input {
            2
        } else {
            0
        };
        if flags.0 != wanted {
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
        match (node.file, node.role) {
            (false, _) => Err(Errno::EISDIR),
            (true, Role::Frames) => self.pixels(offset, count),
            (true, Role::Input) if offset != 0 || count != RESULT => Err(Errno::EINVAL),
            (true, Role::Input) => Ok(self.result()),
        }
    }

    fn write(&mut self, node: &Node, _: &mut (), offset: u64, data: &[u8]) -> Result<u32, Errno> {
        match (node.file, node.role) {
            (false, _) => Err(Errno::EISDIR),
            (true, Role::Frames) => Err(Errno::EACCES),
            (true, Role::Input) if offset != 0 || data.len() != EVENT => Err(Errno::EINVAL),
            (true, Role::Input) => {
                self.submit(data)?;
                Ok(EVENT as u32)
            }
        }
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
