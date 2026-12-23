//! FreeBSD equivalents, and the operations that must refuse there.
#![cfg(target_os = "freebsd")]
use std::io::ErrorKind::Unsupported;
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn accepted_peer_credentials_name_the_connector() {
    let path = std::env::temp_dir().join(format!("sophia-peer-{}", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let mut client = Command::new("/usr/bin/nc")
        .arg("-U")
        .arg(&path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let (stream, _) = listener.accept().unwrap();
    std::fs::remove_file(&path).unwrap();
    let (pid, uid, gid) = sophia_linux_peer::socket_peer_credentials(stream.as_fd()).unwrap();
    // SAFETY: both calls only return this process's identity.
    let own = unsafe { (libc::geteuid(), libc::getegid()) };
    assert_eq!((pid as u32, uid, gid), (client.id(), own.0, own.1));
    assert_eq!(
        sophia_linux_peer::socket_peer_uid(stream.as_fd(), client.id()).unwrap(),
        own.0
    );
    assert!(sophia_linux_peer::socket_peer_uid(stream.as_fd(), std::process::id()).is_err());
    drop(stream);
    client.kill().unwrap();
    client.wait().unwrap();
}

#[test]
fn operations_without_an_equal_guarantee_refuse() {
    let (stream, _peer) = UnixStream::pair().unwrap();
    let fd = stream.as_fd();
    let pid = std::process::id();
    let kinds = [
        sophia_linux_peer::socket_peer_pidfd(fd).err(),
        sophia_linux_peer::socket_peer_start_time(fd, pid).err(),
        sophia_linux_peer::ProducerRing::create(4096).err(),
        sophia_linux_peer::mask_directories_on_exec(&mut Command::new("true"), &[]).err(),
    ];
    for error in kinds {
        assert_eq!(error.unwrap().kind(), Unsupported);
    }
}

#[test]
fn only_the_service_forces_no_new_privileges() {
    let query = |prepare: fn(&mut Command)| {
        let mut child = Command::new("/bin/sh");
        child.args(["-c", "exec proccontrol -m nonewprivs -q -p $$"]);
        prepare(&mut child);
        let output = child.output().unwrap();
        assert!(output.status.success());
        output.stdout
    };
    let unbound = query(|_| {});
    assert_eq!(query(sophia_linux_peer::bind_login_on_exec), unbound);
    assert_ne!(query(sophia_linux_peer::bind_service_on_exec), unbound);
}

#[test]
fn a_bound_child_dies_with_its_parent() {
    if std::env::var_os("SOPHIA_PEER_DOOMED_PARENT").is_some() {
        let mut child = Command::new("/bin/sleep");
        child.arg("30").stdout(Stdio::null()).stderr(Stdio::null());
        sophia_linux_peer::bind_login_on_exec(&mut child);
        eprintln!("child={}", child.spawn().unwrap().id());
        std::process::exit(0);
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_bound_child_dies_with_its_parent",
            "--nocapture",
        ])
        .env("SOPHIA_PEER_DOOMED_PARENT", "1")
        .output()
        .unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    let pid: i32 = text
        .lines()
        .find_map(|line| line.strip_prefix("child="))
        .unwrap()
        .parse()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    // SAFETY: signal zero only checks that the process exists.
    while unsafe { libc::kill(pid, 0) } == 0 {
        assert!(Instant::now() < deadline, "child outlived its parent");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn only_stdio_survives_exec() {
    // SAFETY: dup returns a fresh inheritable descriptor, closed below.
    let leaked = unsafe { libc::dup(0) };
    assert!(leaked > 2);
    let run = |hook: bool| {
        let mut child = Command::new("/bin/sh");
        child.args(["-c", "exec procstat -h fds $$"]);
        if hook {
            sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut child);
        }
        let output = child.output().unwrap();
        assert!(output.status.success());
        // Columns: pid, command, descriptor.
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .any(|line| line.split_whitespace().nth(2) == Some(leaked.to_string().as_str()))
    };
    assert!(run(false));
    assert!(!run(true));
    // SAFETY: this test owns the duplicate.
    unsafe { libc::close(leaked) };
}
