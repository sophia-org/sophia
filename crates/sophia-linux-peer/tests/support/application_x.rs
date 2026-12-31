//! Exercise a real X client against a private, deliberately refusing listener.
//! There is no host display, installed cookie or caller-supplied command here.
use super::application_tree::{Tree, Workload, readable, ready, signal};
use super::children;
use sophia_linux_peer::{
    ApplicationRoot, child_exit_handle, socket_peer_credentials, socket_peer_pidfd,
};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const AUTH: &[u8] = b"MIT-MAGIC-COOKIE-1";
const WAIT: Duration = Duration::from_secs(3);
const DISPLAY: u16 = 235;

pub struct Client {
    root: ApplicationRoot,
    null: File,
    diagnostic: File,
    helper: bool,
}

impl Client {
    // SAFETY: PID 1 only, after the parent mapped this user and isolated mounts.
    pub unsafe fn install(&mut self) -> io::Result<()> {
        // SAFETY: The caller prepared the namespace. All descriptors remain
        // pinned and above stdio. No host terminal reaches the client.
        unsafe {
            self.root.install()?;
            for n in 0..2 {
                if libc::dup2(self.null.as_raw_fd(), n) != n {
                    return Err(io::Error::last_os_error());
                }
            }
            if libc::dup2(self.diagnostic.as_raw_fd(), 2) != 2 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }

    // SAFETY: PID 2 only, after gate release, closing all non-stdio fds
    // and dropping capabilities. Both command lines are fixed for the test.
    pub unsafe fn execute(&self) -> ! {
        // The selected libraries are mounted only at /lib. Void otherwise
        // searches /usr/lib64, which does not exist in this root.
        let env = [
            c"DISPLAY=:235".as_ptr(),
            c"LD_LIBRARY_PATH=/lib".as_ptr(),
            c"XAUTHORITY=/run/sophia-x/Xauthority".as_ptr(),
            std::ptr::null(),
        ];
        let args = if self.helper {
            // Preserve a distinct, waiting leader. Check that the private
            // root has a writable scratch space but no sibling or host files.
            [
                c"/usr/bin/dash".as_ptr(),
                c"-c".as_ptr(),
                c"set -e
test ! -e /etc/passwd
test ! -e /proc/self
test ! -e /tmp/.X11-unix/X236
test ! -e /run/sophia-x/other
test -r /etc/fixture
test ! -w /etc/fixture
test ! -w /run/sophia-x/Xauthority
echo private >/tmp/scratch
/usr/bin/xprop -root || exit 29
exit 30"
                    .as_ptr(),
                std::ptr::null(),
            ]
        } else {
            [
                c"/usr/bin/xprop".as_ptr(),
                c"-root".as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
            ]
        };
        // SAFETY: All pointers above refer to static, terminated strings.
        unsafe {
            libc::execve(args[0], args.as_ptr(), env.as_ptr());
            libc::_exit(126)
        }
    }
}

struct Group {
    dir: PathBuf,
    selected: UnixListener,
    other: UnixListener,
    token: [u8; 16],
}

impl Drop for Group {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).unwrap();
    }
}

fn private_file(path: &Path, bytes: &[u8]) {
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

impl Group {
    fn new(tag: &str, value: u8) -> Self {
        let dir = std::env::temp_dir().join(format!("tree-{}-{tag}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let selected = UnixListener::bind(dir.join("X235")).unwrap();
        let other = UnixListener::bind(dir.join("X236")).unwrap();
        // Xauthority FamilyWild, local to this disposable group.
        let token = [value; 16];
        let mut entry = vec![0xff, 0xff];
        for bytes in [b"".as_slice(), b"235", AUTH, &token] {
            entry.extend((bytes.len() as u16).to_be_bytes());
            entry.extend(bytes);
        }
        private_file(&dir.join("cookie"), &entry);
        private_file(&dir.join("fixture"), b"selected");
        private_file(&dir.join("other"), b"not selected");
        Self {
            dir,
            selected,
            other,
            token,
        }
    }

    fn prepare(&self, helper: bool) -> Prepared {
        let socket = File::options()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
            .open(self.dir.join("X235"))
            .unwrap();
        let cookie = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(self.dir.join("cookie"))
            .unwrap();
        let mut grants = Vec::new();
        let mut pin = |path: PathBuf, file: File| {
            let before = identity(&file.metadata().unwrap());
            grants.push((path, file.try_clone().unwrap(), before));
            file
        };
        let mut root = ApplicationRoot::new(
            DISPLAY,
            pin(self.dir.join("X235"), socket),
            pin(self.dir.join("cookie"), cookie),
        )
        .unwrap();
        let data = self.dir.join("fixture");
        root.data(
            Path::new("/etc/fixture"),
            pin(data.clone(), File::open(data).unwrap()),
        )
        .unwrap();
        let images = [
            "/usr/bin/xprop",
            "/lib64/ld-linux-x86-64.so.2",
            "/lib/libc.so.6",
            "/lib/libX11.so.6",
            "/lib/libxcb.so.1",
            "/lib/libXau.so.6",
            "/lib/libXdmcp.so.6",
        ];
        for target in images.into_iter().chain(helper.then_some("/usr/bin/dash")) {
            let path = fs::canonicalize(target).unwrap();
            let file = File::open(&path).unwrap();
            assert_eq!(file.metadata().unwrap().uid(), 0);
            root.image(Path::new(target), pin(path, file)).unwrap();
        }
        let null = File::options()
            .read(true)
            .write(true)
            .open("/dev/null")
            .unwrap();
        let diagnostic = File::create_new(self.dir.join("stderr")).unwrap();
        let workload = Workload::X(Box::new(Client {
            root,
            null,
            diagnostic,
            helper,
        }));
        Prepared { workload, grants }
    }

    fn quiet(&self) {
        for socket in [&self.selected, &self.other] {
            assert!(!ready(socket.as_fd(), Duration::ZERO).unwrap());
        }
    }

    fn receive(&self) -> UnixStream {
        assert!(
            ready(self.selected.as_fd(), WAIT).unwrap(),
            "no X setup on {:?}: {}",
            self.dir,
            fs::read_to_string(self.dir.join("stderr")).unwrap()
        );
        let (mut stream, _) = self.selected.accept().unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        let mut prefix = [0; 12];
        stream.read_exact(&mut prefix).unwrap();
        assert_eq!(prefix[0], b'l');
        assert_eq!(&prefix[2..6], &[11, 0, 0, 0]);
        assert_eq!(&prefix[6..10], &[18, 0, 16, 0]);
        let mut body = [0; 36];
        stream.read_exact(&mut body).unwrap();
        assert_eq!(&body[..18], AUTH);
        assert_eq!(body[20..], self.token);
        self.quiet();
        stream
    }
}

type Identity = (u64, u64, i64, i64, u32);
fn identity(m: &fs::Metadata) -> Identity {
    (m.dev(), m.ino(), m.ctime(), m.ctime_nsec(), m.mode())
}

struct Prepared {
    workload: Workload,
    grants: Vec<(PathBuf, File, Identity)>,
}

struct Held {
    tree: Tree,
    grants: Vec<(PathBuf, File, Identity)>,
    pid: i32,
    leader: OwnedFd,
}

impl Prepared {
    fn hold(self) -> io::Result<Held> {
        let tree = Tree::prepare_for(self.workload)?;
        let pid = tree.leader()?;
        let leader = child_exit_handle(pid as u32)?;
        if tree.leader()? != pid || ready(leader.as_fd(), Duration::ZERO)? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Held {
            tree,
            grants: self.grants,
            pid,
            leader,
        })
    }
}

impl Held {
    fn start(mut self) -> io::Result<Self> {
        for (path, file, before) in &self.grants {
            if identity(&fs::symlink_metadata(path)?) != *before
                || identity(&file.metadata()?) != *before
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        if self.tree.leader()? != self.pid || ready(self.leader.as_fd(), Duration::ZERO)? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.tree.link.write_all(b"G")?;
        Ok(self)
    }
}

fn gone(fd: &OwnedFd) {
    readable(fd.as_fd()).unwrap();
    assert_eq!(
        signal(fd.as_fd(), 0).unwrap_err().raw_os_error(),
        Some(libc::ESRCH)
    );
}

#[test]
#[ignore = "Linux PID namespaces and the Void x86-64 X client files"]
fn direct_and_helper_clients_reach_only_their_group_and_drain_independently() {
    let a = Group::new("a", 31);
    let b = Group::new("b", 47);
    let first = a.prepare(false).hold().unwrap();
    let second = b.prepare(true).hold().unwrap();
    a.quiet();
    b.quiet();
    let mut first = first.start().unwrap();
    let mut direct = a.receive();
    assert_eq!(
        socket_peer_credentials(direct.as_fd()).unwrap().0,
        first.pid
    );
    b.quiet();
    let mut second = second.start().unwrap();
    let client = b.receive();
    let helper_pid = socket_peer_credentials(client.as_fd()).unwrap().0;
    assert_ne!(helper_pid, second.pid);
    assert_ne!(helper_pid, second.tree.pid);
    assert_eq!(children(second.pid), [helper_pid as u32]);
    let helper = socket_peer_pidfd(client.as_fd()).unwrap();
    second.tree.cancel().unwrap();
    assert_eq!(second.tree.wait().unwrap().signal(), Some(libc::SIGKILL));
    gone(&second.leader);
    gone(&helper);
    assert!(!ready(first.leader.as_fd(), Duration::ZERO).unwrap());
    // X11 SetupFailed with an empty reason. The client reports the refusal.
    direct.write_all(&[0, 0, 11, 0, 0, 0, 0, 0]).unwrap();
    assert_eq!(first.tree.complete().unwrap().code(), Some(1));
    gone(&first.leader);
    a.quiet();
    b.quiet();
}

#[test]
#[ignore = "Linux PID namespaces and the Void x86-64 X client files"]
fn a_refused_helper_returns_the_leaders_own_exit_status() {
    let group = Group::new("exit", 19);
    let mut app = group.prepare(true).hold().unwrap().start().unwrap();
    let mut client = group.receive();
    let helper = socket_peer_pidfd(client.as_fd()).unwrap();
    client.write_all(&[0, 0, 11, 0, 0, 0, 0, 0]).unwrap();
    assert_eq!(app.tree.complete().unwrap().code(), Some(29));
    gone(&helper);
    gone(&app.leader);
}

#[test]
#[ignore = "Linux PID namespaces and the Void x86-64 X client files"]
fn substitution_before_mount_or_after_mount_never_releases_the_client() {
    for name in ["X235", "cookie", "fixture"] {
        for after_mount in [false, true] {
            let group = Group::new("swap", 59);
            let prepared = group.prepare(false);
            let replace = || {
                fs::rename(group.dir.join(name), group.dir.join("old")).unwrap();
                if name == "X235" {
                    Some(UnixListener::bind(group.dir.join(name)).unwrap())
                } else {
                    private_file(&group.dir.join(name), b"replacement");
                    None
                }
            };
            let swapped;
            if after_mount {
                let held = prepared.hold().unwrap();
                let pid = held.leader.try_clone().unwrap();
                swapped = replace();
                assert!(
                    matches!(held.start(), Err(e) if e.kind()==io::ErrorKind::PermissionDenied)
                );
                gone(&pid);
            } else {
                swapped = replace();
                assert!(prepared.hold().is_err());
            }
            group.quiet();
            if let Some(sock) = swapped {
                assert!(!ready(sock.as_fd(), Duration::ZERO).unwrap());
            }
        }
    }
}

#[test]
#[ignore = "Linux PID namespaces and the Void x86-64 X client files"]
fn a_cookie_that_becomes_public_ends_a_held_launch() {
    let group = Group::new("mode", 12);
    let held = group.prepare(false).hold().unwrap();
    let pid = held.leader.try_clone().unwrap();
    fs::set_permissions(group.dir.join("cookie"), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(held.start(), Err(e) if e.kind()==io::ErrorKind::PermissionDenied));
    gone(&pid);
    group.quiet();
}
