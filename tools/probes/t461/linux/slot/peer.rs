//! Guest launch and fixture synchronization, separate from image delivery.
use crate::{
    device::{BIND, Key},
    launch,
};
use std::{
    io::{Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::Path,
    time::Duration,
};

#[path = "groups.rs"]
mod groups;
pub use groups::*;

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
            |monitor| {
                place(&group, monitor);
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
        let (peak, memory) = reaped(&self.group);
        if self.key.1 == 1 {
            assert!(peak >= 3);
        }
        println!(
            "slot reaped epoch={} peak={peak} memory={memory} empty=1 events=0",
            self.key.1
        );
    }
}
