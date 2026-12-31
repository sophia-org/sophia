//! The files of one service connection.
use super::*;
use crate::authenticated_files::{PreparedFileRoot, ProtectedFiles};
use sophia_9p::export::*;
use sophia_9p::journal::StagingBounds;
use sophia_9p::records::{OpenAccess, OpenFlags};

const EBUSY: Errno = Errno(16);
/// The smallest candidate, `Negotiate`.
const MIN_CANDIDATE_BYTES: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceFileNode {
    Root,
    Api,
    Limits,
    Events,
    Transaction,
    Submit,
    Ack,
    System,
    Battery,
    Volume,
    Network,
    Session,
    Theme,
    Settings,
    Status,
}

use ServiceFileNode as Node;

pub(super) const NODES: u64 = Node::Status as u64 + 1;

impl Node {
    fn service(self) -> Option<ServiceId> {
        match self {
            Node::System => Some(ServiceId::System),
            Node::Battery => Some(ServiceId::Battery),
            Node::Volume => Some(ServiceId::Volume),
            Node::Network => Some(ServiceId::Network),
            Node::Session => Some(ServiceId::Session),
            Node::Theme => Some(ServiceId::Theme),
            Node::Settings => Some(ServiceId::Settings),
            _ => None,
        }
    }
}

const ENTRIES: [(&[u8], Node); 14] = [
    (b"api", Node::Api),
    (b"limits", Node::Limits),
    (b"events", Node::Events),
    (b"transaction", Node::Transaction),
    (b"submit", Node::Submit),
    (b"ack", Node::Ack),
    (b"system", Node::System),
    (b"battery", Node::Battery),
    (b"volume", Node::Volume),
    (b"network", Node::Network),
    (b"session", Node::Session),
    (b"theme", Node::Theme),
    (b"settings", Node::Settings),
    (b"status", Node::Status),
];

pub struct ServiceFileHandle(Handle);

enum Handle {
    Plain,
    Service(ServiceId, Arc<Object>),
    Transaction(u64),
    /// The line as it stood when this fid opened.
    Status(String),
}

fn slice(bytes: &[u8], offset: u64, count: u32) -> Vec<u8> {
    let start = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(bytes.len());
    bytes[start..start.saturating_add(count as usize).min(bytes.len())].to_vec()
}

impl ServiceFileExport {
    fn entries(&self) -> impl Iterator<Item = (&'static [u8], Node)> {
        let reader = self.profile == ServiceProfile::Reader;
        ENTRIES.into_iter().filter(move |(_, node)| {
            node.service().is_none_or(|service| {
                reader && self.told.iter().any(|told| told.service == service)
            })
        })
    }

    fn status(&self) -> String {
        let selected = self
            .selected()
            .map_or("none".into(), |revision| revision.to_string());
        let journal = self.journal.position();
        format!(
            "sophia-service-status version=1 epoch={} selected={selected} journal_records={} journal_bytes={}\n",
            self.epoch, journal.records, journal.bytes
        )
    }

    fn staged(&self, id: u64) -> Option<&Staging> {
        self.staging.as_ref().filter(|staging| staging.handle == id)
    }
}

impl Export for ServiceFileExport {
    type Node = Node;
    type Handle = ServiceFileHandle;

    /// Launch authentication is the only way in.
    fn attach(&mut self, _: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        Err(Errno::EACCES)
    }

    fn connection_closed(&mut self, connection: ConnectionId) {
        if self.connection == Some(connection) {
            self.revoke(Instant::now());
        }
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        self.live(Instant::now())?;
        if !self.attached
            || access.epoch != Epoch(self.epoch)
            || self.connection != Some(access.connection)
        {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }

    fn lookup(&mut self, directory: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        if *directory != Node::Root {
            return Err(Errno::ENOTDIR);
        }
        match name {
            WalkName::Parent => Ok(Node::Root),
            WalkName::Child(name) => self
                .entries()
                .find(|(entry, _)| *entry == name)
                .map(|(_, node)| node)
                .ok_or(Errno::ENOENT),
        }
    }

    fn describe(&self, node: &Node, handle: Option<&ServiceFileHandle>) -> Entry {
        let mut qid_path = self.base + *node as u64;
        let size = match (node, handle.map(|handle| &handle.0)) {
            (Node::Api, _) => self.api.len(),
            (Node::Limits, _) => self.limits_bytes.len(),
            (Node::Events, _) => self.journal.size() as usize,
            (Node::Status, Some(Handle::Status(line))) => line.len(),
            (node, handle) if node.service().is_some() => {
                let object = match handle {
                    Some(Handle::Service(_, object)) => Some(object),
                    _ => self
                        .told
                        .iter()
                        .find(|told| Some(told.service) == node.service())
                        .and_then(|told| told.object.as_ref()),
                };
                object.map_or(0, |object| {
                    qid_path = object.qid;
                    object.size()
                })
            }
            (Node::Transaction, Some(Handle::Transaction(id))) => {
                qid_path = *id;
                self.staged(*id).map_or(0, |staging| staging.bytes.len())
            }
            _ => 0,
        };
        Entry {
            kind: if *node == Node::Root {
                NodeKind::Directory
            } else {
                NodeKind::File
            },
            qid_path,
            qid_version: 0,
            size: size as u64,
            permissions: match node {
                Node::Root => 0o500,
                Node::Transaction => 0o600,
                Node::Submit | Node::Ack => 0o200,
                _ => 0o400,
            },
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<ServiceFileHandle, Errno> {
        self.live(Instant::now())?;
        let access = flags.access().ok_or(Errno::EINVAL)?;
        let allowed = match node {
            Node::Transaction => access == OpenAccess::ReadWrite,
            Node::Submit | Node::Ack => access == OpenAccess::Write,
            _ => access == OpenAccess::Read,
        };
        if !allowed || flags.truncate() || flags.append() {
            return Err(Errno::EACCES);
        }
        let handle = match node {
            node if let Some(service) = node.service() => {
                if !self.speaks(service) || self.profile != ServiceProfile::Reader {
                    return Err(Errno::EACCES);
                }
                let index = self
                    .told
                    .iter()
                    .position(|told| told.service == service)
                    .ok_or(Errno::EACCES)?;
                if self.told[index].object_open {
                    return Err(EBUSY);
                }
                let object = self.newest(index)?.ok_or(Errno::EAGAIN)?;
                self.told[index].object_open = true;
                Handle::Service(service, object)
            }
            Node::Transaction => {
                if self.phase == Phase::Refused {
                    return Err(Errno::EACCES);
                }
                if self.staging.is_some() || self.receipt.is_some() {
                    return Err(EBUSY);
                }
                let id = self.service.0.qids.allocate(1)?;
                self.staging = Some(Staging::new(
                    id,
                    StagingBounds {
                        header_bytes: MIN_CANDIDATE_BYTES,
                        max_bytes: SERVICE_FILE_MAX_RECORD_BYTES,
                        assembly: Duration::from_millis(self.limits.assembly_timeout_ms.into()),
                    },
                ));
                self.staged_submitted = false;
                Handle::Transaction(id)
            }
            Node::Status => Handle::Status(self.status()),
            _ => Handle::Plain,
        };
        Ok(ServiceFileHandle(handle))
    }

    fn read(
        &mut self,
        node: &Node,
        handle: &mut ServiceFileHandle,
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        self.live(Instant::now())?;
        let bytes = match (node, &handle.0) {
            (Node::Api, _) => self.api.as_bytes(),
            (Node::Limits, _) => &self.limits_bytes,
            (Node::Events, _) => {
                self.perform(offset, count, Instant::now())?;
                return self.reads.read(&self.journal, offset, count);
            }
            (Node::Status, Handle::Status(line)) => line.as_bytes(),
            (_, Handle::Service(_, object)) => {
                let mut bytes = slice(&object.bytes, offset, count);
                let rest = count - bytes.len() as u32;
                let offset = offset.saturating_sub(object.bytes.len() as u64);
                bytes.extend(slice(&object.contents, offset, rest));
                return Ok(ReadOutcome::Ready(bytes));
            }
            (Node::Transaction, Handle::Transaction(id)) => {
                &self.staged(*id).ok_or(Errno::ESTALE)?.bytes
            }
            _ => return Err(Errno::EACCES),
        };
        Ok(ReadOutcome::Ready(slice(bytes, offset, count)))
    }

    fn write(
        &mut self,
        node: &Node,
        handle: &mut ServiceFileHandle,
        offset: u64,
        data: &[u8],
    ) -> Result<u32, Errno> {
        let now = Instant::now();
        self.live(now)?;
        match (node, &handle.0) {
            (Node::Transaction, Handle::Transaction(id)) => {
                if self.staged_submitted {
                    return Err(Errno::EACCES);
                }
                return self
                    .staging
                    .as_mut()
                    .filter(|staging| staging.handle == *id)
                    .ok_or(Errno::ESTALE)?
                    .write(offset, data, now);
            }
            (Node::Submit, _) if offset == 0 => self.submit(data, now)?,
            (Node::Ack, _) if offset == 0 => self.acknowledge(data, now)?,
            _ => return Err(Errno::EINVAL),
        }
        Ok(data.len() as u32)
    }

    fn readdir(
        &mut self,
        directory: &Node,
        _handle: &mut ServiceFileHandle,
        cookie: u64,
        max_entries: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        if *directory != Node::Root {
            return Err(Errno::ENOTDIR);
        }
        Ok(self
            .entries()
            .zip(1..)
            .filter(|(_, next)| *next > cookie)
            .take(max_entries)
            .map(|((name, node), next)| DirEntry {
                name: name.to_vec(),
                entry: self.describe(&node, None),
                next,
            })
            .collect())
    }

    fn release(&mut self, _node: Node, handle: Option<ServiceFileHandle>) {
        match handle.map(|handle| handle.0) {
            Some(Handle::Service(service, _)) => {
                if let Some(told) = self.told(service) {
                    told.object_open = false;
                }
            }
            Some(Handle::Transaction(id)) if self.staged(id).is_some() => {
                self.staging = None;
                self.staged_submitted = false;
            }
            _ => {}
        }
    }
}

/// The exclusive borrow keeps the grant fixed until publication. Dropping a
/// preparation has no effect.
pub struct ServiceFileAttachment<'a> {
    attached: &'a mut bool,
    bound: &'a mut Option<ConnectionId>,
    connection: ConnectionId,
    epoch: Epoch,
}

impl PreparedFileRoot for ServiceFileAttachment<'_> {
    type Node = Node;

    fn publish(self) -> Attachment<Node> {
        *self.attached = true;
        *self.bound = Some(self.connection);
        Attachment {
            root: Node::Root,
            epoch: self.epoch,
        }
    }
}

impl ProtectedFiles for ServiceFileExport {
    type Prepared<'a> = ServiceFileAttachment<'a>;

    fn prepare_authenticated_root(
        &mut self,
        context: &AttachContext<'_>,
    ) -> Result<Self::Prepared<'_>, Errno> {
        self.live(Instant::now())?;
        if self.attached
            || self
                .connection
                .is_some_and(|bound| bound != context.connection)
        {
            return Err(Errno::EACCES);
        }
        Ok(ServiceFileAttachment {
            attached: &mut self.attached,
            bound: &mut self.connection,
            connection: context.connection,
            epoch: Epoch(self.epoch),
        })
    }

    fn allocate_auth_qid(&mut self) -> Result<u64, Errno> {
        self.service.0.qids.allocate(1)
    }

    fn reset_authenticated_root(&mut self, connection: ConnectionId) {
        if self.connection == Some(connection) {
            self.attached = false;
        }
    }
}
