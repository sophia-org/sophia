//! Carries a seat's commands from Session's loop to the thread that serves one
//! application, and back what `WindowSeat` has to know of its windows.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel};

use sophia_9p::ConnectionId;
use sophia_protocol::application_files::WindowName;

use super::{InputRefusal, WindowCommand, WindowExport};

/// Commands that may wait for a serving thread. It takes all of them at each
/// turn, so a full queue means that the thread has stopped.
const MAX_WAITING_COMMANDS: usize = 1024;

/// What Session passes on to its `WindowSeat`, in this order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowNotice {
    Settled,
    Stalled,
    Ready,
    Gone,
}

/// A command, and how many stalls of its window Session knew of. What was sent
/// before Session heard of a stall is dropped, even if the window has recovered.
struct Sent {
    name: WindowName,
    stalls: u64,
    /// None only makes the window known, so that its end is told.
    command: Option<WindowCommand>,
}

/// The serving thread has ended or stopped. All windows of the link are gone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LinkEnded;

/// Session's end, for one connection of an application.
pub struct WindowLink {
    commands: SyncSender<Sent>,
    notices: Receiver<(WindowName, WindowNotice)>,
    stalls: BTreeMap<WindowName, u64>,
    wake: Box<dyn Fn() + Send>,
}

impl WindowLink {
    pub fn send(&self, name: WindowName, command: WindowCommand) -> Result<(), LinkEnded> {
        self.push(name, Some(command))
    }

    /// From now on the end of the window is told, even if it has ended already.
    pub fn watch(&self, name: WindowName) -> Result<(), LinkEnded> {
        self.push(name, None)
    }

    fn push(&self, name: WindowName, command: Option<WindowCommand>) -> Result<(), LinkEnded> {
        let stalls = self.stalls.get(&name).copied().unwrap_or(0);
        let sent = Sent {
            name,
            stalls,
            command,
        };
        self.commands.try_send(sent).map_err(|_| LinkEnded)?;
        (self.wake)();
        Ok(())
    }

    /// The next notice, or none for now.
    pub fn notice(&mut self) -> Result<Option<(WindowName, WindowNotice)>, LinkEnded> {
        match self.notices.try_recv() {
            Ok((name, notice)) => {
                match notice {
                    WindowNotice::Stalled => *self.stalls.entry(name).or_default() += 1,
                    WindowNotice::Gone => drop(self.stalls.remove(&name)),
                    WindowNotice::Settled | WindowNotice::Ready => {}
                }
                Ok(Some((name, notice)))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(LinkEnded),
        }
    }
}

#[derive(Default)]
struct Known {
    stalls: u64,
    stalled: bool,
    /// An Unfocus was carried out and its end not yet told.
    settling: bool,
}

/// The serving thread's end. A window is known once it is watched or commanded.
pub(super) struct WindowPort {
    commands: Receiver<Sent>,
    /// Without a bound of its own: each notice answers a command.
    notices: Sender<(WindowName, WindowNotice)>,
    windows: BTreeMap<WindowName, Known>,
    notify: Box<dyn Fn() + Send>,
}

/// `wake` wakes the serving thread and `notify` wakes Session.
pub(super) fn link(
    wake: Box<dyn Fn() + Send>,
    notify: Box<dyn Fn() + Send>,
) -> (WindowLink, WindowPort) {
    let (commands, taken) = sync_channel(MAX_WAITING_COMMANDS);
    let (notices, heard) = channel();
    let link = WindowLink {
        commands,
        notices: heard,
        stalls: BTreeMap::new(),
        wake,
    };
    let port = WindowPort {
        commands: taken,
        notices,
        windows: BTreeMap::new(),
        notify,
    };
    (link, port)
}

impl WindowPort {
    /// Before the application's requests are served, and after the deadlines
    /// were looked at: an Ack that has come meanwhile would hide a stall.
    pub(super) fn before(&mut self, export: &mut WindowExport, connection: ConnectionId) {
        let mut told = self.look(export, connection);
        while let Ok(sent) = self.commands.try_recv() {
            let known = self.windows.entry(sent.name).or_default();
            let Some(command) = sent.command else {
                continue;
            };
            if known.stalled || sent.stalls != known.stalls {
                continue;
            }
            match export.command(connection, sent.name, command) {
                Ok(()) => known.settling |= command == WindowCommand::Unfocus,
                Err(InputRefusal::Stalled) => {
                    known.stall();
                    told |= self
                        .notices
                        .send((sent.name, WindowNotice::Stalled))
                        .is_ok();
                }
                // `look` tells of the window's end. An Invalid one lost a race
                // with a new keymap, which has ended the lease.
                Err(InputRefusal::NoWindow | InputRefusal::Invalid) => {
                    known.settling |= command == WindowCommand::Unfocus;
                }
            }
        }
        if told {
            (self.notify)();
        }
    }

    /// After the application's requests were served.
    pub(super) fn after(&mut self, export: &mut WindowExport, connection: ConnectionId) {
        if self.look(export, connection) {
            (self.notify)();
        }
    }

    fn look(&mut self, export: &mut WindowExport, connection: ConnectionId) -> bool {
        let mut told = false;
        let mut gone = BTreeSet::new();
        for (&name, known) in &mut self.windows {
            let mut tell = |notice| told |= self.notices.send((name, notice)).is_ok();
            if !export.has_window(connection, name) {
                gone.insert(name);
                tell(WindowNotice::Gone);
                continue;
            }
            let takes_input = export.takes_input(connection, name);
            if !takes_input && !known.stalled {
                known.stall();
                tell(WindowNotice::Stalled);
            } else if takes_input && known.stalled {
                known.stalled = false;
                tell(WindowNotice::Ready);
            }
            if known.settling && export.unfocused(connection, name) {
                known.settling = false;
                tell(WindowNotice::Settled);
            }
        }
        self.windows.retain(|name, _| !gone.contains(name));
        told
    }
}

impl Drop for WindowPort {
    /// Session may be asleep. It must find the link ended when it wakes, so the
    /// sender goes first.
    fn drop(&mut self) {
        self.notices = channel().0;
        (self.notify)();
    }
}

impl Known {
    fn stall(&mut self) {
        self.stalled = true;
        self.stalls += 1;
        // The stall itself lets the next window have the focus.
        self.settling = false;
    }
}
