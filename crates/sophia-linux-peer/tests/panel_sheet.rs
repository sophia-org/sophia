#![cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64",
    feature = "experimental-panel-exchange"
))]

use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use sophia_linux_peer::{byte_stream, panel_sheet::Listener};
use std::io::{BufRead, BufReader, IoSlice, Read};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn path() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "sheet-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn control() -> (UnixStream, UnixStream) {
    let (owner, client) = UnixStream::pair().unwrap();
    byte_stream::restrict(owner.as_fd()).unwrap();
    (owner, client)
}

fn connect(path: &Path) -> OwnedFd {
    let fd = net::socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    net::connect(&fd, &SocketAddrUnix::new(path).unwrap()).unwrap();
    fd
}

fn rights(socket: &OwnedFd) -> rustix::io::Result<usize> {
    let source = std::fs::File::open("/dev/null").unwrap();
    let sources = [source.as_fd()];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut cmsg = net::SendAncillaryBuffer::new(&mut space);
    assert!(cmsg.push(net::SendAncillaryMessage::ScmRights(&sources)));
    net::sendmsg(
        socket,
        &[IoSlice::new(b"X")],
        &mut cmsg,
        net::SendFlags::NOSIGNAL,
    )
}

#[test]
fn refuses_incoming_rights_before_and_after_accept() {
    let path = path();
    let (role, _keeper) = control();
    let listener = Listener::bind(&path).unwrap();
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert!(Listener::bind(&path).is_err());
    let panel = connect(&path);
    assert_eq!(
        rights(&panel),
        Err(rustix::io::Errno::PERM),
        "rights queued before accept"
    );
    let peer = listener.join(role.as_fd()).unwrap();
    assert!(!path.exists());
    byte_stream::verify(peer.checked_socket().unwrap()).unwrap();
    assert_eq!(rights(&panel), Err(rustix::io::Errno::PERM));
    // A parallel test can temporarily hold a duplicate between fork and
    // exec. Shut down the endpoint before checking the worker's zero-time poll.
    net::shutdown(&panel, net::Shutdown::Both).unwrap();
    drop(panel);
    assert!(
        peer.checked_socket().is_err(),
        "worker accepted a closed socket"
    );
}

#[test]
fn requires_the_live_protected_control() {
    for ordinary in [true, false] {
        let path = path();
        let listener = Listener::bind(&path).unwrap();
        let (role, keeper) = if ordinary {
            UnixStream::pair().unwrap()
        } else {
            control()
        };
        if !ordinary {
            keeper.shutdown(std::net::Shutdown::Both).unwrap();
            drop(keeper);
        }
        let _side = connect(&path);
        assert!(
            listener.join(role.as_fd()).is_err(),
            "joined absent or unprotected control"
        );
        assert!(!path.exists());
    }
}

#[test]
fn missing_connector_never_waits_or_rearms() {
    let path = path();
    let (role, _keeper) = control();
    let listener = Listener::bind(&path).unwrap();
    assert!(
        matches!(listener.join(role.as_fd()), Err(e) if e.kind()==std::io::ErrorKind::WouldBlock)
    );
    assert!(!path.exists());
}

#[test]
fn first_foreign_connector_ends_the_only_join() {
    const CHILD: &str = "T533_SHEET_CHILD";
    if let Some(path) = std::env::var_os(CHILD) {
        let _side = connect(Path::new(&path));
        println!("sheet child connected");
        let _ = std::io::stdin().read(&mut [0]);
        return;
    }
    let path = path();
    let (role, _keeper) = control();
    let listener = Listener::bind(&path).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "first_foreign_connector_ends_the_only_join",
            "--nocapture",
        ])
        .env(CHILD, &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap());
    assert!(
        lines
            .by_ref()
            .lines()
            .map(Result::unwrap)
            .any(|line| line.contains("sheet child connected"))
    );
    let _our_side = connect(&path);
    let joined = listener.join(role.as_fd());

    // Pair two connections from this test process, then compare them
    // with the separately supervised, still running fixture child.
    let other_path = self::path();
    let other_listener = Listener::bind(&other_path).unwrap();
    let _other_side = connect(&other_path);
    let paired = other_listener.join(role.as_fd()).unwrap();
    let supervisor = sophia_linux_peer::panel_sheet::Supervision::new(
        sophia_linux_peer::child_exit_handle(child.id()).unwrap(),
        || true,
    );
    assert!(
        matches!(supervisor.bind(paired), Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied)
    );
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    assert!(joined.is_err(), "joined another live process");
    assert!(!path.exists());
}

#[test]
fn no_request_or_payload_can_return_on_the_lending_socket() {
    for before in [true, false] {
        let path = path();
        let (role, _keeper) = control();
        let listener = Listener::bind(&path).unwrap();
        let side = connect(&path);
        let send = || assert_eq!(net::send(&side, b"client", net::SendFlags::NOSIGNAL), Ok(6));
        if before {
            send();
            assert!(listener.join(role.as_fd()).is_err());
        } else {
            let peer = listener.join(role.as_fd()).unwrap();
            send();
            assert!(peer.checked_socket().is_err());
        }
    }
}

#[test]
fn supervision_tracks_the_launch_before_and_after_pairing() {
    use sophia_linux_peer::{panel_sheet::Supervision, socket_peer_pidfd};
    use std::sync::{Arc, atomic::AtomicBool};
    for active in [false, true] {
        let (role, _keeper) = control();
        let pin = socket_peer_pidfd(role.as_fd()).unwrap();
        let path = path();
        let listener = Listener::bind(&path).unwrap();
        let _side = connect(&path);
        let peer = listener.join(role.as_fd()).unwrap();
        let flag = Arc::new(AtomicBool::new(active));
        let check = flag.clone();
        let result = Supervision::new(pin, move || check.load(Ordering::Acquire)).bind(peer);
        if !active {
            assert!(result.is_err());
            continue;
        }
        let recipient = result.unwrap();
        recipient.checked_socket().unwrap();
        flag.store(false, Ordering::Release);
        assert!(recipient.checked_socket().is_err());
    }
}

#[test]
fn supervision_requires_a_pinned_process() {
    use sophia_linux_peer::panel_sheet::Supervision;
    let (role, _keeper) = control();
    let path = path();
    let listener = Listener::bind(&path).unwrap();
    let _side = connect(&path);
    let peer = listener.join(role.as_fd()).unwrap();
    let file = std::fs::File::open("/dev/null").unwrap();
    assert!(Supervision::new(file.into(), || true).bind(peer).is_err());
}
