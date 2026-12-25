#![cfg(target_os = "macos")]
//! Test the production connector in isolation from the protected launcher.
//! These are supplied verdicts, never a real Factotum exchange.
#[path = "../src/launch_authentication/role/darwin/connector.rs"]
mod connector;

use connector::Connector;
use sophia_9p::{
    ConnectionId, Errno,
    authentication::{Authentication, Identity},
};
use sophia_linux_peer::DarwinChild;
use std::{
    env, fs,
    io::{ErrorKind, Read, Write},
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    process::{Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const ID: Identity = Identity {
    principal: 11,
    namespace: 12,
    launch: 13,
};
const WAIT: Duration = Duration::from_secs(10);

#[test]
fn no_trusted_spawn() {
    let (wire, _peer) = UnixStream::pair().unwrap();
    let active = Arc::new(AtomicBool::new(true));
    assert_eq!(
        Connector::bind(&wire, None, &active, ID, 4, 5).err(),
        Some(Errno::EACCES)
    );
}

#[test]
fn child_socket() {
    let Some(path) = env::var_os("SOPHIA_TEST_ROLE_SOCKET") else {
        return;
    };
    let mut stream = UnixStream::connect(path).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    let mut byte = [0];
    stream.read_exact(&mut byte).unwrap();
    assert_eq!(byte, [1]);
}

struct Reap(Child);
impl Drop for Reap {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn with_child(case: &str, test: impl FnOnce(&UnixStream, &Arc<DarwinChild>)) {
    let dir = Path::new("/tmp").join(format!("sophia-role-{case}-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let path = dir.join("role");
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = Reap(
        Command::new(env::current_exe().unwrap())
            .args(["--exact", "child_socket"])
            .env("SOPHIA_TEST_ROLE_SOCKET", &path)
            .spawn()
            .unwrap(),
    );
    let pin = Arc::new(DarwinChild::pin(&mut child.0).unwrap());
    let deadline = Instant::now() + WAIT;
    let mut wire = loop {
        match listener.accept() {
            Ok((wire, _)) => break wire,
            Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                assert!(child.0.try_wait().unwrap().is_none());
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("accept: {e}"),
        }
    };
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
    test(&wire, &pin);
    wire.write_all(&[1]).unwrap();
    assert!(child.0.wait().unwrap().success());
}

#[test]
fn inactive_registration_and_wrong_connector() {
    with_child("registration", |wire, child| {
        let active = Arc::new(AtomicBool::new(false));
        assert_eq!(
            Connector::bind(wire, Some(child), &active, ID, 4, 5).err(),
            Some(Errno::ESTALE)
        );
        active.store(true, Ordering::Release);
        let (unrelated, _peer) = UnixStream::pair().unwrap();
        assert_eq!(
            Connector::bind(&unrelated, Some(child), &active, ID, 4, 5).err(),
            Some(Errno::EACCES)
        );
    });
}

#[test]
fn current_verdict_and_same_active_registration_required() {
    with_child("verdict", |wire, child| {
        let active = Arc::new(AtomicBool::new(true));
        let c = Connector::bind(wire, Some(child), &active, ID, 4, 5).unwrap();
        assert_eq!(c.launch(), ID.launch);
        let mut auth = Authentication::new(1, ConnectionId(2), 4, 5, 0).unwrap();
        let a = auth.begin(3, 0).unwrap();
        let verdict = Some((a, ID));
        assert_eq!(c.check(&active, a, None), Err(Errno::EACCES));
        assert_eq!(
            c.check(
                &active,
                a,
                Some((
                    a,
                    Identity {
                        namespace: 99,
                        ..ID
                    }
                ))
            ),
            Err(Errno::ESTALE)
        );
        for wrong in [
            sophia_9p::authentication::Attempt { session: 6, ..a },
            sophia_9p::authentication::Attempt { audience: 6, ..a },
        ] {
            assert_eq!(
                c.check(&active, wrong, Some((wrong, ID))),
                Err(Errno::ESTALE)
            );
        }
        assert!(auth.pinned().is_none());
        c.check(&active, a, verdict).unwrap();
        auth.verified(a, ID, 1).unwrap();
        c.check(&active, a, verdict).unwrap();
        assert_eq!(auth.commit_attach(a, 2).unwrap(), ID);
        auth.reset(3).unwrap();
        let next = auth.begin(3, 4).unwrap();
        assert_ne!(a.wire_generation, next.wire_generation);
        assert_eq!(c.check(&active, next, verdict), Err(Errno::ESTALE));
        let fresh = Some((next, ID));
        c.check(&active, next, fresh).unwrap();
        let replacement = Arc::new(AtomicBool::new(true));
        assert_eq!(c.check(&replacement, next, fresh), Err(Errno::ESTALE));
        active.store(false, Ordering::Release);
        assert_eq!(c.check(&active, next, fresh), Err(Errno::ESTALE));
    });
}
