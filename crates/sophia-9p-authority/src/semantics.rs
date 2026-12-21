//! One application-supplied toggle and one separately authorized recipient.
//! Only the disposable service uses this private protocol.
use std::io;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use sophia_9p::{ConnectionId, Errno, Limits, unix::Server};
use sophia_protocol::{ClientAdmissionContext, NamespaceProfile};

use crate::driver::Target;

mod files;

const SIZE: usize = 24;
const SNAPSHOT: u8 = 1;
const ACTIVATE: u8 = 2;
const COMPLETE: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Producer,
    Recipient,
}

impl Role {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Producer => b"offers-v1",
            Self::Recipient => b"semantics-v1",
        }
    }
}

#[derive(Default)]
struct Peer {
    connection: Option<ConnectionId>,
    attached: bool,
    opened: bool,
}

/// Owner-issued. Each replacement, including a change in permissions,
/// requires fresh streams and a new lease number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scope {
    pub lease: u64,
    pub target: Target,
    pub recipient: ClientAdmissionContext,
    pub activate: bool,
    pub expires: Instant,
}

/// A new publication supersedes any pending activation of the old state.
struct Files {
    producer: Peer,
    recipient: Peer,
    lease: u64,
    expires: Instant,
    ended: bool,
    allow_actions: bool,
    revision: u64,
    checked: bool,
    enabled: bool,
    request: Option<Request>,
}

struct Request {
    read: bool,
    deadline: Instant,
}

impl Files {
    fn live(&self) -> bool {
        let now = Instant::now();
        !self.ended && now < self.expires && self.request.as_ref().is_none_or(|r| now < r.deadline)
    }

    fn read_record(&mut self, role: Role) -> Result<[u8; SIZE], Errno> {
        let mut record = [0; SIZE];
        match role {
            Role::Producer => {
                self.request.as_mut().ok_or(Errno::EAGAIN)?.read = true;
                record[0] = ACTIVATE;
            }
            Role::Recipient => {
                if self.revision == 0 {
                    return Err(Errno::EAGAIN);
                }
                record[0] = SNAPSHOT;
                record[1] = u8::from(self.checked);
                record[2] = u8::from(self.enabled && self.allow_actions);
            }
        }
        record[8..16].copy_from_slice(&self.lease.to_le_bytes());
        record[16..].copy_from_slice(&self.revision.to_le_bytes());
        Ok(record)
    }

    fn write_record(&mut self, role: Role, data: &[u8]) -> Result<(), Errno> {
        let record: &[u8; SIZE] = data.try_into().map_err(|_| Errno::EINVAL)?;
        let [kind, checked @ 0..=1, enabled @ 0..=1, 0, 0, 0, 0, 0, ..] = *record else {
            return Err(Errno::EINVAL);
        };
        if record[8..16] != self.lease.to_le_bytes() {
            return Err(Errno::ESTALE);
        }
        let revision = u64::from_le_bytes(record[16..].try_into().unwrap());
        match (role, kind) {
            (Role::Producer, SNAPSHOT | COMPLETE) => {
                if self.revision.checked_add(1) != Some(revision) {
                    return Err(Errno::ESTALE);
                }
                if kind == COMPLETE {
                    let request = self.request.as_ref().ok_or(Errno::ESTALE)?;
                    if !request.read || request.deadline <= Instant::now() {
                        return Err(Errno::ESTALE);
                    }
                    if (checked != 0) == self.checked {
                        return Err(Errno::EINVAL);
                    }
                }
                self.request = None;
                self.revision = revision;
                self.checked = checked != 0;
                self.enabled = enabled != 0;
            }
            (Role::Recipient, ACTIVATE) if checked == 0 && enabled == 0 => {
                if !self.allow_actions || !self.enabled {
                    return Err(Errno::EACCES);
                }
                if revision != self.revision || revision == u64::MAX {
                    return Err(Errno::ESTALE);
                }
                if self.request.is_some() {
                    return Err(Errno::EAGAIN);
                }
                self.request = Some(Request {
                    read: false,
                    deadline: Instant::now() + Duration::from_secs(2),
                });
            }
            _ => return Err(Errno::EINVAL),
        }
        Ok(())
    }
}

/// The owner holds current presentation and authorization stable through
/// each nonblocking turn. A failed turn drops the server and both streams.
pub struct SemanticService {
    scope: Scope,
    server: Option<Server<Files>>,
}

impl SemanticService {
    /// The owner must authenticate each stream as the corresponding party.
    pub fn start(scope: Scope, producer: UnixStream, recipient: UnixStream) -> io::Result<Self> {
        let app = scope.target.application;
        if !(1..=u64::MAX >> 2).contains(&scope.lease)
            || !scope.target.surface.is_valid()
            || !app.is_valid()
            || app.namespace.profile != NamespaceProfile::Confined
            || scope.recipient.namespace.profile != NamespaceProfile::Confined
            || app.namespace.id == scope.recipient.namespace.id
            || !scope.recipient.is_valid()
            || app.client_id == scope.recipient.client_id
            || app.auth_provenance.session_generation
                != scope.recipient.auth_provenance.session_generation
            || scope.expires <= Instant::now()
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let files = Files {
            producer: Peer::default(),
            recipient: Peer::default(),
            lease: scope.lease,
            expires: scope.expires,
            ended: false,
            allow_actions: scope.activate,
            revision: 0,
            checked: false,
            enabled: false,
            request: None,
        };
        let limits = Limits::new(8192, 1024, 4, 4, 16384, 2).expect("fixed semantics limits");
        let mut server = Server::new(files, limits)?;
        let id = server.adopt(producer).map_err(|e| e.error)?;
        server.export_mut().producer.connection = Some(id);
        let id = server.adopt(recipient).map_err(|e| e.error)?;
        server.export_mut().recipient.connection = Some(id);
        Ok(Self {
            scope,
            server: Some(server),
        })
    }

    /// Pass None on loss of authorization, presentation, custody or focus.
    /// Returning false is terminal even if the old scope becomes current again.
    pub fn turn(&mut self, current: Option<Scope>) -> io::Result<bool> {
        let Some(mut server) = self.server.take() else {
            return Ok(false);
        };
        if current != Some(self.scope) || !server.export().live() {
            return Ok(false);
        }
        server.turn(Some(Duration::ZERO))?;
        server.flush()?;
        if !server.export().live() {
            return Ok(false);
        }
        self.server = Some(server);
        Ok(true)
    }
}
