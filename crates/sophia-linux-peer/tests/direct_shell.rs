//! A CPU-only producer under the actual Linux file and syscall restrictions.
//! This exercises the kernel adapter, not Session admission or cgroup placement.
#![cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-linux-direct"
))]

use sophia_linux_peer::{
    PixelSource, SingleProcess, inherit_launch_fds_on_exec, restrict_single_process_on_exec,
};
use std::os::unix::fs::DirBuilderExt;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::{
        fd::{AsFd, AsRawFd, OwnedFd},
        unix::{
            fs::{MetadataExt, OpenOptionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    process::Command,
};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pin(path: &Path) -> File {
    File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
        .open(path)
        .unwrap()
}

fn run(substitute: Option<&str>, panel: bool) {
    let dir = std::env::temp_dir().join(format!("shell-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let shell = dir.join("t533.9p");
    let reader = dir.join("service-reader.sock");
    let config = dir.join("config");
    let _shell = UnixListener::bind(&shell).unwrap();
    let _reader = UnixListener::bind(&reader).unwrap();
    fs::write(&config, "selected").unwrap();
    fs::write(dir.join("sibling"), "private").unwrap();
    let profile = SingleProcess::Shell {
        socket: pin(&shell),
        reader: panel.then(|| pin(&reader)),
        config: panel.then(|| (config.clone(), pin(&config))),
    };
    let image = File::open(std::env::current_exe().unwrap()).unwrap();
    let interp = Path::new("/lib64/ld-linux-x86-64.so.2")
        .canonicalize()
        .unwrap();
    let loader = File::open(&interp).unwrap();
    let libraries = profile
        .libraries()
        .iter()
        .map(|name| File::open(interp.with_file_name(name)).unwrap())
        .collect::<Vec<_>>();
    let (mut owner, child) = UnixStream::pair().unwrap();
    let source = PixelSource::create(4096).unwrap();
    let writer = source.handle().try_clone_to_owned().unwrap();
    // SAFETY: the new source is ours. Freeze the producer's existing size seals.
    assert_eq!(
        unsafe { libc::fcntl(writer.as_raw_fd(), libc::F_ADD_SEALS, libc::F_SEAL_SEAL) },
        0
    );
    let mut command = Command::new(profile.executable());
    command
        .env_clear()
        .current_dir("/")
        .env("LD_LIBRARY_PATH", "/lib")
        .args([
            "--exact",
            "producer",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("RELAY", child.as_raw_fd().to_string())
        .env("SOURCE", writer.as_raw_fd().to_string())
        .env("CONFIG", &config)
        .env("PANEL", if panel { "1" } else { "0" });
    inherit_launch_fds_on_exec(&mut command, child.into(), Some(writer)).unwrap();
    restrict_single_process_on_exec(&mut command, &image, &loader, &libraries, profile).unwrap();
    // Drop the preparer's handles before spawn. The deferred child hook
    // must own a live descriptor for each mount source independently.
    let images: Vec<_> = [image, loader]
        .into_iter()
        .chain(libraries)
        .map(|file| {
            let meta = file.metadata().unwrap();
            (meta.dev(), meta.ino())
        })
        .collect();
    let held: Vec<_> = fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| fs::metadata(entry.ok()?.path()).ok())
        .map(|meta| (meta.dev(), meta.ino()))
        .collect();
    assert!(images.iter().all(|id| held.contains(id)));
    if let Some(name) = substitute {
        let path = dir.join(name);
        fs::remove_file(&path).unwrap();
        if path == config {
            fs::write(&path, "selected").unwrap();
        } else {
            UnixListener::bind(&path).unwrap();
        }
        assert_eq!(
            command.spawn().unwrap_err().raw_os_error(),
            Some(libc::ESTALE)
        );
        return;
    }
    let result = command.output().unwrap();
    drop(command);
    assert!(result.status.success(), "{result:?}");
    let mut byte = [0];
    owner.read_exact(&mut byte).unwrap();
    assert_eq!(byte, [42]);
}

#[test]
#[ignore = "needs unprivileged user namespaces, Landlock ABI 6 and glibc"]
fn producer_and_final_mount_checks() {
    for name in ["t533.9p", "service-reader.sock", "config"] {
        run(Some(name), true);
    }
    run(None, false);
    run(None, true);
}

fn inherited(name: &str) -> OwnedFd {
    let fd = std::env::var(name).unwrap().parse().unwrap();
    sophia_linux_peer::duplicate_inherited_fd(fd).unwrap()
}

#[test]
#[ignore = "child of producer_and_final_mount_checks"]
fn producer() {
    if std::env::var_os("RELAY").is_none() {
        return;
    }
    let mut relay = UnixStream::from(inherited("RELAY"));
    let source = inherited("SOURCE");
    let fd = source.as_raw_fd();
    let panel = std::env::var("PANEL").unwrap() == "1";
    let config = PathBuf::from(std::env::var_os("CONFIG").unwrap());
    assert!(
        fs::read_link(format!("/proc/self/fd/{fd}"))
            .unwrap()
            .as_os_str()
            .as_encoded_bytes()
            .starts_with(b"/memfd:")
    );
    let info = fs::read_to_string(format!("/proc/self/fdinfo/{fd}")).unwrap();
    assert!(info.contains("flags:"));
    let pixels = File::options()
        .read(true)
        .write(true)
        .open(format!("/proc/self/fd/{fd}"))
        .unwrap();
    // SAFETY: F_GET_SEALS takes no third argument and borrows a live file.
    let seals = unsafe { libc::fcntl(pixels.as_raw_fd(), libc::F_GET_SEALS) };
    assert_eq!(
        seals,
        libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL
    );
    let shell = UnixStream::connect("/t533.9p").unwrap();
    let peer = |stream: &UnixStream| {
        use std::os::unix::fs::MetadataExt;
        let id = sophia_linux_peer::socket_peer_credentials(stream.as_fd()).unwrap();
        let pin = File::from(sophia_linux_peer::socket_peer_pidfd(stream.as_fd()).unwrap());
        let mut stat = std::mem::MaybeUninit::uninit();
        // SAFETY: the kernel fills this record only on success.
        assert_eq!(
            unsafe { libc::fstatfs(pin.as_raw_fd(), stat.as_mut_ptr()) },
            0
        );
        let metadata = pin.metadata().unwrap();
        (id, metadata.dev(), metadata.ino())
    };
    assert_eq!(peer(&shell), peer(&relay));
    assert_eq!(UnixStream::connect("/service-reader.sock").is_ok(), panel);
    if panel {
        assert_eq!(fs::read_to_string(&config).unwrap(), "selected");
        assert!(File::options().write(true).open(&config).is_err());
    } else {
        assert!(!config.exists());
    }
    assert!(!config.with_file_name("sibling").exists());
    assert!(!Path::new("/proc/self/status").exists());
    assert!(!Path::new("/etc/passwd").exists());
    let (wake, mut signal) = UnixStream::pair().unwrap();
    wake.set_nonblocking(true).unwrap();
    signal.write_all(&[1]).unwrap();
    let mut byte = [0];
    (&wake).read_exact(&mut byte).unwrap();
    assert_eq!(byte, [1]);
    assert_eq!(
        std::os::unix::net::UnixDatagram::pair().unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    std::thread::spawn(|| {
        assert_eq!(
            std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        // SAFETY: the child exits immediately if this denied call ever succeeds.
        unsafe {
            let pid = libc::fork();
            if pid == 0 {
                libc::_exit(1);
            }
            assert_eq!(pid, -1);
        }
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM));
    })
    .join()
    .unwrap();
    relay.write_all(&[42]).unwrap();
}
