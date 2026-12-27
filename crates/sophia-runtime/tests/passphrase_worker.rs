//! In a program of its own, since it takes the descriptors from the whole process.
#![cfg(target_os = "linux")]
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use sophia_runtime::passphrase::{PassphraseService, ask};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

#[test]
fn after_an_error_of_the_socket_the_owner_knows_and_nobody_waits() {
    let root = std::env::temp_dir().join(format!("srpw-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let service = PassphraseService::bind(&root).unwrap();
    assert!(service.is_running());
    let socket = std::fs::read_dir(&root).unwrap().next().unwrap().unwrap();
    let socket = socket.path().join("ask");
    // Room for the end that connects, and for none that accepts it.
    let next = std::fs::File::open("/dev/null").unwrap().as_raw_fd();
    let limit = getrlimit(Resource::Nofile);
    let current = Some(next as u64 + 1);
    setrlimit(Resource::Nofile, Rlimit { current, ..limit }).unwrap();
    let connected = UnixStream::connect(&socket);
    let until = Instant::now() + Duration::from_secs(5);
    while service.is_running() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    setrlimit(Resource::Nofile, limit).unwrap();
    connected.unwrap();
    assert!(!service.is_running());
    let ((input, _says), (_hears, output)) = (std::io::pipe().unwrap(), std::io::pipe().unwrap());
    let asked = Instant::now();
    let told = ask(&root, input.as_fd(), output.as_fd()).unwrap_err();
    assert!(told.to_string().contains("no login"), "{told}");
    assert!(asked.elapsed() < Duration::from_secs(1));
    drop(service);
    std::fs::remove_dir(&root).unwrap();
}
