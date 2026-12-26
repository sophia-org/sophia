//! Authenticated private status. Only the stream fixture enables a
//! one-shot fixed-size producer report after its last acknowledgment.
use super::{app, stream, wire::CONTENT};
use crate::storage;
use sophia_9p::{
    Access, AttachContext, Attachment, ConnectionId, Entry, Epoch, Errno, Export, NodeKind,
    ReadOutcome, WalkName, records::OpenFlags,
};
use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};

#[derive(Default)]
pub(super) struct Status {
    next_qid: u64,
    pub reads: usize,
    pub pending: bool,
    pub plan: Option<stream::Plan>,
    pub report: Option<stream::Report>,
    pub frame_wait: bool,
    pub approved_frames: Option<usize>,
    pub input: Option<app::Input>,
    acknowledged: usize,
    pub release: bool,
    pub resets: usize,
    pub initial_resets: usize,
}

#[derive(Clone, Eq, PartialEq)]
pub(super) enum Node {
    Root,
    Status,
    Report,
    Key,
}

impl Status {
    pub fn count(&self, phase: usize) -> usize {
        self.input.as_ref().map_or_else(
            || stream::count(self.plan, phase),
            |input| input.count(phase),
        )
    }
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
        self.next_qid.checked_add(4).ok_or(Errno::EIO)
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
            (Node::Root, WalkName::Child(b"key")) if self.input.is_some() => Ok(Node::Key),
            (Node::Root, WalkName::Child(b"report")) if self.plan.is_some() && self.reads == 2 => {
                Ok(Node::Report)
            }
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
            Node::Key => Entry {
                kind: NodeKind::File,
                qid_path: 4,
                qid_version: 0,
                permissions: 0o400,
                size: 2,
            },
            Node::Report => Entry {
                kind: NodeKind::File,
                qid_path: 3,
                qid_version: 0,
                permissions: 0o200,
                size: stream::REPORT_BYTES as u64,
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
        if *node == Node::Report
            && flags.0 == 1
            && self.plan.is_some()
            && self.reads == 2
            && self.report.is_none()
        {
            return Ok(());
        }
        if *node == Node::Key && flags.0 == 0 && self.input.is_some() {
            return Ok(());
        }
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
        if *node == Node::Key {
            if self.reads == 1 && self.resets == self.initial_resets {
                return Err(Errno::EACCES);
            }
            let input = self.input.as_mut().ok_or(Errno::EACCES)?;
            return input
                .read(self.reads, self.acknowledged, offset, count)
                .map(ReadOutcome::Ready);
        }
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
        // Each tag releases one exact offer. Only a completed batch
        // advances the attach/reset script. The status-only mode is unchanged.
        let data = if let Some(approved) = self.approved_frames {
            let step = self
                .acknowledged
                .checked_sub(self.reads * self.count(0))
                .ok_or(Errno::EIO)?;
            let batch = self.count(self.reads);
            if self.input.as_ref().is_some_and(|i| !i.pending) {
                return Err(Errno::EINVAL);
            }
            if step >= batch {
                return Err(Errno::EIO);
            }
            if offset != storage::offset(self.reads, step) || (count as usize) < CONTENT.len() {
                return Err(Errno::EINVAL);
            }
            if approved == self.acknowledged {
                self.frame_wait = true;
                return Ok(ReadOutcome::Pending);
            }
            if approved != self.acknowledged + 1 {
                return Err(Errno::EIO);
            }
            self.acknowledged += 1;
            if let Some(input) = &mut self.input {
                input.pending = false;
            }
            if step + 1 != batch {
                return Ok(ReadOutcome::Ready(CONTENT.to_vec()));
            }
            CONTENT
        } else {
            CONTENT.get(offset as usize..).unwrap_or_default()
        };
        if self.reads == 0 {
            self.initial_resets = self.resets;
        }
        self.reads += 1;
        Ok(ReadOutcome::Ready(
            data[..data.len().min(count as usize)].to_vec(),
        ))
    }
    fn write(&mut self, node: &Node, _: &mut (), offset: u64, data: &[u8]) -> Result<u32, Errno> {
        let plan = self.plan.ok_or(Errno::EACCES)?;
        if *node != Node::Report || offset != 0 || self.reads != 2 || self.report.is_some() {
            return Err(Errno::EACCES);
        }
        self.report = Some(stream::Report::decode(plan, data).ok_or(Errno::EINVAL)?);
        Ok(data.len() as u32)
    }
    fn release(&mut self, _: Node, _: Option<()>) {}
}
