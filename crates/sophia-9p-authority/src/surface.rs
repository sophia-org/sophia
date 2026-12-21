//! Private shared export for one confined native witness. Session admits the
//! stream, chooses the target and decides when input and the end are fed.
//! The peer and the owner exchange one 24-byte record at a time.
use std::io;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use sophia_9p::{
    Access, AttachContext, Attachment, ConnectionId, DirEntry, Entry, Errno, Export, Limits,
    NodeKind, OpenFlags, ReadOutcome, WalkName, unix::Server,
};
use sophia_protocol::{ClientAdmissionContext, InputEventKind, NamespaceProfile};

use crate::ApplicationExport;
use crate::driver::Transition;

mod frontend;
pub use frontend::SurfaceFrontend;

const BYTES: usize = 24;
const NAME: &[u8] = b"surface-v1";
const CREATE: u8 = 1;
const FOCUSED: u8 = 2;
const ACK: u8 = 3;
const INPUT: u8 = 4;
const END: u8 = 5;
const LAST: u8 = 2;
const EBUSY: Errno = Errno(16);
const TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Eq, PartialEq)]
enum Node {
    Root,
    Surface,
}

struct Event {
    record: [u8; BYTES],
    deadline: Instant,
    /// An acknowledgement is refused until a read has returned the record.
    read: bool,
}

struct Files {
    application: ApplicationExport,
    attached: bool,
    open: bool,
    closed: bool,
    serial: u32,
    /// Slots the peer has created, and those whose focus it acknowledged.
    created: u8,
    focused: u8,
    create: Option<(u8, u32)>,
    event: Option<Event>,
    ended: bool,
    finished: bool,
}

impl Files {
    fn ready(&self) -> bool {
        self.focused == LAST && self.event.is_none() && !self.ended && !self.closed
    }

    fn push(&mut self, kind: u8, slot: u8, payload: [u8; 16]) -> io::Result<()> {
        let serial = self
            .serial
            .checked_add(1)
            .ok_or_else(|| io::Error::other("surface serial exhausted"))?;
        let deadline = Instant::now()
            .checked_add(TIMEOUT)
            .ok_or_else(|| io::Error::other("surface deadline"))?;
        let mut record = [0; BYTES];
        record[0] = kind;
        record[1] = slot;
        record[4..8].copy_from_slice(&serial.to_le_bytes());
        record[8..].copy_from_slice(&payload);
        self.serial = serial;
        self.event = Some(Event {
            record,
            deadline,
            read: false,
        });
        Ok(())
    }

    /// None refuses the record and changes nothing.
    fn accept(&mut self, bytes: &[u8]) -> Option<()> {
        let record: &[u8; BYTES] = bytes.try_into().ok()?;
        let ([kind, slot, 0, 0], serial, payload) = (
            [record[0], record[1], record[2], record[3]],
            u32::from_le_bytes(record[4..8].try_into().unwrap()),
            &record[8..],
        ) else {
            return None;
        };
        match kind {
            CREATE => {
                let color = u32::from_le_bytes(payload[..4].try_into().unwrap());
                // The earlier slot's focus must be acknowledged first.
                if serial != 0
                    || slot != self.created + 1
                    || slot > LAST
                    || self.focused != self.created
                    || color >> 24 != 0xff
                    || payload[4..] != [0; 12]
                {
                    return None;
                }
                self.created = slot;
                self.create = Some((slot, color));
            }
            ACK => {
                let event = self.event.as_ref().filter(|e| e.read)?;
                if Instant::now() >= event.deadline
                    || slot != event.record[1]
                    || record[4..8] != event.record[4..8]
                    || payload != [0; 16]
                {
                    return None;
                }
                let acknowledged = event.record[0];
                match acknowledged {
                    FOCUSED => self.focused += 1,
                    END => self.finished = true,
                    _ => {}
                }
                self.event = None;
            }
            _ => return None,
        }
        Some(())
    }
}

/// The request body in docs/sophia-driver-files.md, or None if the driver
/// file would not accept it.
fn body(event: Transition) -> Option<[u8; 16]> {
    let (kind, code, pressed) = match event.kind {
        InputEventKind::Key { keycode, pressed } => (1, keycode, pressed),
        InputEventKind::PointerButton { button, pressed } => (2, button, pressed),
        InputEventKind::PointerMotion => (3, 0, false),
        _ => return None,
    };
    if event.repeat {
        return None;
    }
    let mut body = [0; 16];
    body[0] = 16;
    body[2] = kind;
    body[3] = u8::from(pressed);
    body[4..8].copy_from_slice(&code.to_le_bytes());
    body[8..12].copy_from_slice(&event.x.to_le_bytes());
    body[12..].copy_from_slice(&event.y.to_le_bytes());
    Transition::decode(&body).map(|_| body)
}

impl Export for Files {
    type Node = Node;
    type Handle = ();

    fn requires_authentication(&self) -> bool {
        true
    }

    fn attach(&mut self, claims: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        if !claims.uname.is_empty() || !claims.aname.is_empty() || self.closed {
            return Err(Errno::EACCES);
        }
        let admission = self.application.attach(claims)?;
        if std::mem::replace(&mut self.attached, true) {
            return Err(EBUSY);
        }
        Ok(Attachment {
            root: Node::Root,
            epoch: admission.epoch,
        })
    }

    // A renegotiation after attach cannot resume the exchange.
    fn wire_reset(&mut self, connection: ConnectionId) {
        if self.attached {
            self.application.revoke(connection);
            self.closed = true;
        }
    }

    fn connection_closed(&mut self, connection: ConnectionId) {
        self.application.connection_closed(connection);
        self.closed = true;
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        if self.closed || self.application.live_epoch(access.connection) != Some(access.epoch) {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }

    fn lookup(&mut self, directory: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        match (directory, name) {
            (Node::Root, WalkName::Child(NAME)) => Ok(Node::Surface),
            _ => Err(Errno::ENOENT),
        }
    }

    fn describe(&self, node: &Node, _: Option<&()>) -> Entry {
        let file = *node == Node::Surface;
        Entry {
            kind: if file {
                NodeKind::File
            } else {
                NodeKind::Directory
            },
            qid_path: u64::from(file),
            qid_version: 0,
            permissions: if file { 0o600 } else { 0o500 },
            size: 0,
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<(), Errno> {
        match node {
            Node::Surface if flags.0 != 2 => Err(Errno::EACCES),
            Node::Surface if std::mem::replace(&mut self.open, true) => Err(EBUSY),
            Node::Root if flags.0 != 0 => Err(Errno::EACCES),
            _ => Ok(()),
        }
    }

    fn read(
        &mut self,
        node: &Node,
        _: &mut (),
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        if *node != Node::Surface {
            return Err(Errno::EISDIR);
        }
        if offset != 0 || count as usize != BYTES {
            return Err(Errno::EINVAL);
        }
        // shortcut: a record counts as read once handed to the core, even if
        // a flush then drops the reply. Guard delivery if that ever matters.
        Ok(match &mut self.event {
            Some(event) => {
                event.read = true;
                ReadOutcome::Ready(event.record.to_vec())
            }
            None if self.finished => ReadOutcome::Ready(Vec::new()),
            None => ReadOutcome::Pending,
        })
    }

    fn write(&mut self, node: &Node, _: &mut (), offset: u64, data: &[u8]) -> Result<u32, Errno> {
        if *node != Node::Surface {
            return Err(Errno::EISDIR);
        }
        if offset != 0 {
            return Err(Errno::EINVAL);
        }
        self.accept(data).ok_or(Errno::EINVAL)?;
        Ok(BYTES as u32)
    }

    fn readdir(
        &mut self,
        directory: &Node,
        _: &mut (),
        cookie: u64,
        limit: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        if *directory != Node::Root {
            return Err(Errno::ENOTDIR);
        }
        if cookie != 0 || limit == 0 {
            return Ok(Vec::new());
        }
        Ok(vec![DirEntry {
            name: NAME.to_vec(),
            next: 1,
            entry: self.describe(&Node::Surface, None),
        }])
    }

    fn release(&mut self, node: Node, handle: Option<()>) {
        if node == Node::Surface && handle.is_some() {
            self.open = false;
        }
    }
}

/// One preauthenticated witness stream. There is no listener.
pub struct SurfaceService(Server<Files>, ConnectionId);

impl SurfaceService {
    pub fn new(stream: UnixStream, admission: ClientAdmissionContext) -> io::Result<Self> {
        if admission.namespace.profile != NamespaceProfile::Confined {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let files = Files {
            application: ApplicationExport::new(),
            attached: false,
            open: false,
            closed: false,
            serial: 0,
            created: 0,
            focused: 0,
            create: None,
            event: None,
            ended: false,
            finished: false,
        };
        let limits = Limits::new(8192, 1024, 4, 4, 32768, 1).expect("surface limits");
        let mut server = Server::new(files, limits)?;
        let connection = server.adopt(stream).map_err(|refused| refused.error)?;
        server
            .export_mut()
            .application
            .admit(connection, admission)
            .map_err(|_| io::ErrorKind::PermissionDenied)?;
        Ok(Self(server, connection))
    }

    fn admission(&self) -> io::Result<ClientAdmissionContext> {
        self.0
            .export()
            .application
            .admission(self.1)
            .ok_or_else(|| io::ErrorKind::PermissionDenied.into())
    }

    /// Nonblocking. Fails if the peer is lost before it acknowledges the end
    /// or leaves an event unacknowledged past its deadline.
    pub fn turn(&mut self) -> io::Result<()> {
        self.0.turn(Some(Duration::ZERO))?;
        self.0.flush()?;
        let files = self.0.export();
        if files.finished {
            return Ok(());
        }
        if files.closed {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if files
            .event
            .as_ref()
            .is_some_and(|event| event.deadline <= Instant::now())
        {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(())
    }

    /// The slot and colour of a create the owner has not yet taken.
    pub fn take_create(&mut self) -> Option<(u8, u32)> {
        self.0.export_mut().create.take()
    }

    /// Report a created slot once, after it is presented and holds focus.
    pub fn focused(&mut self, slot: u8, width: u32, height: u32) -> io::Result<()> {
        let files = self.0.export_mut();
        if slot != files.created
            || slot != files.focused + 1
            || files.event.is_some()
            || width == 0
            || height == 0
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut payload = [0; 16];
        payload[..4].copy_from_slice(&width.to_le_bytes());
        payload[4..8].copy_from_slice(&height.to_le_bytes());
        files.push(FOCUSED, slot, payload)
    }

    /// True once both slots are acknowledged focused and nothing is owed.
    pub fn ready(&self) -> bool {
        self.0.export().ready()
    }

    pub fn input(&mut self, event: Transition) -> io::Result<()> {
        let files = self.0.export_mut();
        if !files.ready() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let payload = body(event).ok_or(io::ErrorKind::InvalidInput)?;
        files.push(INPUT, LAST, payload)
    }

    /// Call only after every input, cleanup included, has been released.
    pub fn end(&mut self) -> io::Result<()> {
        let files = self.0.export_mut();
        if !files.ready() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        files.push(END, LAST, [0; 16])?;
        files.ended = true;
        Ok(())
    }

    pub fn finished(&self) -> bool {
        self.0.export().finished
    }
}
