//! One read-only node, available only through the authenticated root.
use sophia_9p::{
    Access, AttachContext, Attachment, ConnectionId, Entry, Epoch, Errno, Export, NodeKind,
    ReadOutcome, WalkName, records::OpenFlags,
};
use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};

pub(super) const CONTENT: &[u8] = b"ready\n";

#[derive(Default)]
pub(super) struct Status {
    next_qid: u64,
    pub reads: usize,
    pub pending: bool,
    pub frame_wait: bool,
    pub approved_frames: Option<usize>,
    pub release: bool,
    pub resets: usize,
    pub initial_resets: usize,
}

#[derive(Clone, Eq, PartialEq)]
pub(super) enum Node {
    Root,
    Status,
}

pub(super) struct Root;
impl PreparedFileRoot for Root {
    type Node = Node;
    fn publish(self) -> Attachment<Node> {
        Attachment {
            root: Node::Root,
            epoch: Epoch(1),
        }
    }
}
impl ProtectedFiles for Status {
    type Prepared<'a> = Root;
    fn prepare_authenticated_root(&mut self, _: &AttachContext<'_>) -> Result<Root, Errno> {
        Ok(Root)
    }
    fn allocate_auth_qid(&mut self) -> Result<u64, Errno> {
        self.next_qid = self.next_qid.checked_add(1).ok_or(Errno::EIO)?;
        self.next_qid.checked_add(2).ok_or(Errno::EIO)
    }
    fn reset_authenticated_root(&mut self, _: ConnectionId) {
        self.resets += 1;
    }
}
impl Export for Status {
    type Node = Node;
    type Handle = ();
    fn attach(&mut self, _: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        Err(Errno::EACCES)
    }
    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        if access.epoch != Epoch(1) {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }
    fn lookup(&mut self, node: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        match (node, name) {
            (Node::Root, WalkName::Child(b"status")) => Ok(Node::Status),
            _ => Err(Errno::ENOENT),
        }
    }
    fn describe(&self, node: &Node, _: Option<&()>) -> Entry {
        match node {
            Node::Root => Entry {
                kind: NodeKind::Directory,
                qid_path: 1,
                qid_version: 0,
                permissions: 0o500,
                size: 0,
            },
            Node::Status => Entry {
                kind: NodeKind::File,
                qid_path: 2,
                qid_version: 0,
                permissions: 0o400,
                size: CONTENT.len() as u64,
            },
        }
    }
    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<(), Errno> {
        if *node != Node::Status || flags.0 != 0 {
            return Err(Errno::EACCES);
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
        if *node != Node::Status {
            return Err(Errno::EACCES);
        }
        if self.reads == 2 {
            self.pending = true;
            if !self.release {
                return Ok(ReadOutcome::Pending);
            }
            return Ok(ReadOutcome::Ready(Vec::new()));
        }
        // Withhold the reply until Session consumes this exact snapshot.
        if self.approved_frames == Some(self.reads) {
            self.frame_wait = true;
            return Ok(ReadOutcome::Pending);
        }
        let data = CONTENT.get(offset as usize..).unwrap_or_default();
        if self.reads == 0 {
            self.initial_resets = self.resets;
        }
        self.reads += 1;
        Ok(ReadOutcome::Ready(
            data[..data.len().min(count as usize)].to_vec(),
        ))
    }
    fn write(&mut self, _: &Node, _: &mut (), _: u64, _: &[u8]) -> Result<u32, Errno> {
        Err(Errno::EACCES)
    }
    fn release(&mut self, _: Node, _: Option<()>) {}
}
