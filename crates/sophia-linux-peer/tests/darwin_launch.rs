#![cfg(target_os = "macos")]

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
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(10);

#[test]
fn child_connector() {
    let Some(path) = env::var_os("SOPHIA_TEST_CHILD_CONNECTOR") else {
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

fn launch(listener: &UnixListener, path: &Path) -> (Reap, DarwinChild, UnixStream) {
    let mut child = Reap(
        Command::new(env::current_exe().unwrap())
            .args(["--exact", "child_connector"])
            .env("SOPHIA_TEST_CHILD_CONNECTOR", path)
            .spawn()
            .unwrap(),
    );
    let pin = DarwinChild::pin(&mut child.0).unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        match listener.accept() {
            Ok((wire, _)) => return (child, pin, wire),
            Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                assert!(child.0.try_wait().unwrap().is_none());
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("accept: {e}"),
        }
    }
}

#[test]
fn pin_requires_the_same_live_connector() {
    let dir = Path::new("/tmp").join(format!("sophia-child-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let path = dir.join("peer");
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let (mut a, pin, mut wire) = launch(&listener, &path);
    let (mut b, other, mut second) = launch(&listener, &path);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
    pin.check_connector(&wire).unwrap();
    assert!(pin.check_connector(&second).is_err());
    assert!(other.check_connector(&wire).is_err());
    other.check_connector(&second).unwrap();
    pin.check_connector(&wire.try_clone().unwrap()).unwrap();

    wire.write_all(&[1]).unwrap();
    let deadline = Instant::now() + WAIT;
    while pin.check_connector(&wire).is_ok() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    // No observation consumed the child's exit status.
    assert!(a.0.wait().unwrap().success());
    assert!(pin.check_connector(&wire).is_err());
    assert!(DarwinChild::pin(&mut a.0).is_err());
    other.check_connector(&second).unwrap();
    second.write_all(&[1]).unwrap();
    assert!(b.0.wait().unwrap().success());
}
