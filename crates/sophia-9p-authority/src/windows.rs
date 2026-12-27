//! Draft export of an application's windows: `app-v1`, `windows/` and each
//! window's `events` and `label`, and the `keymap`, without images. Session
//! can serve it to a launched application, but publishes it to none yet. On every
//! connection a Create is refused, because no host has a proved pixel path. Tests open windows through a producer that is compiled
//! for them alone.
//!
//! Contract: `docs/native-application-files.md`. What the owner must do:
//!
//! - Serve it inside `AuthenticatedFiles`, and `expect` the connection.
//! - Wait outside the server, then set the time, then serve without waiting. A
//!   `turn` that waits would date what it sends before the wait.
//! - Set the time before `end_window` too.
//! - Wake the server, or retry its waiting reads, after every call that can
//!   queue a record.
//! - Call `expire` before serving newly arrived Acks, on a quiet connection too.
//!   A late Ack clears the deadline, so a call only after serving can miss it.
//! - Set the time before input too: a record carries the time of its call.
//! - Stop routing input to a window that answers `Stalled`. Focus and Enter
//!   start anew when it takes input again. Nothing is replayed.
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use sophia_9p::{
    Access, AttachContext, Attachment, ConnectionId, DirEntry, Entry, Epoch, Errno, Export,
    NodeKind, OpenFlags, Operation, ReadOutcome, WalkName,
};
use sophia_protocol::application_files::{
    APPLICATION_RECORD_BYTES, AppReply, AppRequest, ApplicationRecordBytes, CreateRefusal,
    LeaseLoss, WindowAck, WindowEnd, WindowEvent, WindowInput, WindowModifiers, WindowName,
};

#[cfg(test)]
use crate::AdmissionRefusal;
use crate::ApplicationExport;

#[cfg(unix)]
mod connection;
#[cfg(unix)]
mod inputs;
mod login;
#[cfg(unix)]
mod port;
mod queue;
mod seat;
#[cfg(unix)]
pub use connection::WindowConnection;
#[cfg(unix)]
pub use inputs::{ApplicationId, WindowInputs};
#[cfg(unix)]
pub use port::{LinkEnded, WindowLink, WindowNotice};
use queue::EventQueue;
pub use seat::{WindowCommand, WindowSeat};

/// Windows of one connection, those whose Retired is unread included.
pub const MAX_WINDOWS: usize = 32;
/// How long the application may take to acknowledge a transition it has read.
pub const ACK_DEADLINE_MICROS: u64 = 2_000_000;
/// Input transitions of one window that wait to be sent. Configure and
/// CloseRequested have places of their own, and so has the end of each lease
/// when the input stalls.
pub const MAX_WAITING_INPUT: usize = 16;
pub const MAX_KEYMAP_BYTES: usize = 1024 * 1024;
/// How long after one label of a window the next may be taken.
pub const LABEL_INTERVAL_MICROS: u64 = 100_000;

const EBUSY: Errno = Errno(16);
const APP: &[u8] = b"app-v1";
const KEYMAP: &[u8] = b"keymap";
/// The generation, the format, the length and zero.
const KEYMAP_HEADER_BYTES: u32 = 16;
const XKB_TEXT: u32 = 1;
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

/// Why input for a window was not taken.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputRefusal {
    NoWindow,
    /// The application did not keep up. Its waiting input is gone and its leases
    /// have ended.
    Stalled,
    /// Outside its lease, out of order or out of range. Nothing changed.
    Invalid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum File {
    Root,
    App,
    Keymap,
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
    queue: EventQueue,
    label_open: bool,
    /// The latest label that the owner has not taken.
    label: Option<Label>,
    label_due: u64,
}

struct Client {
    epoch: Epoch,
    images: ImagePath,
    app_open: bool,
    keymap_open: bool,
    /// The generation and its text. A replaced text is not kept for anyone.
    keymap: Option<(u32, Arc<[u8]>)>,
    /// The generation that the open `keymap` reads.
    keymap_pin: Option<u32>,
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
    fn new(epoch: Epoch, images: ImagePath) -> Self {
        Self {
            epoch,
            images,
            app_open: false,
            keymap_open: false,
            keymap: None,
            keymap_pin: None,
            app_serial: 0,
            last_request: 0,
            creating: false,
            replies: VecDeque::new(),
            windows: BTreeMap::new(),
            ended: BTreeMap::new(),
        }
    }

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
                serial: window.queue.last_serial() + 1,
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
    /// Connections that a verified login may attach.
    expected: BTreeMap<ConnectionId, ImagePath>,
    logins: u64,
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

    /// Admits without a login. The real way in is `expect`.
    #[cfg(test)]
    fn admit(
        &mut self,
        connection: ConnectionId,
        admission: sophia_protocol::ClientAdmissionContext,
        images: ImagePath,
    ) -> Result<(), AdmissionRefusal> {
        self.application.admit(connection, admission)?;
        let epoch = self
            .application
            .live_epoch(connection)
            .ok_or(AdmissionRefusal::Invalid)?;
        self.clients.insert(connection, Client::new(epoch, images));
        Ok(())
    }

    /// Ends every window without a record. All fids are stale at once.
    pub fn revoke(&mut self, connection: ConnectionId) -> bool {
        self.expected.remove(&connection);
        self.application.revoke(connection);
        self.clients.remove(&connection).is_some()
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
        window.queue.configure(WindowEvent::Configure {
            serial: 0,
            time: 0,
            width,
            height,
            scale,
        });
        true
    }

    /// Asks the application to close. A request that was not sent yet is enough.
    pub fn request_close(&mut self, connection: ConnectionId, name: WindowName) -> bool {
        self.window(connection, name)
            .map(|window| window.queue.request_close())
            .is_some()
    }

    /// Replaces the keymap and ends every keyboard lease that used the old one.
    /// False, and nothing changes, for a text that is empty or too long.
    pub fn publish_keymap(&mut self, connection: ConnectionId, text: Arc<[u8]>) -> bool {
        let now = self.now;
        let Some(client) = self.clients.get_mut(&connection) else {
            return false;
        };
        let last = client.keymap.as_ref().map_or(0, |(last, _)| *last);
        let Some(generation) = last.checked_add(1) else {
            return false;
        };
        if text.is_empty() || text.len() > MAX_KEYMAP_BYTES {
            return false;
        }
        for window in client.windows.values_mut() {
            // Refused where no lease is live, which is as good.
            let _ = window.queue.unfocus(now, LeaseLoss::KeymapChanged);
        }
        client.keymap = Some((generation, text));
        true
    }

    /// Starts a keyboard lease under the published keymap.
    pub fn focus(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        modifiers: WindowModifiers,
        group: u32,
    ) -> Result<(), InputRefusal> {
        let now = self.now;
        let client = self
            .clients
            .get_mut(&connection)
            .ok_or(InputRefusal::NoWindow)?;
        let window = client
            .windows
            .get_mut(&name)
            .ok_or(InputRefusal::NoWindow)?;
        let (generation, _) = client.keymap.as_ref().ok_or(InputRefusal::Invalid)?;
        window.queue.focus(now, *generation, modifiers, group)
    }

    /// Ends the keyboard lease. Why is not told.
    pub fn unfocus(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
    ) -> Result<(), InputRefusal> {
        let (now, queue) = self.queue(connection, name)?;
        queue.unfocus(now, LeaseLoss::Ended)
    }

    /// Carries out what a [`WindowSeat`] gave for this window.
    pub fn command(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        command: WindowCommand,
    ) -> Result<(), InputRefusal> {
        match command {
            WindowCommand::Focus { modifiers, group } => {
                self.focus(connection, name, modifiers, group)
            }
            WindowCommand::Unfocus => self.unfocus(connection, name),
            WindowCommand::Layout { group } => self.layout(connection, name, group),
            WindowCommand::Input(input) => self.input(connection, name, input),
            WindowCommand::CancelPointer => self.cancel_pointer(connection, name),
        }
    }

    /// Whether the window has acknowledged the end of its focus, so that the
    /// next window may have it. One that does not keep up answers `Stalled`.
    pub fn unfocused(&mut self, connection: ConnectionId, name: WindowName) -> bool {
        self.queue(connection, name)
            .is_ok_and(|(_, queue)| queue.unfocused())
    }

    #[cfg(unix)]
    fn has_window(&mut self, connection: ConnectionId, name: WindowName) -> bool {
        self.window(connection, name).is_some()
    }

    /// Whether a window that answered `Stalled` takes input again.
    pub fn takes_input(&mut self, connection: ConnectionId, name: WindowName) -> bool {
        self.queue(connection, name)
            .is_ok_and(|(_, queue)| queue.takes_input())
    }

    pub fn layout(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        group: u32,
    ) -> Result<(), InputRefusal> {
        let (now, queue) = self.queue(connection, name)?;
        queue.layout(now, group)
    }

    /// One key, or one step of the pointer. Enter starts a pointer lease and
    /// Leave ends it.
    pub fn input(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
        input: WindowInput,
    ) -> Result<(), InputRefusal> {
        let (now, queue) = self.queue(connection, name)?;
        queue.input(now, input)
    }

    /// Ends the pointer lease in the middle of a drag or not. No Leave follows.
    pub fn cancel_pointer(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
    ) -> Result<(), InputRefusal> {
        let (now, queue) = self.queue(connection, name)?;
        queue.cancel_pointer(now)
    }

    /// Stalls the input of every window whose application is past its deadline.
    pub fn expire(&mut self) {
        let windows = self
            .clients
            .values_mut()
            .flat_map(|client| client.windows.values_mut());
        for window in windows {
            window.queue.expire(self.now);
        }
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
            .and_then(|client| client.windows.get(&name))
            .is_some_and(|window| window.queue.overdue(self.now))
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

    fn queue(
        &mut self,
        connection: ConnectionId,
        name: WindowName,
    ) -> Result<(u64, &mut EventQueue), InputRefusal> {
        let now = self.now;
        let window = self.window(connection, name);
        Ok((now, &mut window.ok_or(InputRefusal::NoWindow)?.queue))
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
        Ok(window
            .queue
            .read(now)
            .map_or(ReadOutcome::Pending, |record| {
                ReadOutcome::Ready(record.to_vec())
            }))
    }

    /// Sixteen bytes at offset zero pin the current keymap. Its text is then at
    /// `generation << 32 | index`, for as long as it is current.
    fn read_keymap(&mut self, node: &Node, offset: u64, count: u32) -> Result<ReadOutcome, Errno> {
        let client = self.client(node)?;
        let current = client.keymap.as_ref();
        if offset == 0 {
            if count != KEYMAP_HEADER_BYTES {
                return Err(Errno::EINVAL);
            }
            let Some((generation, text)) = current else {
                return Ok(ReadOutcome::Pending);
            };
            let header = [*generation, XKB_TEXT, text.len() as u32, 0];
            client.keymap_pin = Some(*generation);
            return Ok(ReadOutcome::Ready(
                header
                    .iter()
                    .flat_map(|field| field.to_le_bytes())
                    .collect(),
            ));
        }
        let (generation, index) = ((offset >> 32) as u32, offset as u32 as usize);
        let (_, text) = current
            .filter(|(current, _)| *current == generation && client.keymap_pin == Some(generation))
            .ok_or(Errno::ESTALE)?;
        let rest = text.get(index..).unwrap_or_default();
        let part = &rest[..rest.len().min(count as usize)];
        Ok(ReadOutcome::Ready(part.to_vec()))
    }

    fn write_events(&mut self, node: &Node, name: WindowName, data: &[u8]) -> Result<(), Errno> {
        let window = self
            .client(node)?
            .windows
            .get_mut(&name)
            .ok_or(Errno::ESTALE)?;
        let ack = WindowAck::decode(data).map_err(|_| Errno::EINVAL)?;
        (window.queue.acknowledge(ack.serial))
            .then_some(())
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
        self.expected.remove(&connection);
        self.clients.remove(&connection);
        self.application.connection_closed(connection);
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        if access.connection != access.node.connection || access.epoch != access.node.epoch {
            return Err(Errno::ESTALE);
        }
        let client = self.client(access.node)?;
        let live = match access.node.file {
            File::Root | File::App | File::Keymap | File::Windows => true,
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
            (File::Root, WalkName::Child(KEYMAP)) => File::Keymap,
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
            File::Keymap => (3, false),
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
                File::Keymap => 0o400,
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
            File::Keymap => (&mut client.keymap_open, 0),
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
        if node.file == File::Keymap {
            return self.read_keymap(node, offset, count);
        }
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
            File::Keymap => return Err(Errno::EACCES),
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
                (KEYMAP.to_vec(), 3, File::Keymap),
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
            File::App | File::Keymap | File::Events(_) | File::Label(_) => {
                return Err(Errno::ENOTDIR);
            }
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
            File::Keymap => (client.keymap_open, client.keymap_pin) = (false, None),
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
