//! One presented text lease on dedicated, already authenticated streams.
//! Session owns the binding, monotonically advances time before each turn
//! and ends the service when the presented focus changes.
use std::collections::VecDeque;
use std::io;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use sophia_9p::unix::Server;
use sophia_9p::{ConnectionId, Errno, Limits};
use sophia_protocol::ClientAdmissionContext;
use sophia_text_protocol::{Identity, KEYS, Kind, METHOD, REPEAT, Record, Role, Selection, TEXT};

mod files;
#[cfg(all(test, unix))]
#[path = "../tests/support/text.rs"]
mod tests;

const CAPACITY: usize = 16;
const RECEIPT_MS: u64 = 2_000;

pub struct Participant {
    pub admission: ClientAdmissionContext,
    pub stream: UnixStream,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum End {
    Replaced = 1,
    OutputLost,
    Revoked,
    Expired,
    Pressure,
    DeviceRemoved,
    PeerLost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Transition {
    Press = 1,
    Repeat,
    Release,
}

/// A routed transition from the input owner. The physical record and the
/// edit share capacity admission, even when the editor requested both.
pub struct Stroke {
    pub transition: Transition,
    pub device: u64,
    pub keycode: u32,
    pub keysym: u32,
    pub modifiers: u16,
    pub edit: Option<Edit>,
}

pub enum Edit {
    Insert(String),
    Cancel,
    MoveOrDelete(u16),
}

struct Pending {
    record: Record,
    deadline: u64,
    read: bool,
}

#[derive(Default)]
struct Peer {
    connection: Option<ConnectionId>,
    attached: bool,
    opened: bool,
    bound: bool,
    ended: bool,
}

struct Files {
    editor: Peer,
    method: Peer,
    flags: u16,
    lease: u64,
    now: u64,
    revision: u64,
    context: String,
    selection: Selection,
    queue: VecDeque<Pending>,
    end: Option<End>,
}

/// One server per lease. No listener, reconnect, or authority derived from attach names.
pub struct TextService(Server<Files>);

impl TextService {
    pub fn start(
        lease: u64,
        editor: Participant,
        keys: bool,
        method: Option<Participant>,
        now: u64,
    ) -> io::Result<Self> {
        if lease == 0
            || lease > u64::MAX >> 2
            || !editor.admission.is_valid()
            || method.as_ref().is_some_and(|m| {
                !m.admission.is_valid() || m.admission.client_id == editor.admission.client_id
            })
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let flags = TEXT | if keys { KEYS } else { 0 } | if method.is_some() { METHOD } else { 0 };
        let files = Files::new(lease, flags, now);
        let limits = Limits::new(8192, 1024, 4, 4, 16384, 2).expect("fixed text limits");
        let mut server = Server::new(files, limits)?;
        let id = server.adopt(editor.stream).map_err(|e| e.error)?;
        server.export_mut().editor.connection = Some(id);
        if let Some(method) = method {
            let id = server.adopt(method.stream).map_err(|e| e.error)?;
            server.export_mut().method.connection = Some(id);
        }
        Ok(Self(server))
    }

    /// Never wait with a stale time or focus snapshot.
    pub fn turn(&mut self, now: u64) -> io::Result<()> {
        self.0.export_mut().advance(now);
        // A reply on either stream can unblock a parked read on the other.
        if let Err(error) = self
            .0
            .turn(Some(Duration::ZERO))
            .and_then(|_| self.0.flush())
        {
            self.end(End::PeerLost);
            return Err(error);
        }
        Ok(())
    }

    pub fn deadline(&self) -> Option<u64> {
        self.0.export().queue.front().map(|q| q.deadline)
    }

    pub fn ended(&self) -> Option<End> {
        self.0.export().end
    }

    pub fn end(&mut self, reason: End) {
        self.0.export_mut().retire(reason);
    }

    /// The caller supplies only physical transitions that survived policy and capture.
    pub fn input(&mut self, now: u64, stroke: Stroke) -> Result<(), End> {
        let files = self.0.export_mut();
        files.advance(now);
        if let Some(reason) = files.end {
            return Err(reason);
        }
        if let Err(reason) = files.enqueue(stroke) {
            files.retire(reason);
            return Err(reason);
        }
        Ok(())
    }
}

impl Files {
    fn new(lease: u64, flags: u16, now: u64) -> Self {
        let mut focus = Record::new(
            Kind::Focus,
            Identity {
                lease,
                event: 1,
                revision: 1,
            },
        );
        focus.flags = flags;
        Self {
            editor: Peer::default(),
            method: Peer::default(),
            flags,
            lease,
            now,
            revision: 1,
            context: String::new(),
            selection: Selection::default(),
            queue: VecDeque::from([Pending {
                record: focus,
                deadline: now.saturating_add(RECEIPT_MS),
                read: false,
            }]),
            end: None,
        }
    }

    fn advance(&mut self, now: u64) {
        if now < self.now || self.queue.front().is_some_and(|q| now >= q.deadline) {
            self.retire(End::Expired);
        }
        self.now = now;
    }

    fn retire(&mut self, reason: End) {
        if self.end.is_none() {
            self.end = Some(reason);
            self.queue.clear();
            self.selection = Selection::default();
            std::mem::take(&mut self.context).into_bytes().fill(0);
        }
    }

    fn enqueue(&mut self, stroke: Stroke) -> Result<(), End> {
        let keys = self.flags & KEYS != 0;
        let need = usize::from(keys) + usize::from(stroke.edit.is_some());
        if self.queue.len() + need > CAPACITY
            || self.revision > u64::MAX - 2 - (self.queue.len() + need) as u64
        {
            return Err(End::Pressure);
        }
        let revision = self.revision + self.queue.len() as u64;
        let id = |n| Identity {
            lease: self.lease,
            event: n,
            revision: n,
        };
        let repeat = stroke.transition == Transition::Repeat;
        let mut key = Record::new(Kind::Key, id(revision));
        key.device = stroke.device;
        key.keycode = stroke.keycode;
        key.keysym = stroke.keysym;
        key.modifiers = stroke.modifiers;
        key.code = stroke.transition as u16;
        if !key.valid() || (stroke.transition == Transition::Release && stroke.edit.is_some()) {
            return Err(End::Revoked);
        }
        let edit = if let Some(edit) = stroke.edit {
            let mut rec = Record::new(Kind::Cancel, id(revision + u64::from(keys)));
            match edit {
                Edit::Insert(s) if stroke.modifiers & 0b1110 == 0 => {
                    rec.kind = if self.flags & METHOD != 0 {
                        Kind::Compose
                    } else {
                        Kind::Commit
                    };
                    rec.text = s;
                }
                Edit::MoveOrDelete(code) => {
                    rec.kind = Kind::Edit;
                    rec.code = code;
                    if code <= 4 {
                        rec.modifiers = stroke.modifiers & 1;
                    }
                }
                Edit::Cancel => {}
                Edit::Insert(_) => return Err(End::Revoked),
            }
            if repeat {
                rec.flags = REPEAT;
            }
            if !rec.valid() {
                return Err(End::Revoked);
            }
            Some(rec)
        } else {
            None
        };
        let empty = self.queue.is_empty();
        for record in keys.then_some(key).into_iter().chain(edit) {
            self.queue.push_back(Pending {
                record,
                deadline: self.now.saturating_add(RECEIPT_MS),
                read: false,
            });
        }
        if empty {
            self.prepare();
        }
        Ok(())
    }

    fn prepare(&mut self) {
        // A queued composition sees the context after the preceding Ack.
        if let Some(next) = self.queue.front_mut()
            && next.record.kind == Kind::Compose
        {
            next.record.context.clone_from(&self.context);
            next.record.selection = self.selection;
        }
    }

    fn answer(&mut self, role: Role, mut answer: Record) -> Result<(), Errno> {
        let current = self.queue.front_mut().ok_or(Errno::ESTALE)?;
        if role != current.recipient() {
            return Err(Errno::EACCES);
        }
        if !current.read || current.record.id != answer.id {
            return Err(Errno::ESTALE);
        }
        if !current.record.accepts(&answer, self.flags) {
            return Err(Errno::EINVAL);
        }
        match role {
            Role::Editor => {
                self.queue.pop_front();
                self.revision += 1;
                self.context = answer.context;
                self.selection = answer.selection;
                self.prepare();
            }
            Role::Method => {
                if answer.kind == Kind::Commit {
                    answer.flags |= current.record.flags & REPEAT;
                }
                current.record = answer;
                current.read = false;
            }
        }
        Ok(())
    }
}

impl Pending {
    fn recipient(&self) -> Role {
        if self.record.kind == Kind::Compose {
            Role::Method
        } else {
            Role::Editor
        }
    }
}
