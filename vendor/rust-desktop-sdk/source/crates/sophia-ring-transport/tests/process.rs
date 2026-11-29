//! Exercise the mapped queues in separate address spaces with real doorbells.
#![cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sophia_ring_transport::packet::Direction;
use sophia_ring_transport::{Endpoint, Local, SLOT_BYTES};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::Command;
use std::time::Duration;

const PATH_ENV: &str = "SOPHIA_RING_TEST_ENDPOINT";
const ROUNDS: u64 = 256;

fn wait(stream: &UnixStream) {
    let timeout = Timespec {
        tv_sec: 5,
        tv_nsec: 0,
    };
    assert_eq!(
        poll(&mut [PollFd::new(stream, PollFlags::IN)], Some(&timeout)).unwrap(),
        1
    );
}

fn connect(mut socket: &UnixStream) -> Endpoint {
    let (local, file) = Local::create().unwrap();
    Direction::Offer
        .send(socket.as_fd(), [1; 5], &file)
        .unwrap();
    wait(socket);
    let peer = Direction::Offer.receive(socket.as_fd(), [1; 5]).unwrap();
    let endpoint = local.connect(&peer).unwrap();
    // Neither process may publish until both have checked the initial cursors.
    socket.write_all(b"A").unwrap();
    wait(socket);
    let mut ready = [0];
    socket.read_exact(&mut ready).unwrap();
    assert_eq!(ready, *b"A");
    endpoint
}

fn receive(ep: &mut Endpoint, mut socket: &UnixStream, value: u64) {
    let mut data = [0; SLOT_BYTES];
    loop {
        match ep.pop(&mut data) {
            Ok((n, _)) => {
                ep.disarm();
                assert_eq!(&data[..n], value.to_le_bytes());
                return;
            }
            Err(e) => assert_eq!(e.kind(), ErrorKind::WouldBlock),
        }
        if !ep.arm(true, false).unwrap() {
            wait(socket);
            let mut bell = [0; 256];
            assert!(socket.read(&mut bell).unwrap() > 0);
        }
    }
}

fn publish(ep: &mut Endpoint, mut socket: &UnixStream, value: u64, always: bool) {
    if ep.push(&value.to_le_bytes()).unwrap() || always {
        socket.write_all(b"w").unwrap();
    }
}

#[test]
fn child() {
    let Some(path) = std::env::var_os(PATH_ENV) else {
        return;
    };
    let socket = UnixStream::connect(path).unwrap();
    let mut ep = connect(&socket);
    for i in 0..ROUNDS {
        receive(&mut ep, &socket, i);
        publish(&mut ep, &socket, i, i < ROUNDS / 2);
    }
}

#[test]
fn fresh_exec_round_trips_with_both_notification_policies() {
    let path = std::env::temp_dir().join(format!("sophia-ring-{}", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child"])
        .env(PATH_ENV, &path)
        .spawn()
        .unwrap();
    assert_eq!(
        poll(
            &mut [PollFd::new(&listener, PollFlags::IN)],
            Some(&Timespec {
                tv_sec: 5,
                tv_nsec: 0
            })
        )
        .unwrap(),
        1
    );
    let (socket, _) = listener.accept().unwrap();
    std::fs::remove_file(&path).unwrap();
    socket
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut ep = connect(&socket);
    for i in 0..ROUNDS {
        publish(&mut ep, &socket, i, i < ROUNDS / 2);
        receive(&mut ep, &socket, i);
    }
    assert!(child.wait().unwrap().success());
}
