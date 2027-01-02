#![cfg(test)]

//! A bus of the test's own stands in for the host's. It speaks just enough
//! D-Bus to answer the lid source; no test reaches a real bus or a device.

use super::*;
use sophia_wake::Wake;
use std::io::{Read, Write};
use std::num::NonZeroU32;
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;
use zbus::zvariant::{DynamicType, Value};

const OWNER: &str = ":1.7";
const NEXT_OWNER: &str = ":1.8";
/// Long enough for a loaded machine, and never waited out by a passing test.
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Silence {
    #[default]
    None,
    Handshake,
    Get,
}

struct Script {
    owner: Option<&'static str>,
    uid: u32,
    lid: Value<'static>,
    silence: Silence,
    /// Signals sent right before and right after the lid is read, once.
    before_read: Vec<Message>,
    after_read: Vec<Message>,
    calls: Vec<String>,
    client: Option<UnixStream>,
    connections: usize,
}

struct Bus {
    path: PathBuf,
    script: Arc<Mutex<Script>>,
}

impl Bus {
    fn new(lid: impl Into<Value<'static>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "sophia-lid-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let script = Arc::new(Mutex::new(Script {
            owner: Some(OWNER),
            uid: 0,
            lid: lid.into(),
            silence: Silence::None,
            before_read: Vec::new(),
            after_read: Vec::new(),
            calls: Vec::new(),
            client: None,
            connections: 0,
        }));
        let served = Arc::clone(&script);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let script = Arc::clone(&served);
                // An ended connection is an ordinary end of its service.
                std::thread::spawn(move || serve(stream.unwrap(), &script));
            }
        });
        Self { path, script }
    }

    fn set(&self, change: impl FnOnce(&mut Script)) {
        change(&mut self.script.lock().unwrap());
    }

    fn send(&self, message: &Message) {
        let script = self.script.lock().unwrap();
        send(script.client.as_ref().unwrap(), message).unwrap();
    }

    fn watch(&self, wake: &Wake) -> LidWatch {
        LidWatch::start_at(&self.path, wake.notifier())
    }

    fn wait_for_reads(&self, count: usize) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let reads = self
                .script
                .lock()
                .unwrap()
                .calls
                .iter()
                .filter(|c| *c == "Get")
                .count();
            if reads >= count {
                return;
            }
            assert!(Instant::now() < deadline, "only {reads} lid reads");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn send(mut stream: &UnixStream, message: &Message) -> std::io::Result<()> {
    stream.write_all(message.data())
}

fn serve(stream: UnixStream, script: &Mutex<Script>) -> std::io::Result<()> {
    {
        let mut script = script.lock().unwrap();
        script.connections += 1;
        script.client = Some(stream.try_clone()?);
        if script.silence == Silence::Handshake {
            return Ok(());
        }
    }
    let mut input = &stream;
    loop {
        let mut line = Vec::new();
        while !line.ends_with(b"\r\n") {
            let mut byte = [0];
            input.read_exact(&mut byte)?;
            line.push(byte[0]);
        }
        let line = String::from_utf8(line).unwrap();
        match line.trim_start_matches('\0').split_whitespace().next() {
            Some("AUTH") => say(&stream, "OK 0123456789abcdef0123456789abcdef\r\n")?,
            Some("NEGOTIATE_UNIX_FD") => say(&stream, "AGREE_UNIX_FD\r\n")?,
            Some("BEGIN") => break,
            other => panic!("unexpected handshake {other:?}"),
        }
    }
    loop {
        let (serial, member) = read_call(&stream)?;
        let mut script = script.lock().unwrap();
        script.calls.push(member.clone());
        match member.as_str() {
            "Hello" => answer(&stream, serial, BUS_NAME, &":1.99")?,
            "AddMatch" => answer(&stream, serial, BUS_NAME, &())?,
            "GetNameOwner" => match script.owner {
                Some(owner) => answer(&stream, serial, BUS_NAME, &owner)?,
                None => refuse(&stream, serial)?,
            },
            "GetConnectionUnixUser" => answer(&stream, serial, BUS_NAME, &script.uid)?,
            "Get" if script.silence == Silence::Get => {}
            "Get" => {
                for signal in std::mem::take(&mut script.before_read) {
                    send(&stream, &signal)?;
                }
                let owner = script.owner.unwrap();
                answer(&stream, serial, owner, &script.lid)?;
                for signal in std::mem::take(&mut script.after_read) {
                    send(&stream, &signal)?;
                }
            }
            other => panic!("unexpected call {other}"),
        }
    }
}

fn say(mut stream: &UnixStream, line: &str) -> std::io::Result<()> {
    stream.write_all(line.as_bytes())
}

/// The serial and member of the next call; its arguments are not needed.
fn read_call(mut stream: &UnixStream) -> std::io::Result<(NonZeroU32, String)> {
    let mut head = [0; 16];
    stream.read_exact(&mut head)?;
    assert_eq!(head[0], b'l', "the client writes little endian here");
    let word = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
    let fields_len = word(12) as usize;
    let mut rest = vec![0; fields_len.next_multiple_of(8) + word(4) as usize];
    stream.read_exact(&mut rest)?;
    let mut at = 0;
    while at < fields_len {
        at = at.next_multiple_of(8);
        let (field, kind) = (rest[at], rest[at + 2]);
        at += 4;
        if kind == b'g' {
            at += usize::from(rest[at]) + 2;
            continue;
        }
        at = at.next_multiple_of(4);
        let value = u32::from_le_bytes(rest[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        if kind == b'u' {
            continue;
        }
        if field == 3 {
            let member = String::from_utf8(rest[at..at + value].to_vec()).unwrap();
            return Ok((NonZeroU32::new(word(8)).unwrap(), member));
        }
        at += value + 1;
    }
    panic!("a call without a member");
}

fn call(serial: NonZeroU32) -> Message {
    Message::method_call("/", "Any")
        .unwrap()
        .serial(serial)
        .build(&())
        .unwrap()
}

fn answer(
    stream: &UnixStream,
    serial: NonZeroU32,
    sender: &str,
    body: &(impl serde::Serialize + DynamicType),
) -> std::io::Result<()> {
    let reply = Message::method_return(&call(serial).header())
        .unwrap()
        .sender(sender)
        .unwrap()
        .build(body)
        .unwrap();
    send(stream, &reply)
}

fn refuse(stream: &UnixStream, serial: NonZeroU32) -> std::io::Result<()> {
    let name = "org.freedesktop.DBus.Error.NameHasNoOwner";
    let reply = Message::error(&call(serial).header(), name)
        .unwrap()
        .sender(BUS_NAME)
        .unwrap()
        .build(&"no such name")
        .unwrap();
    send(stream, &reply)
}

fn lid_signal(sender: &'static str, lid: impl Into<Value<'static>>) -> Message {
    properties_signal(sender, MANAGER, HashMap::from([(LID, lid.into())]), &[])
}

fn properties_signal(
    sender: &str,
    interface: &str,
    changed: HashMap<&str, Value<'_>>,
    invalidated: &[&str],
) -> Message {
    Message::signal(ROOT, PROPERTIES, "PropertiesChanged")
        .unwrap()
        .sender(sender)
        .unwrap()
        .build(&(interface, changed, invalidated))
        .unwrap()
}

fn owner_signal(old: &str, new: &str) -> Message {
    Message::signal(BUS_PATH, BUS_NAME, "NameOwnerChanged")
        .unwrap()
        .sender(BUS_NAME)
        .unwrap()
        .build(&(NAME, old, new))
        .unwrap()
}

/// Waits as the owner does: clear the wake, look, then sleep on it.
fn expect(watch: &LidWatch, wake: &Wake, state: LidState) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        wake.clear().unwrap();
        if watch.state() == state {
            return;
        }
        assert!(wake.wait(Some(deadline)).unwrap(), "never became {state:?}");
    }
}

fn expect_quiet(wake: &Wake) {
    let soon = Instant::now() + Duration::from_millis(100);
    assert!(!wake.wait(Some(soon)).unwrap(), "rang without a change");
}

#[test]
fn a_lid_closed_before_login_is_known_when_the_watch_starts() {
    let bus = Bus::new(true);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    assert_eq!(watch.state(), LidState::Closed);
    let calls = bus.script.lock().unwrap().calls.clone();
    let position = |name| calls.iter().position(|call| call == name).unwrap();
    assert_eq!(calls.iter().filter(|call| *call == "AddMatch").count(), 2);
    assert!(
        calls.iter().rposition(|call| call == "AddMatch").unwrap() < position("GetNameOwner"),
        "it listens before it reads: {calls:?}"
    );
}

#[test]
fn closing_and_opening_ring_once_each_and_a_repeat_rings_nothing() {
    let bus = Bus::new(false);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    assert_eq!(watch.state(), LidState::Open);
    expect_quiet(&wake);
    bus.send(&lid_signal(OWNER, true));
    expect(&watch, &wake, LidState::Closed);
    bus.send(&lid_signal(OWNER, true));
    expect_quiet(&wake);
    bus.send(&lid_signal(OWNER, false));
    expect(&watch, &wake, LidState::Open);
}

#[test]
fn a_service_that_never_signals_still_follows_the_lid_both_ways() {
    let bus = Bus::new(false);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    assert_eq!(watch.state(), LidState::Open);
    bus.set(|s| s.lid = true.into());
    expect(&watch, &wake, LidState::Closed);
    wake.clear().unwrap();
    expect_quiet(&wake);
    bus.set(|s| s.lid = false.into());
    expect(&watch, &wake, LidState::Open);
    assert_eq!(bus.script.lock().unwrap().connections, 1);
}

#[test]
fn unchanged_reads_and_signals_older_than_the_reply_do_not_ring() {
    let bus = Bus::new(false);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    bus.set(|s| s.before_read.push(lid_signal(OWNER, true)));
    bus.wait_for_reads(3);
    expect_quiet(&wake);
    assert_eq!(watch.state(), LidState::Open);
}

#[test]
fn a_service_replaced_during_a_read_must_be_verified_again() {
    let bus = Bus::new(true);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    assert_eq!(watch.state(), LidState::Closed);
    bus.set(|s| {
        s.before_read.push(owner_signal(OWNER, NEXT_OWNER));
        s.uid = 1000;
    });
    expect(&watch, &wake, LidState::Open);
    bus.send(&lid_signal(OWNER, true));
    expect_quiet(&wake);
}

#[test]
fn a_periodic_read_can_be_interrupted_at_shutdown() {
    let bus = Bus::new(false);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    bus.set(|s| s.silence = Silence::Get);
    bus.wait_for_reads(2);
    let shared = Arc::downgrade(&watch.shared);
    drop(watch);
    assert!(shared.upgrade().is_none(), "the worker was left behind");
    expect_quiet(&wake);
}

#[test]
fn a_change_right_after_the_read_is_not_lost() {
    let bus = Bus::new(false);
    bus.set(|script| script.after_read = vec![lid_signal(OWNER, true)]);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    expect(&watch, &wake, LidState::Closed);
}

#[test]
fn a_signal_older_than_the_read_does_not_undo_it() {
    let bus = Bus::new(false);
    bus.set(|script| script.before_read = vec![lid_signal(OWNER, true)]);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    expect_quiet(&wake);
    assert_eq!(watch.state(), LidState::Open);
}

#[test]
fn a_lost_service_opens_the_lid_and_its_successor_is_asked_again() {
    let bus = Bus::new(true);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    assert_eq!(watch.state(), LidState::Closed);
    bus.set(|script| script.owner = None);
    bus.send(&owner_signal(OWNER, ""));
    expect(&watch, &wake, LidState::Open);
    // The old owner has no say any more.
    bus.send(&lid_signal(OWNER, true));
    expect_quiet(&wake);
    bus.set(|script| script.owner = Some(NEXT_OWNER));
    bus.send(&owner_signal("", NEXT_OWNER));
    expect(&watch, &wake, LidState::Closed);
    bus.send(&lid_signal(OWNER, false));
    expect_quiet(&wake);
    bus.send(&lid_signal(NEXT_OWNER, false));
    expect(&watch, &wake, LidState::Open);
}

#[test]
fn a_service_root_does_not_own_is_not_believed() {
    let bus = Bus::new(true);
    bus.set(|script| script.uid = 1000);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    assert_eq!(watch.state(), LidState::Open);
    bus.send(&lid_signal(OWNER, true));
    expect_quiet(&wake);
    assert!(!bus.script.lock().unwrap().calls.contains(&"Get".into()));
}

#[test]
fn only_the_owner_speaking_of_its_manager_moves_the_lid() {
    let bus = Bus::new(false);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    bus.send(&lid_signal(":1.66", true));
    let closed = || HashMap::from([(LID, Value::from(true))]);
    bus.send(&properties_signal(
        OWNER,
        crate::live_session::login::SESSION,
        closed(),
        &[],
    ));
    let other = HashMap::from([("Docked", Value::from(true))]);
    bus.send(&properties_signal(OWNER, MANAGER, other, &[]));
    expect_quiet(&wake);
    assert_eq!(watch.state(), LidState::Open);
}

#[test]
fn a_lid_named_without_a_usable_value_is_open() {
    let bus = Bus::new("closed");
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    assert_eq!(watch.state(), LidState::Open);
    for unknown in [
        lid_signal(OWNER, "closed"),
        properties_signal(OWNER, MANAGER, HashMap::new(), &[LID]),
    ] {
        bus.send(&lid_signal(OWNER, true));
        expect(&watch, &wake, LidState::Closed);
        bus.send(&unknown);
        expect(&watch, &wake, LidState::Open);
    }
}

#[test]
fn a_lost_bus_opens_the_lid_and_is_joined_again() {
    let bus = Bus::new(true);
    let wake = Wake::new().unwrap();
    let watch = bus.watch(&wake);
    assert_eq!(watch.state(), LidState::Closed);
    bus.set(|script| {
        let client = script.client.take().unwrap();
        client.shutdown(Shutdown::Both).unwrap();
    });
    expect(&watch, &wake, LidState::Open);
    expect(&watch, &wake, LidState::Closed);
    assert_eq!(bus.script.lock().unwrap().connections, 2);
}

#[test]
fn without_a_bus_the_start_does_not_wait() {
    let wake = Wake::new().unwrap();
    let started = Instant::now();
    let watch = LidWatch::start_at(Path::new("/nonexistent/sophia-lid"), wake.notifier());
    assert!(started.elapsed() < STARTUP_LIMIT);
    assert_eq!(watch.state(), LidState::Open);
}

/// The worker is in the handshake, in a call or between signals. Each start
/// and each stop keeps its limit, and the worker is gone, not left behind.
#[test]
fn a_silent_bus_delays_neither_the_start_nor_the_stop() {
    for silence in [Silence::Handshake, Silence::Get, Silence::None] {
        let bus = Bus::new(true);
        bus.set(|script| script.silence = silence);
        let wake = Wake::new().unwrap();
        let started = Instant::now();
        let watch = bus.watch(&wake);
        let margin = Duration::from_millis(250);
        assert!(started.elapsed() < STARTUP_LIMIT + margin);
        let known = silence == Silence::None;
        assert_eq!(watch.state() == LidState::Closed, known);
        let shared = Arc::downgrade(&watch.shared);
        wake.clear().unwrap();
        let stopping = Instant::now();
        drop(watch);
        assert!(stopping.elapsed() < STOP_LIMIT + margin);
        assert!(shared.upgrade().is_none(), "the worker was left behind");
        expect_quiet(&wake);
    }
}

/// What a worker that could not be interrupted may still do: nothing.
#[test]
fn a_stopped_watch_neither_publishes_rings_nor_connects() {
    let bus = Bus::new(true);
    let wake = Wake::new().unwrap();
    let shared = Shared {
        slot: Mutex::default(),
        stop: Condvar::new(),
        wake: wake.notifier(),
    };
    shared.stop();
    shared.publish(LidState::Closed);
    assert_eq!(shared.slot().state, LidState::Open);
    assert!(shared.connect(&bus.path).is_err());
    assert!(!shared.pause(PATIENCE));
    expect_quiet(&wake);
}
