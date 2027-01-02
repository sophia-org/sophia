//! Whether the laptop lid is closed, as the login service reports it.
//!
//! A hint for choosing outputs, never a fact anything may depend on: whatever
//! is unknown reads as open, so a host without the service, or one that lost
//! it, keeps its built-in panel.
use super::{BUS, CALL_TIMEOUT, Login, MANAGER, NAME, ROOT};
use async_io::Timer;
use futures_lite::{StreamExt, future};
use std::collections::HashMap;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;
use zbus::MessageStream;
use zbus::blocking::connection::Builder;
use zbus::message::{Message, Sequence, Type};
use zbus::zvariant::OwnedValue;

const BUS_NAME: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const LID: &str = "LidClosed";

/// How long a login waits for the first answer.
const STARTUP_LIMIT: Duration = Duration::from_millis(500);
/// How long the end of a session waits for the worker.
const STOP_LIMIT: Duration = Duration::from_millis(250);
/// Some login services update LidClosed without emitting PropertiesChanged.
const RECHECK: Duration = Duration::from_millis(500);
const RETRY_FIRST: Duration = Duration::from_secs(1);
const RETRY_LAST: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::live_session) enum LidState {
    /// Open, or not known to be closed.
    #[default]
    Open,
    Closed,
}

/// Follows the lid on a worker of its own. The owner reads the latest state;
/// its wake rings after each change.
pub(in crate::live_session) struct LidWatch {
    shared: Arc<Shared>,
    /// Disconnects when the worker has ended.
    ended: Receiver<()>,
    worker: Option<JoinHandle<()>>,
}

impl LidWatch {
    /// Never fails, and waits a bounded time for the first answer. A later
    /// one arrives as a change.
    pub(in crate::live_session) fn start(wake: sophia_wake::Notifier) -> Self {
        Self::start_at(Path::new(BUS), wake)
    }

    fn start_at(bus: &Path, wake: sophia_wake::Notifier) -> Self {
        let shared = Arc::new(Shared {
            slot: Mutex::default(),
            stop: Condvar::new(),
            wake,
        });
        let (first, answered) = sync_channel(1);
        let (alive, ended) = sync_channel(0);
        let worker = {
            let shared = Arc::clone(&shared);
            let bus = bus.to_owned();
            std::thread::Builder::new()
                .name("sophia-lid".into())
                .spawn(move || {
                    let _alive: SyncSender<()> = alive;
                    follow(&shared, bus, first);
                })
        };
        let worker = worker
            .inspect_err(|error| tracing::warn!(%error, "the lid is not followed"))
            .ok();
        // A worker that could not start has dropped its sender already.
        let _ = answered.recv_timeout(STARTUP_LIMIT);
        Self {
            shared,
            ended,
            worker,
        }
    }

    pub(in crate::live_session) fn state(&self) -> LidState {
        self.shared.slot().state
    }
}

impl Drop for LidWatch {
    fn drop(&mut self) {
        self.shared.stop();
        let Some(worker) = self.worker.take() else {
            return;
        };
        // Nothing is ever sent: only the worker's end disconnects this.
        if self.ended.recv_timeout(STOP_LIMIT)
            == Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        {
            let _ = worker.join();
        } else {
            // It holds the slot and a weak wake, and may publish to neither.
            tracing::warn!("the lid worker did not stop in time and was left behind");
        }
    }
}

#[derive(Default)]
struct Slot {
    state: LidState,
    stopped: bool,
    /// The worker's connection, kept to interrupt whatever it waits for.
    socket: Option<UnixStream>,
}

struct Shared {
    slot: Mutex<Slot>,
    stop: Condvar,
    wake: sophia_wake::Notifier,
}

impl Shared {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn publish(&self, state: LidState) {
        let mut slot = self.slot();
        if !slot.stopped && slot.state != state {
            slot.state = state;
            // Rung under the lock, so nothing rings once `stop` has returned.
            self.wake.notify();
        }
    }

    fn stop(&self) {
        let mut slot = self.slot();
        slot.stopped = true;
        if let Some(socket) = slot.socket.take() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        self.stop.notify_all();
    }

    fn stopped(&self) -> bool {
        self.slot().stopped
    }

    /// Connects, unless the watch has stopped meanwhile.
    fn connect(&self, bus: &Path) -> Result<UnixStream, zbus::Error> {
        let stream = UnixStream::connect(bus)?;
        let socket = stream.try_clone()?;
        let mut slot = self.slot();
        if slot.stopped {
            return Err(zbus::Error::Failure("the lid watch has stopped".into()));
        }
        slot.socket = Some(socket);
        Ok(stream)
    }

    /// Waits before the next attempt; `false` once the watch has stopped.
    fn pause(&self, delay: Duration) -> bool {
        let slot = self.slot();
        let (slot, _) = self
            .stop
            .wait_timeout_while(slot, delay, |slot| !slot.stopped)
            .unwrap_or_else(|error| error.into_inner());
        !slot.stopped
    }
}

fn follow(shared: &Shared, bus: PathBuf, first: SyncSender<()>) {
    let mut first = Some(first);
    let mut delay = RETRY_FIRST;
    while !shared.stopped() {
        let mut followed = false;
        let end = follow_connection(shared, &bus, || {
            followed = true;
            first = None;
        });
        shared.publish(LidState::Open);
        // The first attempt has answered too: nothing is known.
        first = None;
        if let Err(error) = end {
            tracing::debug!(%error, "the lid source is unavailable");
        }
        if followed {
            delay = RETRY_FIRST;
        }
        if !shared.pause(delay) {
            return;
        }
        delay = (delay * 2).min(RETRY_LAST);
    }
}

/// The login service whose word is taken, until the bus names another.
struct Source {
    owner: String,
    /// What was read is newer than any signal received before this.
    read_at: Sequence,
}

/// Follows one connection until it fails or the watch stops.
fn follow_connection(
    shared: &Shared,
    bus: &Path,
    answered: impl FnOnce(),
) -> Result<(), zbus::Error> {
    let connection = Builder::async_io_unix_stream(shared.connect(bus)?)
        .method_timeout(CALL_TIMEOUT)
        .build()?;
    let login = Login(connection);
    // Listen first, then read: a change in between is then only seen twice.
    // One iterator carries both signals, in the order the bus sent them.
    let mut messages = MessageStream::from(login.0.inner());
    for rule in [
        format!(
            "type='signal',sender='{BUS_NAME}',path='{BUS_PATH}',interface='{BUS_NAME}',\
             member='NameOwnerChanged',arg0='{NAME}'"
        ),
        format!(
            "type='signal',sender='{NAME}',path='{ROOT}',interface='{PROPERTIES}',\
             member='PropertiesChanged',arg0='{MANAGER}'"
        ),
    ] {
        login
            .0
            .call_method(Some(BUS_NAME), BUS_PATH, Some(BUS_NAME), "AddMatch", &rule)?;
    }
    let mut source = refresh(shared, &login)?;
    answered();
    let mut timer = Timer::after(RECHECK);
    loop {
        // A steady stream of unrelated signals must not postpone the next read.
        let due = async {
            (&mut timer).await;
            None
        };
        let incoming = async { Some(messages.next().await) };
        let event = async_io::block_on(future::or(due, incoming));
        if shared.stopped() {
            return Ok(());
        }
        let message = match event {
            Some(Some(message)) => message?,
            Some(None) => return Ok(()),
            None => {
                if let Some(source) = &mut source {
                    source.recheck(shared, &login)?;
                }
                timer.set_after(RECHECK);
                continue;
            }
        };
        if message.message_type() != Type::Signal {
            continue;
        }
        // A property read does not verify ownership. Process owner changes even
        // when one was queued before the last reply from the old service.
        if owner_changed(&message) {
            // The old owner's word ended with it, before anyone else is asked.
            shared.publish(LidState::Open);
            source = refresh(shared, &login)?;
        } else if let Some(source) = &source
            && message.recv_position() >= source.read_at
            && let Some(state) = changed_lid(&message, &source.owner)
        {
            shared.publish(state);
        }
    }
}

impl Source {
    /// Ask the same verified connection. Never accept a signal queued before
    /// this reply as a newer lid state.
    fn recheck(&mut self, shared: &Shared, login: &Login) -> zbus::Result<()> {
        match login.lid(&self.owner) {
            Ok((state, position)) => {
                self.read_at = position;
                shared.publish(state);
            }
            Err(error) if lost(&error) => return Err(error),
            Err(_) => shared.publish(LidState::Open),
        }
        Ok(())
    }
}

/// Finds the service, checks it and reads the lid. No trusted service is an
/// answer, an open lid; only a failing connection is an error.
fn refresh(shared: &Shared, login: &Login) -> Result<Option<Source>, zbus::Error> {
    let answer = (|| {
        let owner = login.owner()?;
        let (state, read_at) = match login.lid(&owner) {
            Err(error) if !lost(&error) => (LidState::Open, Sequence::default()),
            answer => answer?,
        };
        // Whoever replaced it is announced by a signal still to come.
        Ok((login.owner()? == owner).then_some((Source { owner, read_at }, state)))
    })();
    let answer = match answer {
        Err(error) if lost(&error) => return Err(error),
        answer => answer.unwrap_or_default(),
    };
    let (source, state) = answer.unzip();
    shared.publish(state.unwrap_or_default());
    Ok(source)
}

/// Whether the connection failed, and not the question asked over it.
fn lost(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::InputOutput(_))
}

impl Login {
    fn lid(&self, owner: &str) -> zbus::Result<(LidState, Sequence)> {
        let reply =
            self.0
                .call_method(Some(owner), ROOT, Some(PROPERTIES), "Get", &(MANAGER, LID))?;
        let value: OwnedValue = reply.body().deserialize()?;
        Ok((lid_state(Some(value)), reply.recv_position()))
    }
}

fn lid_state(value: Option<OwnedValue>) -> LidState {
    match value.map(bool::try_from) {
        Some(Ok(true)) => LidState::Closed,
        _ => LidState::Open,
    }
}

fn owner_changed(message: &Message) -> bool {
    signal(message, BUS_NAME, BUS_PATH, BUS_NAME, "NameOwnerChanged")
        && message
            .body()
            .deserialize::<(String, String, String)>()
            .is_ok_and(|(name, _, _)| name == NAME)
}

/// The lid, if the trusted owner says here that it changed.
fn changed_lid(message: &Message, owner: &str) -> Option<LidState> {
    if !signal(message, owner, ROOT, PROPERTIES, "PropertiesChanged") {
        return None;
    }
    let body = message.body();
    let Ok((interface, mut changed, invalidated)) =
        body.deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
    else {
        return Some(LidState::Open);
    };
    if interface != MANAGER {
        return None;
    }
    // Named without a value, it is unknown.
    (changed.contains_key(LID) || invalidated.iter().any(|name| name == LID))
        .then(|| lid_state(changed.remove(LID)))
}

fn signal(message: &Message, sender: &str, path: &str, interface: &str, member: &str) -> bool {
    let header = message.header();
    header.sender().is_some_and(|name| name.as_str() == sender)
        && header.path().is_some_and(|name| name.as_str() == path)
        && header
            .interface()
            .is_some_and(|name| name.as_str() == interface)
        && header.member().is_some_and(|name| name.as_str() == member)
}

#[path = "../../../tests/support/login_lid.rs"]
mod tests;
