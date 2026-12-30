//! Authentication fixture. Record the first shell bootstrap walk without serving any files.
use sophia_9p::{
    Access, AttachContext, Attachment, ConnectionId, Entry, Epoch, Errno, Export, NodeKind,
    OpenFlags, ReadOutcome, WalkName,
};
use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};

#[derive(Default)]
pub struct Root {
    qid: u64,
    pub api_requested: bool,
}

impl PreparedFileRoot for Root {
    type Node = ();
    fn publish(self) -> Attachment<()> {
        Attachment {
            root: (),
            epoch: Epoch(1),
        }
    }
}

impl ProtectedFiles for Root {
    type Prepared<'a> = Self;
    fn prepare_authenticated_root(&mut self, _: &AttachContext<'_>) -> Result<Self, Errno> {
        Ok(Self::default())
    }
    fn allocate_auth_qid(&mut self) -> Result<u64, Errno> {
        self.qid += 1;
        Ok(self.qid)
    }
    fn reset_authenticated_root(&mut self, _: ConnectionId) {}
}

impl Export for Root {
    type Node = ();
    type Handle = ();
    fn attach(&mut self, _: &AttachContext<'_>) -> Result<Attachment<()>, Errno> {
        Err(Errno::EACCES)
    }
    fn check(&mut self, _: &Access<'_, ()>) -> Result<(), Errno> {
        Ok(())
    }
    fn lookup(&mut self, _: &(), name: WalkName<'_>) -> Result<(), Errno> {
        self.api_requested = matches!(name, WalkName::Child(b"api"));
        Err(Errno::ENOENT)
    }
    fn describe(&self, _: &(), _: Option<&()>) -> Entry {
        Entry {
            kind: NodeKind::Directory,
            qid_path: 0,
            qid_version: 0,
            permissions: 0o500,
            size: 0,
        }
    }
    fn open(&mut self, _: &(), _: OpenFlags) -> Result<(), Errno> {
        Err(Errno::EACCES)
    }
    fn read(&mut self, _: &(), _: &mut (), _: u64, _: u32) -> Result<ReadOutcome, Errno> {
        Err(Errno::EACCES)
    }
    fn write(&mut self, _: &(), _: &mut (), _: u64, _: &[u8]) -> Result<u32, Errno> {
        Err(Errno::EACCES)
    }
    fn release(&mut self, _: (), _: Option<()>) {}
}
