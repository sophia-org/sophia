//! In a program of its own, since it copies every socket of the process.
#![cfg(target_os = "linux")]
use rustix::process::{PidfdFlags, PidfdGetfdFlags, getpid, pidfd_getfd, pidfd_open};
use sophia_runtime::passphrase::{PassphraseAnswer, PassphraseService, ask};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

/// Every socket of this process once more, as a program holds them that
/// another thread has started and that runs nothing yet.
fn copies() -> Vec<OwnedFd> {
    let own = pidfd_open(getpid(), PidfdFlags::empty()).unwrap();
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| {
            let entry = entry.unwrap();
            let end = std::fs::read_link(entry.path()).ok()?;
            let socket = end.to_string_lossy().starts_with("socket:");
            let number = entry.file_name().to_string_lossy().parse().unwrap();
            socket.then(|| pidfd_getfd(&own, number, PidfdGetfdFlags::empty()).unwrap())
        })
        .collect()
}

#[test]
fn a_connector_that_left_is_gone_though_a_copy_of_its_socket_is_open() {
    let root = std::env::temp_dir().join(format!("srpc-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let service = PassphraseService::bind(&root).unwrap();
    let ((input, _says), (_hears, output)) = (std::io::pipe().unwrap(), std::io::pipe().unwrap());
    let runtime = root.clone();
    let connector = std::thread::spawn(move || ask(&runtime, input.as_fd(), output.as_fd()));
    let until = Instant::now() + Duration::from_secs(10);
    let request = loop {
        if let Some(request) = service.try_request() {
            break request;
        }
        assert!(Instant::now() < until, "a request comes");
        std::thread::sleep(Duration::from_millis(1));
    };
    let copies = copies();
    assert!(copies.len() >= 3, "the listener and both ends");
    assert!(!request.asker.gone());
    request.asker.answer(PassphraseAnswer::Refused);
    connector.join().unwrap().unwrap_err();
    assert!(request.asker.gone());
    drop((copies, request, service));
    std::fs::remove_dir(&root).unwrap();
}
