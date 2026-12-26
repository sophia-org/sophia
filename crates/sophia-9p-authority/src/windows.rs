//! Draft export of an application's windows: `app-v1`, `windows/` and each
//! window's `events` and `label`, without images and without input. No Session owner runs
//! it, and on every connection a Create is refused, because no host has a
//! proved pixel path. Tests open windows through a producer that is compiled
//! for them alone.
//!
//! Contract: `docs/native-application-files.md`. What the owner must do:
//!
//! - Wait outside the server, then set the time, then serve without waiting. A
//!   `turn` that waits would date what it sends before the wait.
//! - Set the time before `end_window` too.
//! - Wake the server, or retry its waiting reads, after `configure`,
//!   `request_close`, `end_window` and `revoke`.
//! - Look at `overdue` before serving newly arrived Acks, on a quiet connection
//!   too. A late Ack clears it, so a look only after serving can miss it.
use std::collections::{BTreeMap, VecDeque};

use sophia_9p::{
    Access, AttachContext, Attachment, ConnectionId, DirEntry, Entry, Epoch, Errno, Export,
    NodeKind, OpenFlags, Operation, ReadOutcome, WalkName,
};
use sophia_protocol::ClientAdmissionContext;
use sophia_protocol::application_files::{
    APPLICATION_RECORD_BYTES, AppReply, AppRequest, ApplicationRecordBytes, CreateRefusal,
    WindowAck, WindowEnd, WindowEvent, WindowName,
};

use crate::{AdmissionRefusal, ApplicationExport};

/// Windows of one connection, those whose Retired is unread included.
pub const MAX_WINDOWS: usize = 32;
/// How long the application may take to acknowledge a transition it has read.
pub const ACK_DEADLINE_MICROS: u64 = 2_000_000;
/// How long after one label of a window the next may be taken.
pub const LABEL_INTERVAL_MICROS: u64 = 100_000;

const EBUSY: Errno = Errno(16);
const APP: &[u8] = b"app-v1";
const WINDOWS: &[u8] = b"windows";
const EVENTS: &[u8] = b"events";
const LABEL: &[u8] = b"label";

/// Why this connection gets no images, and so no windows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImagePath {
    /// The host has no proved pixel path.
    Unproved,
    /// The host has one, and this connection has no image grant.
    NotGranted,
    #[cfg(test)]
    TestProducer,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum File {
    Root,
    App,
    Windows,
    Window(WindowName),
    Events(WindowName),
    Label(WindowName),
}

/// A node carries its connection and epoch, because a walk and a release do
/// not say whose they are.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Node {
    connection: ConnectionId,
    epoch: Epoch,
    file: File,
}

/// A transition that was not sent yet. It has no serial.
#[derive(Clone, Copy)]
enum Waiting {
    Configure { width: u32, height: u32, scale: u32 },
    CloseRequested,
}

#[derive(Clone, Copy)]
struct Sent {
    serial: u64,
    record: ApplicationRecordBytes,
    deadline: u64,
}

/// What the application claims about one window. It grants and identifies
/// nothing, and the owner applies the broker's disclosure rule to it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Label {
    pub class: String,
    pub title: String,
}

impl Label {
    /// The class, a newline and the title, or nothing for neither.
    fn parse(data: &[u8]) -> Option<Self> {
        if data.is_empty() {
            return Some(Self::default());
        }
        let (class, title) = std::str::from_utf8(data).ok()?.split_once('\n')?;
        let fits = class.len() <= 64 && title.len() <= 128;
        (fits && !class.chars().chain(title.chars()).any(char::is_control)).then(|| Self {
            class: class.to_owned(),
            title: title.to_owned(),
        })
    }
}

#[derive(Default)]
struct Window {
    open: bool,
    serial: u64,
    sent: Option<Sent>,
    /// At most one Configure and one CloseRequested.
    waiting: VecDeque<Waiting>,
    label_open: bool,
    /// The latest label that the owner has not taken.
    label: Option<Label>,
    label_due: u64,
}

struct Client {
    epoch: Epoch,
    images: ImagePath,
    app_open: bool,
    app_serial: u64,
    last_request: u64,
    /// From an admitted Create until its answer is read.
    creating: bool,
    /// At most one answer to a Create, and one Retired for each place.
    replies: VecDeque<AppReply>,
    windows: BTreeMap<WindowName, Window>,
    /// Windows that ended while their `events` was open, with the End that is
    /// still unread. An entry lives as long as that open file.
    ended: BTreeMap<WindowName, Option<ApplicationRecordBytes>>,
}

impl Client {
    /// Places in use: live windows, and ended ones whose Retired is unread.
    #[cfg(test)] // Nothing else can open a window yet.
    fn places(&self) -> usize {
        let retired = |reply: &&AppReply| matches!(reply, AppReply::Retired { .. });
        self.windows.len() + self.replies.iter().filter(retired).count()
    }

    fn next_serial(&mut self) -> u64 {
        self.app_serial += 1;
        self.app_serial
    }

    fn end(&mut self, name: WindowName, cause: WindowEnd, now: u64) -> bool {
        let Some(window) = self.windows.remove(&name) else {
            return false;
        };
        if window.open {
            let end = WindowEvent::End {
                serial: window.serial + 1,
                time: now,
                cause,
            };
            self.ended.insert(name, end.encode().ok());
        }
        let serial = self.next_serial();
        self.replies.push_back(AppReply::Retired {
            serial,
            window: name,
            cause,
        });
        true
    }
}

/// Serves each admitted connection its own windows.
#[derive(Default)]
pub struct WindowExport {
    application: ApplicationExport,
    clients: BTreeMap<ConnectionId, Client>,
    now: u64,
    #[cfg(test)]
    names: u64,
}

impl WindowExport {
    pub fn new() -> Self {
        Self::default()
    }

    /// The monotonic time in microseconds, read after the owner's wait.
    pub fn set_time(&mut self, now: u64) {
        self.now = self.now.max(now);
    }

    pub fn admit(
        &mut self,
        connection: ConnectionId,
        admission: ClientAdmissionContext,
        images: ImagePath,
    ) -> Result<(), AdmissionRefusal> {
        self.application.admit(connection, admission)?;
        let epoch = self
            .application
            .live_epoch(connection)
            .ok_or(AdmissionRefusal::Invalid)?;
        self.clients.insert(
            connection,
            Client {
                epoch,
                images,
                app_open: false,
                app_serial: 0,
                last_request: 0,
                creating: false,
                replies: VecDeque::new(),
                windows: BTreeMap::new(),
                ended: BTreeMap::new(),
            },
        );
        Ok(())
    }

    /// Ends every window without a record. All fids are stale at once.
    pub fn revoke(&mut self, connection: ConnectionId) -> bool {
        self.clients.remove(&connection);
        self.application.revoke(connection)
    }

    /// States the size the window must draw at. False if it is not live or a
    /// value is zero. A size that was not sent is replaced where it stands.
    pub fn configure(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        (width, height): (u32, u32),
        scale: u32,
    ) -> bool {
        let Some(window) = self.window(connection, name) else {
            return false;
        };
        if width == 0 || height == 0 || scale == 0 {
            return false;
        }
        let size = Waiting::Configure {
            width,
            height,
            scale,
        };
        match window
            .waiting
            .iter_mut()
            .find(|waiting| matches!(waiting, Waiting::Configure { .. }))
        {
            Some(unsent) => *unsent = size,
            None => window.waiting.push_back(size),
        }
        true
    }

    /// Asks the application to close. A request that was not sent yet is enough.
    pub fn request_close(&mut self, connection: ConnectionId, name: WindowName) -> bool {
        let Some(window) = self.window(connection, name) else {
            return false;
        };
        if !window
            .waiting
            .iter()
            .any(|waiting| matches!(waiting, Waiting::CloseRequested))
        {
            window.waiting.push_back(Waiting::CloseRequested);
        }
        true
    }

    /// Ends one window: End on its open `events`, and Retired on `app-v1`.
    pub fn end_window(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        cause: WindowEnd,
    ) -> bool {
        let now = self.now;
        self.clients
            .get_mut(&connection)
            .is_some_and(|client| client.end(name, cause, now))
    }

    /// Whether the transition that is sent now is past its deadline. A late Ack
    /// of it is still accepted and clears this.
    pub fn overdue(&self, connection: ConnectionId, name: WindowName) -> bool {
        self.clients
            .get(&connection)
            .and_then(|client| client.windows.get(&name)?.sent)
            .is_some_and(|sent| self.now >= sent.deadline)
    }

    /// When the owner may take this window's changed label, if it changed.
    pub fn label_due(&self, connection: ConnectionId, name: WindowName) -> Option<u64> {
        let window = self.clients.get(&connection)?.windows.get(&name)?;
        window.label.as_ref().map(|_| window.label_due)
    }

    /// The latest label since the last one taken, once it is due.
    pub fn take_label(&mut self, connection: ConnectionId, name: WindowName) -> Option<Label> {
        let now = self.now;
        let window = self.window(connection, name)?;
        if now < window.label_due {
            return None;
        }
        let label = window.label.take()?;
        window.label_due = now.saturating_add(LABEL_INTERVAL_MICROS);
        Some(label)
    }

    fn window(&mut self, connection: ConnectionId, name: WindowName) -> Option<&mut Window> {
        self.clients.get_mut(&connection)?.windows.get_mut(&name)
    }

    /// The client of a node, if the node belongs to its live admission.
    fn client(&mut self, node: &Node) -> Result<&mut Client, Errno> {
        self.clients
            .get_mut(&node.connection)
            .filter(|client| client.epoch == node.epoch)
            .ok_or(Errno::ESTALE)
    }

    fn write_app(&mut self, node: &Node, data: &[u8]) -> Result<(), Errno> {
        let now = self.now;
        #[cfg(test)]
        let name = WindowName::from_raw(self.names + 1);
        let client = self.client(node)?;
        match AppRequest::decode(data).map_err(|_| Errno::EINVAL)? {
            AppRequest::Create { request, .. } => {
                if request <= client.last_request {
                    return Err(Errno::EINVAL);
                }
                if client.creating {
                    return Err(Errno::EAGAIN);
                }
                client.last_request = request;
                client.creating = true;
                let cause = match client.images {
                    ImagePath::Unproved => CreateRefusal::NoPixelPath,
                    ImagePath::NotGranted => CreateRefusal::NotPermitted,
                    #[cfg(test)]
                    ImagePath::TestProducer if client.places() < MAX_WINDOWS => {
                        let window = name.unwrap();
                        let serial = client.next_serial();
                        client.windows.insert(window, Window::default());
                        client.replies.push_back(AppReply::Created {
                            serial,
                            request,
                            window,
                        });
                        self.names += 1;
                        return Ok(());
                    }
                    #[cfg(test)]
                    ImagePath::TestProducer => CreateRefusal::WindowLimit,
                };
                let serial = client.next_serial();
                client.replies.push_back(AppReply::Refused {
                    serial,
                    request,
                    cause,
                });
                Ok(())
            }
            AppRequest::Retire { window } => client
                .end(window, WindowEnd::Requested, now)
                .then_some(())
                .ok_or(Errno::ENOENT),
        }
    }

    fn read_app(&mut self, node: &Node) -> Result<ReadOutcome, Errno> {
        let client = self.client(node)?;
        let Some(reply) = client.replies.front() else {
            return Ok(ReadOutcome::Pending);
        };
        let bytes = reply.encode().map_err(|_| Errno::EIO)?;
        if !matches!(reply, AppReply::Retired { .. }) {
            client.creating = false;
        }
        client.replies.pop_front();
        Ok(ReadOutcome::Ready(bytes.to_vec()))
    }

    fn read_events(&mut self, node: &Node, name: WindowName) -> Result<ReadOutcome, Errno> {
        let now = self.now;
        let client = self.client(node)?;
        if let Some(end) = client.ended.get_mut(&name) {
            // End once, then the end of the file.
            return Ok(ReadOutcome::Ready(
                end.take().map_or_else(Vec::new, |record| record.to_vec()),
            ));
        }
        let window = client.windows.get_mut(&name).ok_or(Errno::ESTALE)?;
        if let Some(sent) = &window.sent {
            return Ok(ReadOutcome::Ready(sent.record.to_vec()));
        }
        let Some(waiting) = window.waiting.pop_front() else {
            return Ok(ReadOutcome::Pending);
        };
        window.serial += 1;
        let serial = window.serial;
        let event = match waiting {
            Waiting::Configure {
                width,
                height,
                scale,
            } => WindowEvent::Configure {
                serial,
                time: now,
                width,
                height,
                scale,
            },
            Waiting::CloseRequested => WindowEvent::CloseRequested { serial, time: now },
        };
        let record = event.encode().map_err(|_| Errno::EIO)?;
        window.sent = Some(Sent {
            serial,
            record,
            deadline: now.saturating_add(ACK_DEADLINE_MICROS),
        });
        Ok(ReadOutcome::Ready(record.to_vec()))
    }

    fn write_events(&mut self, node: &Node, name: WindowName, data: &[u8]) -> Result<(), Errno> {
        let window = self
            .client(node)?
            .windows
            .get_mut(&name)
            .ok_or(Errno::ESTALE)?;
        let ack = WindowAck::decode(data).map_err(|_| Errno::EINVAL)?;
        window
            .sent
            .take_if(|sent| sent.serial == ack.serial)
            .map(|_| ())
            .ok_or(Errno::EINVAL)
    }
}

impl Export for WindowExport {
    type Node = Node;
    type Handle = ();

    fn requires_authentication(&self) -> bool {
        true
    }

    fn attach(&mut self, context: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        let epoch = self.application.attach(context)?.epoch;
        Ok(Attachment {
            root: Node {
                connection: context.connection,
                epoch,
                file: File::Root,
            },
            epoch,
        })
    }

    fn connection_closed(&mut self, connection: ConnectionId) {
        self.clients.remove(&connection);
        self.application.connection_closed(connection);
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        if access.connection != access.node.connection || access.epoch != access.node.epoch {
            return Err(Errno::ESTALE);
        }
        let client = self.client(access.node)?;
        let live = match access.node.file {
            File::Root | File::App | File::Windows => true,
            File::Window(name) | File::Label(name) => client.windows.contains_key(&name),
            // Only the file that was open when its window ended still reads.
            // The core refuses a read on a fid that is not open.
            File::Events(name) => {
                client.windows.contains_key(&name)
                    || access.operation == Operation::Read && client.ended.contains_key(&name)
            }
        };
        live.then_some(()).ok_or(Errno::ESTALE)
    }

    fn lookup(&mut self, directory: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        let client = self.client(directory)?;
        let file = match (directory.file, name) {
            (File::Root, WalkName::Child(APP)) => File::App,
            (File::Root, WalkName::Child(WINDOWS)) => File::Windows,
            (File::Windows, WalkName::Child(child)) => WindowName::parse(child)
                .filter(|name| client.windows.contains_key(name))
                .map(File::Window)
                .ok_or(Errno::ENOENT)?,
            (File::Window(name), WalkName::Child(EVENTS)) => File::Events(name),
            (File::Window(name), WalkName::Child(LABEL)) => File::Label(name),
            (File::Root | File::Windows, WalkName::Parent) => File::Root,
            (File::Window(_), WalkName::Parent) => File::Windows,
            _ => return Err(Errno::ENOENT),
        };
        Ok(Node { file, ..*directory })
    }

    fn describe(&self, node: &Node, _handle: Option<&()>) -> Entry {
        let (qid_path, directory) = match node.file {
            File::Root => (0, true),
            File::App => (1, false),
            File::Windows => (2, true),
            File::Window(name) => (number(name) << 2, true),
            File::Events(name) => (number(name) << 2 | 1, false),
            File::Label(name) => (number(name) << 2 | 2, false),
        };
        Entry {
            kind: if directory {
                NodeKind::Directory
            } else {
                NodeKind::File
            },
            qid_path,
            qid_version: 0,
            permissions: match node.file {
                File::Label(_) => 0o200,
                _ if directory => 0o500,
                _ => 0o600,
            },
            size: 0,
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<(), Errno> {
        let client = self.client(node)?;
        let (open, access) = match node.file {
            File::Root | File::Windows | File::Window(_) => {
                let writes = OpenFlags::ACCESS_MASK | OpenFlags::TRUNCATE | OpenFlags::APPEND;
                return (flags.0 & writes == 0).then_some(()).ok_or(Errno::EACCES);
            }
            File::App => (&mut client.app_open, 2),
            File::Events(name) | File::Label(name) => {
                let window = client.windows.get_mut(&name).ok_or(Errno::ESTALE)?;
                match node.file {
                    File::Label(_) => (&mut window.label_open, 1),
                    _ => (&mut window.open, 2),
                }
            }
        };
        if flags.0 != access {
            return Err(Errno::EACCES);
        }
        if std::mem::replace(open, true) {
            return Err(EBUSY);
        }
        Ok(())
    }

    fn read(
        &mut self,
        node: &Node,
        _handle: &mut (),
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        if offset != 0 || (count as usize) < APPLICATION_RECORD_BYTES {
            return Err(Errno::EINVAL);
        }
        match node.file {
            File::App => self.read_app(node),
            File::Events(name) => self.read_events(node, name),
            _ => Err(Errno::EISDIR),
        }
    }

    fn write(
        &mut self,
        node: &Node,
        _handle: &mut (),
        offset: u64,
        data: &[u8],
    ) -> Result<u32, Errno> {
        if offset != 0 {
            return Err(Errno::EINVAL);
        }
        let written = data.len() as u32;
        match node.file {
            File::Label(name) => {
                let label = Label::parse(data).ok_or(Errno::EINVAL)?;
                let window = self.client(node)?.windows.get_mut(&name);
                window.ok_or(Errno::ESTALE)?.label = Some(label);
            }
            File::App => self.write_app(node, data)?,
            File::Events(name) => self.write_events(node, name, data)?,
            _ => return Err(Errno::EISDIR),
        }
        Ok(written)
    }

    fn readdir(
        &mut self,
        directory: &Node,
        _handle: &mut (),
        cookie: u64,
        max_entries: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        let client = self.client(directory)?;
        // A window's cookie is its number, so it stays valid as others end.
        let children: Vec<(Vec<u8>, u64, File)> = match directory.file {
            File::Root => vec![
                (APP.to_vec(), 1, File::App),
                (WINDOWS.to_vec(), 2, File::Windows),
            ],
            File::Windows => client
                .windows
                .keys()
                .map(|name| (name.as_bytes().to_vec(), number(*name), File::Window(*name)))
                .collect(),
            File::Window(name) => vec![
                (EVENTS.to_vec(), 1, File::Events(name)),
                (LABEL.to_vec(), 2, File::Label(name)),
            ],
            File::App | File::Events(_) | File::Label(_) => return Err(Errno::ENOTDIR),
        };
        Ok(children
            .into_iter()
            .filter(|(_, next, _)| *next > cookie)
            .take(max_entries)
            .map(|(name, next, file)| DirEntry {
                name,
                next,
                entry: self.describe(&Node { file, ..*directory }, None),
            })
            .collect())
    }

    fn release(&mut self, node: Node, handle: Option<()>) {
        // A handle of an earlier admission must not close a later one's file.
        let (Some(()), Ok(client)) = (handle, self.client(&node)) else {
            return;
        };
        match node.file {
            File::App => client.app_open = false,
            File::Events(name) => {
                client.ended.remove(&name);
                if let Some(window) = client.windows.get_mut(&name) {
                    window.open = false;
                }
            }
            File::Label(name) => {
                if let Some(window) = client.windows.get_mut(&name) {
                    window.label_open = false;
                }
            }
            _ => {}
        }
    }
}

/// The number that a name spells.
fn number(name: WindowName) -> u64 {
    name.as_bytes().iter().fold(0, |n, digit| {
        n << 4 | u64::from((digit & 0xf) + (digit >> 6) * 9)
    })
}

#[cfg(test)]
#[path = "../tests/support/windows.rs"]
mod tests;
