//! Guest launch and fixture synchronization, separate from image delivery.
use crate::{
    device::{BIND, Key},
    launch,
};
use std::{
    fs,
    io::{Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::Path,
    time::Duration,
};

fn read(group: &str, field: &str) -> String {
    fs::read_to_string(format!("{group}/{field}"))
        .unwrap()
        .trim()
        .to_owned()
}

fn limits(group: &str, tasks: u32, memory: u64) {
    assert_eq!(read(group, "pids.max"), tasks.to_string());
    assert_eq!(read(group, "memory.max"), memory.to_string());
    assert_eq!(read(group, "memory.swap.max"), "0");
}
fn memory_peak(group: &str, limit: u64) -> u64 {
    let peak = read(group, "memory.peak").parse().unwrap();
    assert!((1..=limit).contains(&peak));
    assert_eq!(read(group, "memory.swap.current"), "0");
    for file in ["pids.events", "memory.events"] {
        assert!(read(group, file).lines().all(|s| s.ends_with(" 0")));
    }
    peak
}

pub fn parent_limits() {
    limits("/cg/lab", 64, 512 << 20);
    limits("/cg/lab/owner", 24, 256 << 20);
}

pub fn totals() {
    parent_limits();
    let owner = memory_peak("/cg/lab/owner", 256 << 20);
    let parent = memory_peak("/cg/lab", 512 << 20);
    println!("slot peaks owner={owner} parent={parent} events=0");
}
fn member(group: &str, pid: u32) {
    assert!(
        read(group, "cgroup.procs")
            .lines()
            .any(|s| s == pid.to_string())
    );
}

pub struct Peer {
    child: launch::Running,
    commands: UnixStream,
    group: String,
    key: Key,
}

impl Peer {
    pub fn launch(key: Key, writer: OwnedFd) -> Self {
        let group = format!("/cg/lab/p{}", key.1);
        let (commands, pipe) = UnixStream::pair().unwrap();
        let limit = Some(Duration::from_secs(4));
        commands.set_read_timeout(limit).unwrap();
        commands.set_write_timeout(limit).unwrap();
        let child = launch::start(
            Path::new("/usr/bin/peer"),
            crate::grant(key).scope.target,
            [pipe.into(), writer],
            |wrapper| {
                limits(&group, 6, 32 << 20);
                assert_eq!(read(&group, "pids.current"), "0");
                fs::write(format!("{group}/cgroup.procs"), wrapper.to_string()).unwrap();
                member(&group, wrapper);
                assert_eq!(read(&group, "pids.current"), "1");
            },
            key.1,
        );
        let mut peer = Self {
            child,
            commands,
            group,
            key,
        };
        peer.expect(1);
        let pid = peer.child.pid();
        member(&peer.group, pid);
        peer.send(key, 1, 0, 20, 4);
        peer.expect(1); // Unbound.
        println!(
            "slot launch epoch={} pid={pid} role={:?} gated=1 unbound=1",
            key.1, peer.child.role
        );
        peer
    }
    pub fn bind(&mut self) {
        let key = self.key;
        let pid = self.child.pid();
        assert_eq!(key.issue(BIND, 0, 0, pid.into()).unwrap(), 0);
        assert_eq!(self.child.pid(), pid);
        self.send(key, 1, 0, 20, 4);
        self.expect(11); // Bound but unarmed.
        println!("slot bound epoch={} unarmed=11", key.1);
    }
    pub fn send(&mut self, key: Key, frame: u64, offset: u64, size: u64, bytes: u64) {
        for word in [key.0, key.1, frame, offset, size, bytes] {
            self.commands.write_all(&word.to_le_bytes()).unwrap();
        }
    }
    pub fn expect(&mut self, errno: u64) {
        let mut word = [0; 8];
        self.commands.read_exact(&mut word).expect("peer response");
        assert_eq!(u64::from_le_bytes(word), errno);
    }
    pub fn wait(mut self) {
        self.send(Key(0, 0), 0, 0, 0, 0);
        self.child.wait();
        limits(&self.group, 6, 32 << 20);
        assert_eq!(read(&self.group, "pids.current"), "0");
        assert!(
            read(&self.group, "cgroup.events")
                .lines()
                .any(|s| s == "populated 0")
        );
        let peak: u32 = read(&self.group, "pids.peak").parse().unwrap();
        assert!((2..=6).contains(&peak));
        if self.key.1 == 1 {
            assert!(peak >= 3);
        }
        let memory = memory_peak(&self.group, 32 << 20);
        println!(
            "slot reaped epoch={} peak={peak} memory={memory} empty=1 events=0",
            self.key.1
        );
    }
}
