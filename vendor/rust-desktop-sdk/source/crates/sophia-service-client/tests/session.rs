//! Both profiles against a scripted peer and a supplied clock. The C SDK's
//! `service_session_test.c` runs the same scenarios.
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_service_client::protocol::{
    Action, ActionOutcome, BatteryFacts, BatteryFlow, Change, Connection, Contents, Device,
    Direction, Endpoint, MAX_CONTENTS_BYTES, NetworkFacts, PowerAction, PowerFacts, Profile,
    Service, SessionAction, SessionFacts, State, SystemFacts, VolumeFacts, encode_action_outcome,
    encode_battery_snapshot, encode_network_snapshot, encode_power_action, encode_power_snapshot,
    encode_session_action, encode_snapshot, encode_volume_action, encode_volume_snapshot,
};
use sophia_service_client::{
    ActionStatus, Battery, Demand, Error, Network, Object, Outcome, Perform, PerformPower, Session,
    System,
};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const PROVIDER: Profile = Profile::Provider(Service::System);
const SERVICES: [&str; 8] = [
    "system", "battery", "volume", "network", "session", "power", "theme", "settings",
];
const START: u64 = 100;
const DEADLINE: u64 = 10_000;

fn number(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .rev()
        .fold(0, |value, byte| value << 8 | u64::from(*byte))
}

fn record(kind: u16, sequence: u64, body: &[u8]) -> Vec<u8> {
    let mut bytes = (32 + body.len() as u32).to_le_bytes().to_vec();
    bytes.extend([1, 0]);
    bytes.extend(kind.to_le_bytes());
    for field in [7, 0, sequence] {
        bytes.extend(u64::to_le_bytes(field));
    }
    bytes.extend(body);
    bytes
}

fn words(fields: &[u64]) -> Vec<u8> {
    fields
        .iter()
        .flat_map(|field| field.to_le_bytes())
        .collect()
}

fn busy(permille: u16) -> State {
    State::Available(SystemFacts {
        cpu_busy_permille: Some(permille),
        ..SystemFacts::default()
    })
}

fn charge(permille: u16) -> State<BatteryFacts> {
    State::Available(BatteryFacts {
        charge_permille: Some(permille),
        flow: Some(BatteryFlow::Charging),
        ..BatteryFacts::default()
    })
}

/// The files of one connection, answered only when the test says so.
struct Peer {
    socket: UnixStream,
    input: Vec<u8>,
    names: HashMap<u64, String>,
    iounit: u32,
    api: String,
    /// The body that answers negotiation, with its kind.
    answer: (u16, [u8; 8]),
    journal: Vec<u8>,
    sequence: u64,
    reading: Option<(u16, usize, usize)>,
    staged: Vec<u8>,
    /// Every candidate that reached `submit`, accepted or not.
    submitted: Vec<Vec<u8>>,
    /// Errors for the next submits, before any succeeds.
    refusals: Vec<u32>,
    /// `system`: its bytes, or the error an open gets.
    system: Result<Vec<u8>, u32>,
    battery: Result<Vec<u8>, u32>,
    volume: Result<Vec<u8>, u32>,
    network: Result<Vec<u8>, u32>,
    session: Result<Vec<u8>, u32>,
    power: Result<Vec<u8>, u32>,
    theme: Result<Vec<u8>, u32>,
    settings: Result<Vec<u8>, u32>,
    pinned: Vec<u8>,
    /// Leaves reads of `system` unanswered.
    stalled: Option<(u16, usize, usize)>,
    stall: bool,
    opens: usize,
    acknowledged: u64,
    ack_count: u32,
}

impl Peer {
    fn new(socket: UnixStream, provider: bool) -> Self {
        let role = if provider { "provider" } else { "reader" };
        Self {
            socket,
            input: vec![],
            names: HashMap::new(),
            iounit: 0,
            api: format!("sophia-service-files version=1 role={role} epoch=7 fd_transfer=none\n"),
            answer: (
                16,
                if provider {
                    [1, 0, 1, 0, 1, 0, 0, 0]
                } else {
                    [1, 0, 2, 0, 0, 0, 0, 0]
                },
            ),
            journal: vec![],
            sequence: 0,
            reading: None,
            staged: vec![],
            submitted: vec![],
            refusals: vec![],
            system: Err(11),
            battery: Err(11),
            volume: Err(11),
            network: Err(11),
            session: Err(11),
            power: Err(11),
            theme: Err(11),
            settings: Err(11),
            pinned: vec![],
            stalled: None,
            stall: false,
            opens: 0,
            acknowledged: 0,
            ack_count: 16,
        }
    }

    fn send(&mut self, kind: u8, tag: u16, body: &[u8]) {
        let mut frame = (7 + body.len() as u32).to_le_bytes().to_vec();
        frame.push(kind);
        frame.extend(tag.to_le_bytes());
        frame.extend(body);
        // The session may already have closed on an earlier fault.
        let _ = self.socket.write_all(&frame);
    }

    fn event(&mut self, kind: u16, body: &[u8]) {
        self.sequence += 1;
        self.journal.extend(record(kind, self.sequence, body));
        self.wake();
    }

    fn demand(&mut self, generation: u64, active: u64) {
        self.event(32, &words(&[generation, active]));
    }

    fn announce(&mut self, generation: u64) {
        self.event(19, &words(&[2, generation, 90 + generation]));
    }

    fn publish(&mut self, generation: u64, state: State) {
        // A snapshot has the same body, with the generation in the same place.
        let snapshot = encode_snapshot(7, 1, generation, state).unwrap();
        self.system = Ok(record(2, 0, &snapshot[32..]));
    }

    fn publish_battery(&mut self, generation: u64, state: State<BatteryFacts>) {
        let snapshot = encode_battery_snapshot(7, 1, generation, state).unwrap();
        self.battery = Ok(record(3, 0, &snapshot[32..]));
        self.event(19, &words(&[3, generation, 190 + generation]));
    }

    fn publish_volume(&mut self, generation: u64, target: u64, state: &State<VolumeFacts>) {
        let mut snapshot = encode_volume_snapshot(7, 1, generation, state).unwrap();
        snapshot[56..64].copy_from_slice(&target.to_le_bytes());
        self.volume = Ok(record(4, 0, &snapshot[32..]));
        self.event(19, &words(&[4, generation, 290 + generation]));
    }

    fn publish_network(&mut self, generation: u64, state: State<NetworkFacts>) {
        let snapshot = encode_network_snapshot(7, 1, generation, state).unwrap();
        self.network = Ok(record(5, 0, &snapshot[32..]));
        self.event(19, &words(&[5, generation, 390 + generation]));
    }

    /// The target is twenty more than the generation.
    fn publish_choices(&mut self, service: Service, generation: u64, first: bool, second: bool) {
        let facts = PowerFacts {
            can_restart: first,
            can_shut_down: second,
        };
        let state = State::Available(facts);
        let mut snapshot = encode_power_snapshot(7, 1, generation, state).unwrap();
        snapshot[56..64].copy_from_slice(&(20 + generation).to_le_bytes());
        let kind = if service == Service::Power { 7 } else { 6 };
        let object = Ok(record(kind, 0, &snapshot[32..]));
        if service == Service::Power {
            self.power = object;
        } else {
            self.session = object;
        }
        self.event(19, &words(&[kind.into(), generation, 490 + generation]));
    }

    /// A version of `size` bytes, each with the value of the version.
    fn publish_contents(&mut self, service: Service, generation: u64, version: u8, size: usize) {
        let mut body = words(&[generation, 1, size as u64, version.into()]);
        body.resize(32 + size, version);
        let kind = if service == Service::Theme { 8 } else { 9 };
        let object = Ok(record(kind, 0, &body));
        if service == Service::Theme {
            self.theme = object;
        } else {
            self.settings = object;
        }
        self.event(19, &words(&[kind.into(), generation, 590 + generation]));
    }

    fn slice(&mut self, tag: u16, bytes: &[u8], offset: usize, count: usize) {
        let end = bytes.len().min(offset + count);
        let part = &bytes[offset.min(end)..end];
        let mut body = (part.len() as u32).to_le_bytes().to_vec();
        body.extend(part);
        self.send(117, tag, &body);
    }

    fn wake(&mut self) {
        if let Some((tag, offset, count)) = self.reading
            && offset < self.journal.len()
        {
            self.reading = None;
            let journal = self.journal.clone();
            self.slice(tag, &journal, offset, count);
        }
    }

    fn resume(&mut self) {
        self.stall = false;
        let (tag, offset, count) = self.stalled.take().unwrap();
        let pinned = self.pinned.clone();
        self.slice(tag, &pinned, offset, count);
    }

    /// Answers every whole request received. Returns whether there was one.
    fn serve(&mut self) -> bool {
        let mut chunk = [0; 4096];
        loop {
            match self.socket.read(&mut chunk) {
                Ok(0) => break,
                Ok(count) => self.input.extend(&chunk[..count]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::ConnectionReset => break,
                Err(error) => panic!("{error}"),
            }
        }
        let mut served = false;
        while self.input.len() >= 7 {
            let length = number(&self.input[..4]) as usize;
            if self.input.len() < length {
                break;
            }
            let frame: Vec<u8> = self.input.drain(..length).collect();
            self.answer(frame[4], number(&frame[5..7]) as u16, &frame[7..]);
            served = true;
        }
        served
    }

    fn answer(&mut self, kind: u8, tag: u16, body: &[u8]) {
        let fid = number(&body[..4]);
        let name = self.names.get(&fid).cloned().unwrap_or_default();
        let place = || {
            (
                number(&body[4..12]) as usize,
                number(&body[12..16]) as usize,
            )
        };
        match kind {
            100 => self.send(101, tag, body),
            104 => {
                let mut qid = [0; 13];
                qid[0] = 128;
                self.send(105, tag, &qid);
            }
            110 => {
                let name = String::from_utf8(body[12..].to_vec()).unwrap();
                let previous = self.names.insert(number(&body[4..8]), name);
                assert_eq!(previous, None, "fid in use");
                assert!(self.names.len() <= 4, "the root is the fifth fid");
                let mut reply = [0; 15];
                reply[0] = 1;
                self.send(111, tag, &reply);
            }
            12 => {
                let flags = number(&body[4..8]);
                let expected = match name.as_str() {
                    "transaction" => 2,
                    "submit" | "ack" => 1,
                    _ => 0,
                };
                assert_eq!(flags, expected, "{name}");
                if name == "transaction" {
                    self.staged.clear();
                }
                if SERVICES.contains(&name.as_str()) {
                    self.opens += 1;
                    let object = match name.as_str() {
                        "system" => &self.system,
                        "battery" => &self.battery,
                        "volume" => &self.volume,
                        "network" => &self.network,
                        "session" => &self.session,
                        "power" => &self.power,
                        "theme" => &self.theme,
                        _ => &self.settings,
                    };
                    match object.clone() {
                        Ok(bytes) => self.pinned = bytes,
                        Err(errno) => return self.send(7, tag, &errno.to_le_bytes()),
                    }
                }
                let mut reply = [0; 17];
                reply[13..].copy_from_slice(&self.iounit.to_le_bytes());
                self.send(13, tag, &reply);
            }
            116 => {
                let (offset, count) = place();
                if self.iounit != 0 {
                    assert!(count <= self.iounit as usize);
                }
                match name.as_str() {
                    "events" => {
                        assert!(self.reading.replace((tag, offset, count)).is_none());
                        self.wake();
                    }
                    name if self.stall && SERVICES.contains(&name) => {
                        self.stalled = Some((tag, offset, count))
                    }
                    name if SERVICES.contains(&name) => {
                        let pinned = self.pinned.clone();
                        self.slice(tag, &pinned, offset, count);
                    }
                    "api" => {
                        let api = self.api.clone();
                        self.slice(tag, api.as_bytes(), offset, count);
                    }
                    "limits" => {
                        let limits = record(
                            1,
                            0,
                            &words(&[
                                64 << 32 | 1,
                                1024 << 32 | 4096,
                                2000 << 32 | 12_000,
                                3000 << 32 | 1000,
                            ]),
                        );
                        self.slice(tag, &limits, offset, count);
                    }
                    other => panic!("read of {other}"),
                }
            }
            118 => {
                let (offset, count) = place();
                let data = &body[16..];
                assert_eq!(data.len(), count);
                match name.as_str() {
                    "transaction" => {
                        assert_eq!(offset, self.staged.len());
                        self.staged.extend(data);
                    }
                    "submit" => {
                        assert_eq!(number(&data[16..24]) as usize, self.staged.len());
                        assert_eq!(data[8..16], self.staged[16..24]);
                        self.submitted.push(self.staged.clone());
                        if !self.refusals.is_empty() {
                            let errno = self.refusals.remove(0);
                            return self.send(7, tag, &errno.to_le_bytes());
                        }
                        let kind = number(&self.staged[6..8]);
                        let id = number(&self.staged[16..24]);
                        self.event(18, &words(&[id, kind]));
                        if kind == 256 {
                            let (kind, body) = self.answer;
                            self.event(kind, &body);
                        }
                    }
                    "ack" => {
                        let sequence = number(&data[8..16]);
                        assert!(sequence > self.acknowledged && sequence <= self.sequence);
                        self.acknowledged = sequence;
                        return self.send(119, tag, &self.ack_count.to_le_bytes());
                    }
                    other => panic!("write to {other}"),
                }
                self.send(119, tag, &(count as u32).to_le_bytes());
            }
            120 => {
                self.names.remove(&fid);
                self.send(121, tag, &[]);
            }
            other => panic!("request {other}"),
        }
    }
}

struct Rig {
    session: Session,
    peer: Peer,
    now: u64,
}

impl Rig {
    fn new(profile: Profile, change: impl FnOnce(&mut Peer)) -> Self {
        let (client, socket) = UnixStream::pair().unwrap();
        socket.set_nonblocking(true).unwrap();
        let mut peer = Peer::new(socket, profile != Profile::Reader);
        change(&mut peer);
        let limits = PipelineLimits {
            msize: 4096,
            max_outstanding: 3,
            max_fids: 5,
            max_buffered_output: 4096,
            max_buffered_input: 4096,
        };
        let end = Instant::now() + Duration::from_secs(5);
        let worker = std::thread::spawn(move || {
            let mut wire = Pipeline::over(client, limits, Duration::from_secs(5)).unwrap();
            let (tag, root) = wire.attach(b"", b"").unwrap();
            assert!(matches!(wire.wait(tag, end), Ok(Reply::Attach(_))));
            (wire, root)
        });
        while !worker.is_finished() {
            peer.serve();
            std::thread::yield_now();
        }
        let (wire, root) = worker.join().unwrap();
        let session = Session::new(wire, root, profile, START, DEADLINE).unwrap();
        Self {
            session,
            peer,
            now: START,
        }
    }

    /// Runs both sides until neither has anything to do.
    fn settle(&mut self) -> Result<(), Error> {
        let mut quiet = 0;
        while quiet < 3 {
            quiet = if self.peer.serve() { 0 } else { quiet + 1 };
            self.session.dispatch(self.now, 65536)?;
        }
        Ok(())
    }

    fn at(&mut self, now: u64) -> Result<(), Error> {
        self.now = now;
        self.settle()
    }

    fn publish(&mut self, demand: u64, state: State) -> Result<(), Error> {
        self.session.publish(demand, state, self.now)
    }
}

fn ready(profile: Profile) -> Rig {
    let mut rig = Rig::new(profile, |_| {});
    rig.settle().unwrap();
    assert!(rig.session.ready());
    assert_eq!(rig.peer.acknowledged, 2);
    assert_eq!(rig.session.next_wake(), None);
    rig
}

#[test]
fn a_provider_publishes_only_while_demanded() {
    let mut rig = ready(PROVIDER);
    assert_eq!(rig.session.demand(), None);
    assert_eq!(rig.session.publish_at(), None);
    assert_eq!(rig.publish(1, busy(1)), Err(Error::Stale));

    rig.peer.demand(1, 1);
    rig.settle().unwrap();
    let demand = |generation, active| Some(Demand { generation, active });
    assert_eq!(rig.session.demand(), demand(1, true));
    assert_eq!(rig.session.publish_at(), Some(0));
    let empty = State::Available(SystemFacts::default());
    assert_eq!(rig.publish(1, empty), Err(Error::Invalid));
    rig.publish(1, busy(375)).unwrap();
    assert_eq!(rig.session.outcome(), None);
    assert_eq!(rig.publish(1, busy(376)), Err(Error::Busy));
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::Accepted));
    assert_eq!(
        rig.peer.submitted[1],
        encode_snapshot(7, 2, 1, busy(375)).unwrap()
    );

    // One interval between candidates, plus a millisecond of rounding.
    assert_eq!(rig.session.publish_at(), Some(START + 1001));
    rig.at(START + 1000).unwrap();
    assert_eq!(rig.publish(1, busy(2)), Err(Error::Busy));
    rig.at(START + 1001).unwrap();
    rig.publish(1, State::Waiting).unwrap();
    rig.settle().unwrap();

    rig.peer.demand(2, 0);
    rig.settle().unwrap();
    assert_eq!(rig.session.demand(), demand(2, false));
    assert_eq!(rig.session.publish_at(), None);
    assert_eq!(rig.publish(2, busy(3)), Err(Error::Stale));
    rig.peer.demand(5, 1);
    rig.at(START + 5000).unwrap();
    assert_eq!(rig.publish(1, busy(3)), Err(Error::Stale));
    rig.publish(5, State::Unsupported).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::Accepted));
    assert_eq!(rig.peer.submitted.len(), 4);
    assert_eq!(rig.peer.acknowledged, rig.peer.sequence);
}

#[test]
fn a_refused_candidate_is_dropped_and_the_session_continues() {
    let mut rig = ready(PROVIDER);
    rig.peer.demand(1, 1);
    rig.settle().unwrap();
    rig.peer.refusals = vec![11];
    rig.publish(1, busy(1)).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::TooSoon));
    assert_eq!(rig.session.publish_at(), Some(START + 1001));

    rig.peer.refusals = vec![116];
    rig.at(START + 1001).unwrap();
    rig.publish(1, busy(2)).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::Stale));
    // The event has not arrived, but this demand is known to be over.
    assert!(!rig.session.demand().unwrap().active);
    assert_eq!(rig.session.publish_at(), None);
    rig.peer.demand(3, 1);
    rig.settle().unwrap();
    rig.publish(3, busy(3)).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::Accepted));
    // Each attempt had its own number.
    let ids: Vec<_> = rig
        .peer
        .submitted
        .iter()
        .map(|c| number(&c[16..24]))
        .collect();
    assert_eq!(ids, [1, 2, 3, 4]);
}

#[test]
fn a_reader_keeps_the_newest_object() {
    let mut rig = ready(Profile::Reader);
    assert_eq!(rig.session.system(), None);
    rig.peer.publish(1, State::Waiting);
    rig.peer.announce(1);
    rig.settle().unwrap();
    let system = |generation, state| Some(System { generation, state });
    assert_eq!(rig.session.system(), system(1, State::Waiting));

    // The object can be newer than its announcement, which then needs no read.
    rig.peer.publish(4, busy(4));
    rig.peer.announce(3);
    rig.settle().unwrap();
    assert_eq!(rig.session.system(), system(4, busy(4)));
    rig.peer.announce(4);
    rig.settle().unwrap();
    assert_eq!(rig.peer.opens, 2);
    assert_eq!(rig.publish(1, busy(1)), Err(Error::Invalid));
}

#[test]
fn an_announcement_during_a_read_prompts_another() {
    let mut rig = ready(Profile::Reader);
    rig.peer.publish(1, busy(1));
    rig.peer.stall = true;
    rig.peer.announce(1);
    rig.settle().unwrap();
    rig.peer.publish(2, State::Waiting);
    rig.peer.announce(2);
    rig.settle().unwrap();
    rig.peer.resume();
    rig.settle().unwrap();
    assert_eq!(rig.peer.opens, 2);
    assert_eq!(rig.session.system().unwrap().state, State::Waiting);
}

#[test]
fn a_lock_hides_the_value() {
    let mut rig = ready(Profile::Reader);
    rig.peer.publish(1, busy(1));
    rig.peer.announce(1);
    rig.settle().unwrap();
    rig.peer.system = Err(11);
    rig.peer.announce(2);
    rig.settle().unwrap();
    assert_eq!(rig.session.system(), None);
    assert_eq!(rig.session.next_wake(), Some(START + 10_000));
    rig.at(START + 9_999).unwrap();
    assert_eq!(rig.peer.opens, 2);
    // Without another announcement it looks again.
    rig.at(START + 10_000).unwrap();
    assert_eq!(rig.peer.opens, 3);
    // With one, it looks at once.
    rig.peer.publish(3, busy(3));
    rig.peer.announce(3);
    rig.settle().unwrap();
    assert_eq!(rig.session.system().unwrap().generation, 3);
    assert_eq!(rig.session.next_wake(), None);
}

#[test]
fn negotiation_waits_for_an_earlier_provider() {
    let mut rig = Rig::new(PROVIDER, |peer| peer.refusals = vec![11, 11]);
    rig.settle().unwrap();
    assert!(!rig.session.ready());
    assert_eq!(rig.session.next_wake(), Some(START + 50));
    rig.at(START + 50).unwrap();
    rig.at(START + 100).unwrap();
    assert!(rig.session.ready());
    assert_eq!(rig.peer.submitted.len(), 3);
    assert!(
        rig.peer
            .submitted
            .iter()
            .all(|c| *c == rig.peer.submitted[0])
    );
}

#[test]
fn small_reads_and_writes_carry_the_same_records() {
    let mut rig = Rig::new(PROVIDER, |peer| peer.iounit = 24);
    rig.settle().unwrap();
    rig.peer.demand(1, 1);
    rig.settle().unwrap();
    rig.publish(1, busy(9)).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::Accepted));
    let mut rig = Rig::new(Profile::Reader, |peer| peer.iounit = 24);
    rig.peer.publish(1, busy(9));
    rig.settle().unwrap();
    rig.peer.announce(1);
    rig.settle().unwrap();
    assert_eq!(rig.session.system().unwrap().state, busy(9));
}

#[test]
fn a_broken_or_unsupported_owner_ends_the_session() {
    let start = |profile, change: fn(&mut Peer)| Rig::new(profile, change).settle();
    let api = |peer: &mut Peer| peer.api = peer.api.replace("reader", "provider");
    assert_eq!(start(Profile::Reader, api), Err(Error::Protocol));
    let long = |peer: &mut Peer| peer.api = "x".repeat(2000);
    assert_eq!(start(Profile::Reader, long), Err(Error::Protocol));
    let other = |peer: &mut Peer| peer.answer.1 = [1, 0, 1, 0, 1, 0, 0, 0];
    assert_eq!(start(Profile::Reader, other), Err(Error::Protocol));
    let refused = |peer: &mut Peer| peer.answer = (17, [1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(start(PROVIDER, refused), Err(Error::Refused));
    let denied = |peer: &mut Peer| peer.refusals = vec![13];
    assert_eq!(start(PROVIDER, denied), Err(Error::Remote(13)));
    let short = |peer: &mut Peer| peer.ack_count = 8;
    assert_eq!(start(PROVIDER, short), Err(Error::Protocol));
    let narrow = |peer: &mut Peer| peer.iounit = 8;
    assert_eq!(start(PROVIDER, narrow), Err(Error::Protocol));

    let fault = |profile, change: fn(&mut Peer)| {
        let mut rig = ready(profile);
        rig.peer.publish(2, busy(1));
        if profile == Profile::Reader {
            rig.peer.announce(2);
        } else {
            rig.peer.demand(2, 1);
        }
        rig.settle().unwrap();
        change(&mut rig.peer);
        let error = rig.settle().unwrap_err();
        // Nothing learned earlier outlives the connection.
        assert_eq!(rig.session.error(), Some(&error));
        assert_eq!(rig.session.system(), None);
        assert_eq!(rig.session.demand(), None);
        assert_eq!(rig.session.next_wake(), None);
        assert!(rig.session.fd().is_none());
        assert_eq!(rig.session.dispatch(rig.now, 1), Err(error.clone()));
        error
    };
    // A gap in the sequence.
    let gap = |peer: &mut Peer| {
        peer.sequence += 1;
        peer.demand(3, 0);
    };
    assert_eq!(fault(PROVIDER, gap), Error::Protocol);
    // Another connection's epoch.
    let epoch = |peer: &mut Peer| {
        let mut event = record(32, 4, &words(&[3, 0]));
        event[8] = 8;
        peer.journal.extend(event);
        peer.wake();
    };
    assert_eq!(fault(PROVIDER, epoch), Error::Protocol);
    assert_eq!(fault(PROVIDER, |peer| peer.demand(2, 0)), Error::Protocol);
    assert_eq!(fault(PROVIDER, |peer| peer.announce(3)), Error::Protocol);
    assert_eq!(fault(Profile::Reader, |p| p.demand(3, 1)), Error::Protocol);
    assert_eq!(fault(Profile::Reader, |p| p.announce(2)), Error::Protocol);
    // An object older than the announcement that prompted the read.
    assert_eq!(fault(Profile::Reader, |p| p.announce(3)), Error::Protocol);
    // A receipt nobody asked for.
    let receipt = |peer: &mut Peer| peer.event(18, &words(&[2, 257]));
    assert_eq!(fault(PROVIDER, receipt), Error::Protocol);
    let lost = |peer: &mut Peer| {
        peer.socket.shutdown(std::net::Shutdown::Both).unwrap();
    };
    assert!(matches!(fault(Profile::Reader, lost), Error::Wire(_)));
}

#[test]
fn a_battery_provider_publishes_only_its_own_service() {
    const BATTERY: Profile = Profile::Provider(Service::Battery);
    // Session assigned another service.
    assert_eq!(Rig::new(BATTERY, |_| {}).settle(), Err(Error::Protocol));

    let mut rig = Rig::new(BATTERY, |peer| peer.answer.1 = [2, 0, 1, 0, 2, 0, 0, 0]);
    rig.settle().unwrap();
    rig.peer.demand(1, 1);
    rig.settle().unwrap();
    assert_eq!(rig.publish(1, busy(1)), Err(Error::Invalid));
    let mut publish = |state| rig.session.publish_battery(1, state, START);
    let empty = State::Available(BatteryFacts::default());
    assert_eq!(publish(empty), Err(Error::Invalid));
    publish(charge(805)).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::Accepted));
    assert_eq!(
        rig.peer.submitted[1],
        encode_battery_snapshot(7, 2, 1, charge(805)).unwrap()
    );

    let mut rig = ready(PROVIDER);
    rig.peer.demand(1, 1);
    rig.settle().unwrap();
    let refused = rig.session.publish_battery(1, charge(1), START);
    assert_eq!(refused, Err(Error::Invalid));
}

#[test]
fn a_reader_follows_two_services_separately() {
    let mut rig = Rig::new(Profile::Reader, |peer| {
        peer.answer.1 = [2, 0, 2, 0, 0, 0, 0, 0];
    });
    rig.settle().unwrap();
    let battery = |generation, state| Some(Battery { generation, state });
    rig.peer.publish(1, busy(1));
    rig.peer.announce(1);
    rig.peer.publish_battery(1, charge(800));
    rig.settle().unwrap();
    assert_eq!(rig.session.system().unwrap().state, busy(1));
    assert_eq!(rig.session.battery(), battery(1, charge(800)));

    // One service's lock retry delays nothing else.
    rig.peer.system = Err(11);
    rig.peer.announce(2);
    rig.settle().unwrap();
    assert_eq!(rig.session.system(), None);
    rig.peer.publish_battery(2, charge(801));
    rig.settle().unwrap();
    assert_eq!(rig.session.battery(), battery(2, charge(801)));
    assert_eq!(rig.session.next_wake(), Some(START + 10_000));
    rig.peer.publish(2, busy(2));
    rig.at(START + 10_000).unwrap();
    assert_eq!(rig.session.system().unwrap().state, busy(2));
    assert_eq!(rig.session.next_wake(), None);
    // Each service counts its own generations.
    rig.peer.publish_battery(2, charge(802));
    assert_eq!(rig.settle(), Err(Error::Protocol));
    assert_eq!(rig.session.battery(), None);
}

#[test]
fn network_facts_go_from_a_provider_to_a_reader() {
    const NETWORK: Profile = Profile::Provider(Service::Network);
    let state = State::Available(NetworkFacts {
        connection: Connection::Wired,
        received_bytes_per_second: Some(2048),
        sent_bytes_per_second: None,
    });
    let mut rig = Rig::new(NETWORK, |peer| peer.answer.1 = [4, 0, 1, 0, 4, 0, 0, 0]);
    rig.settle().unwrap();
    rig.peer.demand(1, 1);
    rig.settle().unwrap();
    assert_eq!(rig.publish(1, busy(1)), Err(Error::Invalid));
    rig.session.publish_network(1, state, START).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::Accepted));
    assert_eq!(
        rig.peer.submitted[1],
        encode_network_snapshot(7, 2, 1, state).unwrap()
    );
    assert_eq!(rig.session.publish_at(), Some(START + 1001));

    let mut rig = Rig::new(Profile::Reader, |peer| {
        peer.answer.1 = [4, 0, 2, 0, 0, 0, 0, 0];
    });
    rig.settle().unwrap();
    rig.peer.publish_network(1, state);
    rig.settle().unwrap();
    let network = |generation, state| Some(Network { generation, state });
    assert_eq!(rig.session.network(), network(1, state));
    rig.peer.publish_network(2, State::Waiting);
    rig.settle().unwrap();
    assert_eq!(rig.session.network(), network(2, State::Waiting));
    // A lock hides it.
    rig.peer.network = Err(11);
    rig.peer.event(19, &words(&[5, 3, 393]));
    rig.settle().unwrap();
    assert_eq!(rig.session.network(), None);
}

#[test]
fn an_announcement_while_a_lock_refuses_the_read_is_not_delayed() {
    let mut rig = ready(Profile::Reader);
    rig.peer.announce(1);
    // The session has asked to open the object, and the answer is a refusal.
    while rig.peer.opens == 0 {
        rig.session.dispatch(rig.now, 65536).unwrap();
        rig.peer.serve();
    }
    // The unlock is announced before the refusal arrives.
    rig.peer.publish(2, busy(2));
    rig.peer.announce(2);
    rig.settle().unwrap();
    assert_eq!(rig.session.system().unwrap().state, busy(2));
}

#[test]
fn silence_from_the_owner_is_bounded() {
    let mut rig = Rig::new(PROVIDER, |peer| peer.refusals = vec![11; 9]);
    rig.settle().unwrap();
    rig.at(DEADLINE - 1).unwrap();
    assert_eq!(rig.at(DEADLINE), Err(Error::Deadline));

    let mut rig = ready(Profile::Reader);
    rig.peer.publish(1, busy(1));
    rig.peer.stall = true;
    rig.peer.announce(1);
    rig.settle().unwrap();
    assert_eq!(rig.session.next_wake(), Some(START + 3000));
    assert_eq!(
        rig.session.dispatch(START - 1, 1),
        Err(Error::ClockRegression)
    );
    rig.at(START + 2999).unwrap();
    assert_eq!(rig.at(START + 3000), Err(Error::Deadline));

    // A quiet owner is not a silent one: nothing is owed.
    let mut rig = ready(Profile::Reader);
    rig.at(START + 86_400_000).unwrap();
    rig.session.close();
    assert_eq!(rig.session.error(), Some(&Error::Closed));
}

fn sound(level: u16) -> State<VolumeFacts> {
    State::Available(VolumeFacts {
        output: Endpoint {
            default: Some(5),
            level_permille: Some(level),
            can_set_level: true,
            devices: vec![Device {
                id: 5,
                name: "Speakers".into(),
            }],
            ..Endpoint::default()
        },
        ..VolumeFacts::default()
    })
}

const SET: Action = Action {
    direction: Direction::Output,
    device: 5,
    change: Change::Level(375),
};

/// The body of a `Perform` for [`SET`]. An action record has the same one.
fn perform(id: u64) -> Vec<u8> {
    encode_volume_action(7, 1, id, SET).unwrap()[32..].to_vec()
}

#[test]
fn a_volume_provider_performs_each_action_once() {
    const VOLUME: Profile = Profile::Provider(Service::Volume);
    let mut rig = Rig::new(VOLUME, |peer| peer.answer.1 = [3, 0, 1, 0, 3, 0, 0, 0]);
    rig.settle().unwrap();
    rig.peer.demand(1, 1);
    rig.settle().unwrap();
    rig.session.publish_volume(1, &sound(400), START).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.outcome(), Some(Outcome::Accepted));
    // A slider can follow: the interval is a tenth of the others.
    assert_eq!(rig.session.publish_at(), Some(START + 101));
    assert_eq!(rig.session.perform(), None);

    rig.peer.event(33, &perform(1));
    rig.settle().unwrap();
    assert_eq!(rig.session.perform(), Some(Perform { id: 1, action: SET }));
    let mut answer = |id, outcome| rig.session.answer(id, outcome, START);
    assert_eq!(answer(2, ActionOutcome::Done), Err(Error::Stale));
    assert_eq!(answer(1, ActionOutcome::Unknown), Err(Error::Invalid));
    // An answer waits for no interval, and there is only one.
    answer(1, ActionOutcome::Done).unwrap();
    assert_eq!(answer(1, ActionOutcome::Done), Err(Error::Stale));
    rig.settle().unwrap();
    assert_eq!(rig.session.perform(), None);
    assert_eq!(
        rig.peer.submitted.last().unwrap()[..],
        encode_action_outcome(7, 3, 1, ActionOutcome::Done).unwrap()
    );

    // Session gave up on the second action before the answer arrived.
    rig.peer.event(33, &perform(2));
    rig.settle().unwrap();
    rig.peer.refusals = vec![116];
    rig.session.answer(2, ActionOutcome::Failed, START).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.perform(), None);
    // The demand and the last snapshot are untouched by either.
    assert!(rig.session.demand().unwrap().active);
    assert_eq!(rig.session.outcome(), Some(Outcome::Accepted));
}

#[test]
fn a_reader_acts_once_and_learns_the_result() {
    let mut rig = Rig::new(Profile::Reader, |peer| {
        peer.answer.1 = [3, 0, 2, 0, 0, 0, 0, 0];
    });
    rig.settle().unwrap();
    rig.peer.publish_volume(1, 2, &sound(400));
    rig.settle().unwrap();
    let volume = rig.session.volume().unwrap().clone();
    assert_eq!((volume.target_generation, volume.state), (2, sound(400)));
    assert_eq!(rig.session.action_status(), None);

    rig.session.act(2, SET, START).unwrap();
    rig.settle().unwrap();
    assert_eq!(rig.session.action_status(), Some(ActionStatus::Pending));
    assert_eq!(
        rig.peer.submitted[1],
        encode_volume_action(7, 2, 2, SET).unwrap()
    );
    assert_eq!(rig.session.act(2, SET, START), Err(Error::Busy));
    assert_eq!(rig.peer.submitted.len(), 2);
    // The result changes no value. Only an object does.
    rig.peer.event(20, &words(&[2, 1]));
    rig.settle().unwrap();
    let done = ActionStatus::Ended(ActionOutcome::Done);
    assert_eq!(rig.session.action_status(), Some(done));
    assert_eq!(rig.session.volume().unwrap().state, sound(400));

    for (errno, status) in [
        (11, ActionStatus::Busy),
        (116, ActionStatus::Stale),
        (13, ActionStatus::NotAllowed),
        (22, ActionStatus::NotAllowed),
    ] {
        rig.peer.refusals = vec![errno];
        let sent = rig.peer.submitted.len();
        rig.session.act(2, SET, START).unwrap();
        rig.settle().unwrap();
        rig.at(START + 60_000).unwrap();
        assert_eq!(rig.session.action_status(), Some(status));
        assert_eq!(rig.peer.submitted.len(), sent + 1, "sent again");
        rig = {
            let mut next = Rig::new(Profile::Reader, |peer| {
                peer.answer.1 = [3, 0, 2, 0, 0, 0, 0, 0];
            });
            next.settle().unwrap();
            next
        };
    }

    // A result for an action that was never sent.
    rig.peer.event(20, &words(&[2, 1]));
    assert_eq!(rig.settle(), Err(Error::Protocol));
}

#[test]
fn actions_need_revision_3_and_a_reader() {
    let mut rig = ready(Profile::Reader);
    assert_eq!(rig.session.act(1, SET, START), Err(Error::Invalid));
    let mut rig = ready(PROVIDER);
    assert_eq!(rig.session.act(1, SET, START), Err(Error::Invalid));
    // No provider of revision 1 may be asked to act.
    rig.peer.event(33, &perform(1));
    assert_eq!(rig.settle(), Err(Error::Protocol));
}

#[test]
fn a_menu_acts_and_waits_for_the_person() {
    let mut rig = Rig::new(Profile::Reader, |peer| {
        peer.answer.1 = [5, 0, 2, 0, 0, 0, 0, 0];
    });
    rig.settle().unwrap();
    assert_eq!(rig.session.session_choices(), None);
    rig.peer.publish_choices(Service::Session, 1, true, true);
    rig.peer.publish_choices(Service::Power, 1, true, false);
    rig.settle().unwrap();
    let choices = rig.session.session_choices().unwrap();
    assert_eq!((choices.generation, choices.target_generation), (1, 21));
    let facts = SessionFacts {
        can_lock: true,
        can_log_out: true,
    };
    assert_eq!(choices.state, State::Available(facts));
    let log_out = SessionAction::LogOut;
    let restart = PowerAction::Restart;
    assert_eq!(
        rig.session.act_session(0, log_out, START),
        Err(Error::Invalid)
    );
    rig.session.act_session(21, log_out, START).unwrap();
    rig.settle().unwrap();
    assert_eq!(
        rig.peer.submitted[1],
        encode_session_action(7, 2, 21, log_out).unwrap()
    );
    // The person takes most of the thirty seconds, then cancels.
    let later = START + 29_000;
    rig.at(later).unwrap();
    assert_eq!(rig.session.action_status(), Some(ActionStatus::Pending));
    assert_eq!(rig.session.act_power(21, restart, later), Err(Error::Busy));
    rig.peer.event(20, &words(&[2, 2]));
    rig.settle().unwrap();
    let ended = ActionStatus::Ended(ActionOutcome::Refused);
    assert_eq!(rig.session.action_status(), Some(ended));

    let choices = rig.session.power_choices().unwrap();
    let facts = PowerFacts {
        can_restart: true,
        can_shut_down: false,
    };
    assert_eq!(choices.state, State::Available(facts));
    rig.session.act_power(21, restart, later).unwrap();
    rig.settle().unwrap();
    assert_eq!(
        rig.peer.submitted[2],
        encode_power_action(7, 3, 21, restart).unwrap()
    );

    // An owner of revision 4 has neither service.
    let mut rig = Rig::new(Profile::Reader, |peer| {
        peer.answer.1 = [4, 0, 2, 0, 0, 0, 0, 0];
    });
    rig.settle().unwrap();
    let lock = SessionAction::Lock;
    assert_eq!(rig.session.act_session(1, lock, START), Err(Error::Invalid));
    assert_eq!(
        rig.session.act_power(1, restart, START),
        Err(Error::Invalid)
    );
}

#[test]
fn a_power_provider_performs_only_power_actions() {
    const POWER: Profile = Profile::Provider(Service::Power);
    let state = State::Available(PowerFacts {
        can_restart: false,
        can_shut_down: true,
    });
    let mut rig = Rig::new(POWER, |peer| peer.answer.1 = [5, 0, 1, 0, 6, 0, 0, 0]);
    rig.settle().unwrap();
    rig.peer.demand(1, 1);
    rig.settle().unwrap();
    assert_eq!(rig.publish(1, busy(1)), Err(Error::Invalid));
    rig.session.publish_power(1, state, START).unwrap();
    rig.settle().unwrap();
    assert_eq!(
        rig.peer.submitted[1],
        encode_power_snapshot(7, 2, 1, state).unwrap()
    );
    assert_eq!(rig.session.publish_at(), Some(START + 1001));
    assert_eq!(rig.session.perform_power(), None);
    rig.peer.event(34, &words(&[1, 2]));
    rig.settle().unwrap();
    let action = PowerAction::ShutDown;
    assert_eq!(rig.session.perform(), None);
    assert_eq!(
        rig.session.perform_power(),
        Some(PerformPower { id: 1, action })
    );
    let done = ActionOutcome::Done;
    assert_eq!(rig.session.answer(2, done, START), Err(Error::Stale));
    rig.session.answer(1, done, START).unwrap();
    assert_eq!(rig.session.perform_power(), None);
    rig.settle().unwrap();
    assert_eq!(rig.peer.submitted.len(), 3);
    rig.peer.event(33, &perform(2));
    assert_eq!(rig.settle(), Err(Error::Protocol));
}

#[test]
fn a_reader_follows_the_theme_and_its_settings() {
    const MOST: usize = MAX_CONTENTS_BYTES;
    fn check(found: Option<Object<Contents<'_>>>, generation: u64, version: u8, size: usize) {
        let bytes = vec![version; size];
        let contents = Contents {
            version: version.into(),
            bytes: &bytes,
        };
        let state = State::Available(contents);
        // Not `assert_eq`, which would print every byte.
        assert!(found == Some(Object { generation, state }), "{generation}");
    }
    let mut rig = Rig::new(Profile::Reader, |peer| {
        peer.answer.1 = [6, 0, 2, 0, 0, 0, 0, 0];
    });
    rig.settle().unwrap();
    assert!(rig.session.theme().is_none());
    rig.peer.publish_contents(Service::Theme, 1, 1, MOST);
    rig.settle().unwrap();
    check(rig.session.theme(), 1, 1, MOST);
    assert_eq!(rig.peer.opens, 1);
    rig.peer.publish_contents(Service::Settings, 1, 1, 0);
    rig.settle().unwrap();
    check(rig.session.settings(), 1, 1, 0);
    check(rig.session.theme(), 1, 1, MOST);

    // The last version stays while a slow owner sends the next one. Each reply
    // may take almost three seconds.
    rig.peer.stall = true;
    rig.peer.publish_contents(Service::Theme, 2, 2, MOST);
    rig.settle().unwrap();
    rig.at(START + 2900).unwrap();
    rig.peer.resume();
    rig.peer.stall = true;
    rig.settle().unwrap();
    rig.at(START + 5800).unwrap();
    check(rig.session.theme(), 1, 1, MOST);
    rig.peer.resume();
    rig.settle().unwrap();
    check(rig.session.theme(), 2, 2, MOST);

    // A lock can delay a version, but does not take the last one away.
    rig.peer.theme = Err(11);
    rig.peer.event(19, &words(&[8, 3, 593]));
    rig.settle().unwrap();
    check(rig.session.theme(), 2, 2, MOST);
    rig.peer.publish_contents(Service::Theme, 4, 3, 5);
    rig.settle().unwrap();
    check(rig.session.theme(), 4, 3, 5);

    // One byte past the limit ends the session.
    rig.peer.publish_contents(Service::Theme, 5, 4, MOST + 1);
    assert_eq!(rig.settle(), Err(Error::Protocol));
    assert!(rig.session.settings().is_none());
}
