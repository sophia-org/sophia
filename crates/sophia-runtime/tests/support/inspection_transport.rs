//! A parent process binds one test admission to the two inherited sockets.
//! The child never gets access to the desktop listener or an image channel.
use super::super::export::{Handle, InspectionExport, Node};
use crate::local_transport::{self, Pool, Switch, TransportOwner};
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use sophia_9p::{
    Access, AttachContext, Attachment, DirEntry, Entry, Errno, Export, Limits, NodeKind, OpenFlags,
    ReadOutcome, WalkName, unix::Server,
};
use sophia_ring_transport::{
    Local,
    local::{Binding, Packet},
};
use std::os::fd::AsFd;
use std::{
    io,
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[path = "inspection_transport_faults.rs"]
mod faults;

struct Trial {
    role: InspectionExport,
    switch: Option<Switch>,
    live: bool,
    refuse: bool,
    revoke: bool,
    probe: faults::Probe,
}
impl TransportOwner for Trial {
    fn authorized_switch(&mut self) -> io::Result<Option<&mut Switch>> {
        if !self.live || !self.role.authorized() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(self.switch.as_mut())
    }
}
impl Export for Trial {
    type Node = Option<Node>;
    type Handle = Option<Handle>;
    fn attach(&mut self, c: &AttachContext<'_>) -> Result<Attachment<Self::Node>, Errno> {
        let a = self.role.attach(c)?;
        Ok(Attachment {
            root: Some(a.root),
            epoch: a.epoch,
        })
    }
    fn check(&mut self, a: &Access<'_, Self::Node>) -> Result<(), Errno> {
        if !self.live {
            return Err(Errno::ESTALE);
        }
        self.role.check(&Access {
            connection: a.connection,
            epoch: a.epoch,
            node: a.node.as_ref().unwrap_or(&Node::Root),
            operation: a.operation,
        })
    }
    fn guard_read_delivery(&self, _: &Self::Node) -> bool {
        true
    }
    fn lookup(&mut self, d: &Self::Node, n: WalkName<'_>) -> Result<Self::Node, Errno> {
        if *d == Some(Node::Root)
            && matches!(n, WalkName::Child(sophia_ring_transport::local::NAME))
            && self.switch.as_ref().is_some_and(Switch::discoverable)
        {
            return Ok(None);
        }
        self.role
            .lookup(d.as_ref().ok_or(Errno::ENOTDIR)?, n)
            .map(Some)
    }
    fn describe(&self, n: &Self::Node, h: Option<&Self::Handle>) -> Entry {
        if let Some(n) = n {
            return self.role.describe(n, h.and_then(Option::as_ref));
        }
        Entry {
            kind: NodeKind::File,
            qid_path: u64::MAX,
            qid_version: 0,
            permissions: 0o400,
            size: 72,
        }
    }
    fn open(&mut self, n: &Self::Node, f: OpenFlags) -> Result<Self::Handle, Errno> {
        if let Some(n) = n {
            return self.role.open(n, f).map(Some);
        }
        self.switch.as_mut().ok_or(Errno::ESTALE)?.open()?;
        Ok(None)
    }
    fn read(
        &mut self,
        n: &Self::Node,
        h: &mut Self::Handle,
        o: u64,
        c: u32,
    ) -> Result<ReadOutcome, Errno> {
        if let Some(n) = n {
            if self.probe.pressure && *n == Node::Snapshot && matches!(o, 41 | 42) {
                assert!(self.switch.as_ref().is_some_and(Switch::active));
                self.probe.reads += 1;
                return Ok(ReadOutcome::Ready(vec![o as u8; c as usize]));
            }
            let reply = self.role.read(n, h.as_mut().ok_or(Errno::ESTALE)?, o, c)?;
            if self.revoke
                && *n == Node::Snapshot
                && self.switch.as_ref().is_some_and(Switch::active)
            {
                // End this single-threaded test grant between producing
                // the bytes and the guarded delivery attempt.
                self.live = false;
            }
            return Ok(reply);
        }
        if self.refuse {
            return Err(Errno::EAGAIN);
        }
        let reply = self.switch.as_mut().ok_or(Errno::ESTALE)?.read(o, c)?;
        if self.probe.intercept
            && o == 0
            && let ReadOutcome::Ready(bytes) = &reply
        {
            self.probe.binding = Some(Binding::parse(bytes).unwrap());
        }
        Ok(reply)
    }
    fn write(
        &mut self,
        _: &Self::Node,
        _: &mut Self::Handle,
        _: u64,
        _: &[u8],
    ) -> Result<u32, Errno> {
        Err(Errno::EACCES)
    }
    fn readdir(
        &mut self,
        n: &Self::Node,
        h: &mut Self::Handle,
        o: u64,
        c: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        self.role.readdir(
            n.as_ref().ok_or(Errno::ENOTDIR)?,
            h.as_mut().ok_or(Errno::ESTALE)?,
            o,
            c,
        )
    }
    fn release(&mut self, n: Self::Node, h: Option<Self::Handle>) {
        if let Some(n) = n {
            self.role.release(n, h.flatten());
        } else if h.is_some() && self.switch.as_mut().is_some_and(Switch::release) {
            self.switch = None;
        }
    }
    fn dispatch_paused(&self) -> bool {
        self.switch.as_ref().is_some_and(Switch::paused)
    }
}

fn channel() -> (OwnedFd, OwnedFd) {
    socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap()
}

struct Attempt {
    server: Server<Trial>,
    id: sophia_9p::ConnectionId,
    side: OwnedFd,
    peer: UnixStream,
}
impl Attempt {
    fn new(pool: &Pool) -> Self {
        let (stream, peer) = UnixStream::pair().unwrap();
        let (a, b) = channel();
        let switch = pool.prebind(&stream, a, 42).unwrap().unwrap();
        assert!(pool.prebind(&stream, channel().0, 43).unwrap().is_none());
        let (shared, _publisher, _wake) = super::setup();
        let role = super::export(shared, &stream);
        let mut server = Server::new(
            Trial {
                role,
                switch: Some(switch),
                live: true,
                refuse: false,
                revoke: false,
                probe: Default::default(),
            },
            Limits::default(),
        )
        .unwrap();
        let id = server.adopt(stream).map_err(|e| e.error).unwrap();
        Self {
            server,
            id,
            side: b,
            peer,
        }
    }
    fn prepare(&mut self) -> Binding {
        let s = self.server.export_mut().switch.as_mut().unwrap();
        s.open().unwrap();
        let ReadOutcome::Ready(bytes) = s.read(0, 72).unwrap() else {
            panic!()
        };
        Binding::parse(&bytes).unwrap()
    }
    fn visit(&mut self) -> io::Result<()> {
        local_transport::progress(&mut self.server, self.id)
    }
    fn call(&mut self, request: &[u8]) -> Vec<u8> {
        use std::io::Write;
        self.peer
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        self.peer.write_all(request).unwrap();
        self.server.turn(Some(Duration::ZERO)).unwrap();
        self.visit().unwrap();
        let reply = super::wire::receive(&mut self.peer).unwrap();
        assert_eq!(&reply[5..7], &request[5..7]);
        reply
    }
    fn ready(&mut self) -> sophia_ring_transport::Endpoint {
        use super::wire::*;
        assert_eq!(self.call(&version())[4], 101);
        assert_eq!(self.call(&attach())[4], 105);
        assert_eq!(self.call(&walk(2, 1, b"transport-ring-v1"))[4], 111);
        assert_eq!(self.call(&open(3, 1, 0))[4], 13);
        let binding = Binding::parse(body(&self.call(&read(4, 1, 0, 72)))).unwrap();
        let (local, file) = Local::create().unwrap();
        binding
            .send(self.side.as_fd(), Packet::Offer, &file)
            .unwrap();
        self.visit().unwrap();
        let peer = binding
            .receive(self.side.as_fd(), Packet::Ready, &file)
            .unwrap();
        local.connect(&peer).unwrap()
    }
}

#[test]
fn mapped_inspection_wakes_for_requests_on_either_side_of_arming() {
    use super::wire::*;
    use rustix::event::{Timespec, poll};
    use std::io::{Read, Write};
    let pool = Pool::default();
    for queued_first in [true, false] {
        let mut trial = Attempt::new(&pool);
        let endpoint = trial.ready();
        assert_eq!(body(&trial.call(&read(5, 1, 1, 1))), b"R");
        let mut peer =
            sophia_ring_transport::RingStream::local(endpoint, trial.peer.try_clone().unwrap())
                .unwrap();
        peer.write_all(&clunk(6, 1)).unwrap();
        trial.server.turn(Some(Duration::ZERO)).unwrap();
        trial.visit().unwrap();
        assert!(trial.server.export().switch.as_ref().unwrap().active());
        let mut ack = [0; 7];
        peer.read_exact(&mut ack).unwrap();
        assert_eq!(&ack[4..], &[121, 6, 0]);

        let request = walk(7, 2, b"snapshot");
        if queued_first {
            peer.write_all(&request).unwrap();
        }
        let mut fds = trial.server.poll_fds();
        if !queued_first {
            assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);
            peer.write_all(&request).unwrap();
        }
        // The cursor recheck or the bell must wake the owner without its idle tick.
        assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 1);
        trial.server.visit_ring(trial.id).unwrap();
        let mut reply = [0; 7 + 2 + 13];
        peer.read_exact(&mut reply).unwrap();
        assert_eq!(&reply[4..9], &[111, 7, 0, 1, 0]);
        assert_eq!(
            poll(&mut trial.server.poll_fds(), Some(&Timespec::default())).unwrap(),
            0
        );
    }
    assert_eq!(pool.reservations(), 0);
}

#[test]
fn a_truncated_confirmation_a_foreign_clunk_and_a_regular_request_never_activate() {
    use super::wire::*;
    use std::io::Write;
    let pool = Pool::default();
    for first in [clunk(6, 1)[..3].to_vec(), clunk(6, 0), walk(6, 2, b"api")] {
        let mut trial = Attempt::new(&pool);
        let endpoint = trial.ready();
        assert_eq!(body(&trial.call(&read(5, 1, 1, 1))), b"R");
        let mut mapped =
            sophia_ring_transport::RingStream::local(endpoint, trial.peer.try_clone().unwrap())
                .unwrap();
        mapped.write_all(&first).unwrap();
        trial.server.turn(Some(Duration::ZERO)).unwrap();
        if first.len() == 3 {
            assert_eq!(trial.server.connection_count(), 1);
            trial.peer.shutdown(std::net::Shutdown::Both).unwrap();
            trial.server.turn(Some(Duration::ZERO)).unwrap();
        }
        assert_eq!(trial.server.connection_count(), 0);
        assert!(!trial.server.export().switch.as_ref().unwrap().active());
    }
    assert_eq!(pool.reservations(), 0);
}

#[test]
fn loss_of_the_dedicated_channel_is_terminal_after_prepare() {
    let pool = Pool::default();
    for sent in [false, true] {
        let mut trial = Attempt::new(&pool);
        let binding = trial.prepare();
        let (_map, file) = Local::create().unwrap();
        if sent {
            binding
                .send(trial.side.as_fd(), Packet::Offer, &file)
                .unwrap();
        }
        rustix::net::shutdown(&trial.side, rustix::net::Shutdown::Both).unwrap();
        assert!(trial.visit().is_err());
    }
    assert_eq!(pool.reservations(), 0);
}

#[test]
fn only_the_current_binding_can_admit_a_fresh_descriptor() {
    let pool = Pool::default();
    let (_map, file) = Local::create().unwrap();
    let mut original = Attempt::new(&pool);
    let binding = original.prepare();
    binding
        .send(original.side.as_fd(), Packet::Offer, &file)
        .unwrap();
    original.visit().unwrap();
    binding
        .receive(original.side.as_fd(), Packet::Ready, &file)
        .unwrap();
    for mutation in [8, 16, 24, 32, 40, 71] {
        let (_map, other) = Local::create().unwrap();
        let mut next = Attempt::new(&pool);
        let mut bytes = *next.prepare().prepare();
        bytes[mutation] ^= 128;
        Binding::parse(&bytes)
            .unwrap()
            .send(next.side.as_fd(), Packet::Offer, &other)
            .unwrap();
        assert!(next.visit().is_err());
    }
    let mut next = Attempt::new(&pool);
    next.prepare()
        .send(next.side.as_fd(), Packet::Offer, &file)
        .unwrap();
    assert!(next.visit().is_err(), "descriptor already mapped");
    drop(next);
    let mut replay = Attempt::new(&pool);
    let (_map, other) = Local::create().unwrap();
    replay.prepare();
    binding
        .send(replay.side.as_fd(), Packet::Offer, &other)
        .unwrap();
    assert!(replay.visit().is_err());
    drop(replay);
    drop(original);
    assert_eq!(pool.reservations(), 0);
}

#[test]
fn simultaneous_connections_of_one_peer_cannot_exchange_offers() {
    let pool = Pool::default();
    let mut a = Attempt::new(&pool);
    let mut b = Attempt::new(&pool);
    let first = a.prepare();
    let second = b.prepare();
    let (_first_map, first_file) = Local::create().unwrap();
    let (_second_map, second_file) = Local::create().unwrap();
    first
        .send(b.side.as_fd(), Packet::Offer, &first_file)
        .unwrap();
    second
        .send(a.side.as_fd(), Packet::Offer, &second_file)
        .unwrap();
    assert!(a.visit().is_err());
    assert!(b.visit().is_err());
    let mut fds = [&a.side, &b.side]
        .map(|side| rustix::event::PollFd::new(side, rustix::event::PollFlags::IN));
    assert_eq!(
        rustix::event::poll(&mut fds, Some(&Default::default())).unwrap(),
        0
    );
    drop((a, b));
    assert_eq!(pool.reservations(), 0);
}

#[test]
fn a_queued_offer_precludes_fallback_and_a_revoked_offer_cannot_get_ready() {
    let pool = Pool::default();
    let (_map, file) = Local::create().unwrap();
    for revoke in [false, true] {
        let mut trial = Attempt::new(&pool);
        trial
            .prepare()
            .send(trial.side.as_fd(), Packet::Offer, &file)
            .unwrap();
        if revoke {
            trial.server.export_mut().live = false;
        } else {
            assert!(!trial.server.export_mut().switch.as_mut().unwrap().release());
        }
        assert!(trial.visit().is_err());
        let mut p = [rustix::event::PollFd::new(
            &trial.side,
            rustix::event::PollFlags::IN,
        )];
        assert_eq!(
            rustix::event::poll(&mut p, Some(&Default::default())).unwrap(),
            0
        );
    }
    assert_eq!(pool.reservations(), 0);
}
#[test]
fn absolute_expiry_retires_unused_channels_and_fails_started_transfers() {
    let pool = Pool::default();
    let mut idle = Attempt::new(&pool);
    let mut active = Attempt::new(&pool);
    let end = active
        .server
        .export()
        .switch
        .as_ref()
        .unwrap()
        .deadline()
        .unwrap();
    active.prepare();
    std::thread::sleep(end.saturating_duration_since(Instant::now()));
    idle.visit().unwrap();
    assert!(!idle.server.export().switch.as_ref().unwrap().discoverable());
    assert_eq!(pool.reservations(), 1);
    assert_eq!(active.visit().unwrap_err().kind(), io::ErrorKind::TimedOut);
    drop(active);
    assert_eq!(pool.reservations(), 0);
}
#[test]
fn exhaustion_is_local_and_charges_follow_the_last_owner() {
    let pool = Pool::default();
    let mut holds = Vec::new();
    for grant in 1..=4 {
        for attempt in 0..9 {
            let (stream, peer) = UnixStream::pair().unwrap();
            let (side, other) = channel();
            let binding = pool.prebind(&stream, side, grant).unwrap();
            if attempt == 8 {
                assert!(binding.is_none());
            } else {
                holds.push((binding.unwrap(), peer, other));
            }
        }
    }
    assert_eq!(pool.reservations(), 32);
    let (stream, _) = UnixStream::pair().unwrap();
    assert!(pool.prebind(&stream, channel().0, 5).unwrap().is_none());
    holds.pop();
    assert!(pool.prebind(&stream, channel().0, 5).unwrap().is_some());
    drop(holds);
    assert_eq!(pool.reservations(), 0);
}

fn exercise(var: &str, mode: &str, pool: &Pool) {
    let initial = pool.reservations();
    let intercept = faults::CASES.contains(&mode) || mode == "cancel";
    let teardown = matches!(mode, "cancel" | "wait-fail");
    let pressure = matches!(mode, "pressure" | "crash");
    let (shared, publisher, _wake) = super::setup();
    let (stream, peer) = UnixStream::pair().unwrap();
    let (side, other) = channel();
    let tail = shared.view().unwrap().tail;
    let tap = intercept.then(|| rustix::io::dup(&side).unwrap());
    let mut blocked = (pressure || teardown).then(|| faults::Blocked::new(&stream));
    let role = super::export(shared, &stream);
    let mut occupied = Vec::new();
    if mode == "full" {
        for _ in 0..8 {
            let (s, p) = UnixStream::pair().unwrap();
            let (a, b) = channel();
            occupied.push((pool.prebind(&s, a, 1).unwrap().unwrap(), p, b));
        }
    }
    let switch = if mode == "socket" {
        None
    } else {
        pool.prebind(&stream, side, 1).unwrap()
    };
    let mut server = Server::new(
        Trial {
            role,
            switch,
            live: true,
            refuse: mode == "decline",
            revoke: mode == "revoke",
            probe: faults::Probe {
                pressure,
                intercept,
                ..Default::default()
            },
        },
        Limits::default(),
    )
    .unwrap();
    let id = server.adopt(stream).map_err(|e| e.error).unwrap();
    let child = Command::new(std::env::var_os(var).expect("set fixture executable path"))
        .arg(if intercept && !teardown {
            "bad-ready"
        } else if pressure {
            "pressure"
        } else {
            mode
        })
        .arg(tail.to_string())
        .stdin(Stdio::from(OwnedFd::from(peer)))
        .stdout(Stdio::from(other))
        .stderr(
            blocked
                .as_mut()
                .map_or_else(Stdio::inherit, |b| b.child_fd()),
        )
        .spawn()
        .unwrap();
    let mut child = Fixture(child);
    let baseline = teardown.then(|| blocked.as_mut().unwrap().checkpoint(&child, b'B'));
    let stop = Instant::now() + Duration::from_secs(6);
    let mut switched = false;
    let mut injected = false;
    while server.connection_count() != 0 {
        let deadline = server
            .export()
            .switch
            .as_ref()
            .and_then(Switch::deadline)
            .unwrap_or(stop)
            .min(stop);
        let mut fds = server.poll_fds();
        if let Some(fd) = server
            .export()
            .switch
            .as_ref()
            .and_then(Switch::poll_source)
        {
            fds.push(fd);
        }
        let timeout = deadline
            .saturating_duration_since(Instant::now())
            .try_into()
            .unwrap();
        if let Err(err) = rustix::event::poll(&mut fds, Some(&timeout)) {
            if err == rustix::io::Errno::INTR {
                continue;
            }
            panic!("fixture wait failed {err}");
        }
        drop(fds);
        let turn = server.turn(Some(Duration::ZERO));
        if !server.export().live {
            assert_eq!(mode, "revoke");
            assert!(switched);
            break;
        }
        turn.unwrap();
        if let Some(binding) = server.export_mut().probe.binding.take() {
            let stream = server.barrier_socket(id).unwrap().try_clone().unwrap();
            if let Some(before) = baseline {
                blocked.take().unwrap().check_retirement(&child, before, 1);
            }
            faults::intercept(mode, tap.as_ref().unwrap(), binding, stream, &mut child);
            injected = true;
            break;
        }
        if server.connection_count() != 0 {
            local_transport::progress(&mut server, id).unwrap();
            if !switched && server.export().switch.as_ref().is_some_and(Switch::active) {
                switched = true;
                if let Some(before) = baseline {
                    blocked.take().unwrap().check_retirement(&child, before, 2);
                }
                if let Some(b) = blocked.as_mut() {
                    // Resolve the already pending read with Tflush in flight.
                    // flush() retries pending reads without consuming Tflush.
                    b.wait_for_flush();
                    publisher
                        .publish(
                            super::value(),
                            Some(super::InspectionEvent::ConfigurationChanged),
                        )
                        .unwrap();
                    assert!(server.flush().unwrap());
                }
            }
            if server.export().probe.reads >= 2
                && let Some(b) = blocked.take()
            {
                let b = b.fill(&mut server, id, var, pool);
                if mode == "crash" {
                    use std::os::unix::process::ExitStatusExt;
                    child.0.kill().unwrap();
                    assert_eq!(child.0.wait().unwrap().signal(), Some(9));
                } else {
                    b.resume();
                }
            }
        }
        if Instant::now() >= stop {
            panic!("{var} {mode} stalled");
        }
    }
    assert_eq!(!server.export().live, mode == "revoke");
    assert_eq!(injected, intercept);
    assert_eq!(
        server.export().probe.reads,
        match mode {
            "crash" => 2,
            "pressure" => 4,
            _ => 0,
        }
    );
    drop(server);
    drop(occupied);
    if mode != "crash" {
        child.wait(stop);
    }
    assert_eq!(
        switched,
        pressure || matches!(mode, "ring" | "revoke" | "wait-fail")
    );
    assert_eq!(pool.reservations(), initial);
}

struct Fixture(std::process::Child);
impl Fixture {
    fn wait(&mut self, stop: Instant) {
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success(), "peer failed: {status}");
                return;
            }
            assert!(Instant::now() < stop, "peer failed to exit");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn resources(pid: u32) -> (usize, usize) {
    let fds = std::fs::read_dir(format!("/proc/{pid}/fd"))
        .unwrap()
        .count();
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps"))
        .unwrap()
        .lines()
        .filter(|line| line.contains("memfd:sophia-control-ring"))
        .count();
    (fds, maps)
}

#[test]
#[ignore = "run alone with --exact and independent T350_C and T350_RS fixture executables"]
fn sdk_peers() {
    // Only the isolated child counts process-wide resources.
    if std::env::var_os("T350_ISOLATED").is_none() {
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--exact",
                    "inspection::tests::transport::sdk_peers",
                    "--nocapture"
                ])
                .env("T350_ISOLATED", "1")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let baseline = resources(std::process::id());
    let pool = Pool::default();
    let mut cases = 0;
    for var in ["T350_RS", "T350_C"] {
        for mode in [
            "socket", "legacy", "full", "decline", "ring", "revoke", "pressure", "crash",
        ]
        .into_iter()
        .chain(faults::CASES.iter().copied())
        .chain((0..4).flat_map(|_| ["cancel", "wait-fail", "ring"]))
        .chain(["socket"])
        {
            eprintln!("checking {var} {mode}");
            exercise(var, mode, &pool);
            cases += 1;
            assert_eq!(resources(std::process::id()), baseline, "{var} {mode}");
        }
    }
    eprintln!(
        "{cases} cases, baseline restored after each, fds {} mappings {}",
        baseline.0, baseline.1
    );
}
