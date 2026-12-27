//! The 9P application frontend's export (`sophia-9p-authority`).
//!
//! The application scaffold serves an empty root. The separate [text]
//! trial needs preassigned connections and a presented focus from Session.
//! The private [driver] receives a separate stream for one target namespace.
//! The [surface] fixture serves a confined native witness.
//! The [semantics] trial offers a single opt-in accessible toggle.
//! The draft [windows] export refuses every Create and has no owner yet.
//! All use the shared `sophia-9p` wire core.
//!
//! See `docs/sophia-9p-authority.md`.

use std::collections::BTreeMap;

use sophia_9p::{
    Access, AttachContext, Attachment, ConnectionId, DirEntry, Entry, Epoch, Errno, Export,
    NodeKind, OpenFlags, ReadOutcome, WalkName,
};
use sophia_protocol::{ClientAdmissionContext, ClientAdmissionId};

#[cfg(unix)]
pub mod desktop;
#[cfg(unix)]
pub mod driver;
#[cfg(unix)]
pub mod semantics;
#[cfg(unix)]
pub mod surface;
pub mod text;
pub mod windows;

/// The root of one admitted client's tree. It carries the admission it was
/// derived from, so a fid can never name another client's root.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ApplicationRoot(ClientAdmissionId);

/// Why an admission was not bound.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdmissionRefusal {
    /// The record is not structurally valid.
    Invalid,
    /// The connection already holds an admission; revoke it first.
    AlreadyAdmitted,
    /// A different admission requires a new connection.
    DifferentAdmission,
    /// No unused epoch remains.
    EpochExhausted,
}

struct Admitted {
    admission: ClientAdmissionContext,
    live_epoch: Option<Epoch>,
}

/// Serves each admitted connection its own root.
///
/// The owner that runs this export decides who is admitted and for how long.
/// It binds an admission to the connection it trusts with
/// [`ApplicationExport::admit`] and ends it with
/// [`ApplicationExport::revoke`]. Nothing a client says in `Tattach` selects
/// a root or an admission.
#[derive(Default)]
pub struct ApplicationExport {
    admitted: BTreeMap<ConnectionId, Admitted>,
    epochs: u64,
}

impl ApplicationExport {
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds `admission` to `connection` under a new epoch.
    pub fn admit(
        &mut self,
        connection: ConnectionId,
        admission: ClientAdmissionContext,
    ) -> Result<(), AdmissionRefusal> {
        if !admission.is_valid() {
            return Err(AdmissionRefusal::Invalid);
        }
        if let Some(bound) = self.admitted.get(&connection) {
            if bound.live_epoch.is_some() {
                return Err(AdmissionRefusal::AlreadyAdmitted);
            }
            if bound.admission != admission {
                return Err(AdmissionRefusal::DifferentAdmission);
            }
        }
        let epoch = self.next_epoch().ok_or(AdmissionRefusal::EpochExhausted)?;
        self.admitted.insert(
            connection,
            Admitted {
                admission,
                live_epoch: Some(epoch),
            },
        );
        Ok(())
    }

    /// Epochs are never reused, so a fid from a revoked admission cannot
    /// match a later one on the same connection.
    fn next_epoch(&mut self) -> Option<Epoch> {
        self.epochs = self.epochs.checked_add(1)?;
        Some(Epoch(self.epochs))
    }

    /// Ends the connection's admission. Fids already attached are refused
    /// from the next operation on. False if there was none.
    pub fn revoke(&mut self, connection: ConnectionId) -> bool {
        // Only connection_closed releases the identity bound to this transport.
        self.admitted
            .get_mut(&connection)
            .and_then(|bound| bound.live_epoch.take())
            .is_some()
    }

    pub fn admission(&self, connection: ConnectionId) -> Option<ClientAdmissionContext> {
        self.admitted
            .get(&connection)
            .filter(|bound| bound.live_epoch.is_some())
            .map(|bound| bound.admission)
    }

    fn live_epoch(&self, connection: ConnectionId) -> Option<Epoch> {
        self.admitted.get(&connection)?.live_epoch
    }
}

impl Export for ApplicationExport {
    type Node = ApplicationRoot;
    type Handle = ();

    fn requires_authentication(&self) -> bool {
        true
    }

    fn attach(&mut self, context: &AttachContext<'_>) -> Result<Attachment<Self::Node>, Errno> {
        // uname, aname and n_uname are claims and are not read.
        let bound = self
            .admitted
            .get(&context.connection)
            .ok_or(Errno::EACCES)?;
        Ok(Attachment {
            root: ApplicationRoot(bound.admission.client_id),
            epoch: bound.live_epoch.ok_or(Errno::EACCES)?,
        })
    }

    fn connection_closed(&mut self, connection: ConnectionId) {
        self.admitted.remove(&connection);
    }

    fn check(&mut self, access: &Access<'_, Self::Node>) -> Result<(), Errno> {
        match self.admitted.get(&access.connection) {
            Some(bound)
                if bound.live_epoch == Some(access.epoch)
                    && bound.admission.client_id == access.node.0 =>
            {
                Ok(())
            }
            _ => Err(Errno::ESTALE),
        }
    }

    fn lookup(
        &mut self,
        _directory: &Self::Node,
        _name: WalkName<'_>,
    ) -> Result<Self::Node, Errno> {
        Err(Errno::ENOENT)
    }

    fn describe(&self, node: &Self::Node, _handle: Option<&Self::Handle>) -> Entry {
        Entry {
            kind: NodeKind::Directory,
            // Admission identities are unique, so the path is never reused.
            qid_path: node.0.raw(),
            qid_version: 0,
            permissions: 0o500,
            size: 0,
        }
    }

    fn open(&mut self, _node: &Self::Node, flags: OpenFlags) -> Result<Self::Handle, Errno> {
        if flags.0 & (OpenFlags::ACCESS_MASK | OpenFlags::TRUNCATE | OpenFlags::APPEND) != 0 {
            return Err(Errno::EACCES);
        }
        Ok(())
    }

    fn read(
        &mut self,
        _node: &Self::Node,
        _handle: &mut Self::Handle,
        _offset: u64,
        _count: u32,
    ) -> Result<ReadOutcome, Errno> {
        Err(Errno::EISDIR)
    }

    fn write(
        &mut self,
        _node: &Self::Node,
        _handle: &mut Self::Handle,
        _offset: u64,
        _data: &[u8],
    ) -> Result<u32, Errno> {
        Err(Errno::EACCES)
    }

    fn readdir(
        &mut self,
        _directory: &Self::Node,
        _handle: &mut Self::Handle,
        _cookie: u64,
        _max_entries: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        Ok(Vec::new())
    }

    fn release(&mut self, _node: Self::Node, _handle: Option<Self::Handle>) {}
}
