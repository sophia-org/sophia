//! Exercise real namespace launches without relying on an installed desktop.
#![cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]

use sophia_linux_peer::namespace::{Namespace, isolate};
use std::{env, fs, path::Path, process::Command};

fn peer(mode: &str) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .env_clear()
        .env("SOPHIA_TEST_MODE", mode)
        .args(["--exact", "child", "--nocapture"]);
    command
}

#[test]
fn child() {
    let Ok(mode) = env::var("SOPHIA_TEST_MODE") else {
        return;
    };
    let status = fs::read_to_string("/proc/self/status").unwrap();
    assert!(status.contains("NoNewPrivs:\t1"));
    assert_eq!(std::process::id(), 1);
    // The trusted test init mounts the root. Only an init already running
    // as uid 0 needs SETFCAP to map that uid a second time. Roles get neither.
    // SAFETY: getuid reads one scalar and takes no arguments.
    let uid = unsafe { libc::getuid() };
    let expected = match (mode.as_str(), uid) {
        ("driver", 0) => "0000000080200000",
        ("driver", _) => "0000000000200000",
        ("desktop", _) => "0000000000000000",
        _ => panic!("unexpected fixture {mode}"),
    };
    for field in ["CapEff", "CapPrm", "CapAmb", "CapInh"] {
        assert!(status.contains(&format!("{field}:\t{expected}")), "{field}");
    }
    if mode == "driver" {
        assert!(std::net::TcpListener::bind("127.0.0.1:0").is_ok());
    } else {
        assert_eq!(
            fs::read_to_string("/proc/sys/kernel/hostname").unwrap(),
            "sophia-domain\n"
        );
        assert_eq!(fs::read_to_string("/input").unwrap(), "known");
        assert_eq!(
            fs::write("/input", "change").unwrap_err().raw_os_error(),
            Some(libc::EROFS)
        );
        assert!(!Path::new("/etc/passwd").exists());
        assert_eq!(fs::read_link("/dev/ptmx").unwrap(), Path::new("pts/ptmx"));
        assert_eq!(fs::read_dir("/dev/pts").unwrap().count(), 1);
        let _private_master = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/ptmx")
            .unwrap();
        assert_eq!(fs::read_dir("/dev/pts").unwrap().count(), 2);
        fs::write("/tmp/local", "private").unwrap();
        fs::write("/out/report", "ready").unwrap();
        // SAFETY: scalar request, run only inside the disposable role.
        assert_eq!(unsafe { libc::unshare(libc::CLONE_NEWUSER) }, -1);
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::EPERM)
        );
    }
    std::process::exit(37);
}

#[test]
fn ordinary_directory_grants_cannot_populate_dev() {
    let mut root = Namespace::new("sophia-domain", Path::new("/")).unwrap();
    let directory = env::temp_dir();
    for path in ["/dev/input", "/dev/proof_inventory"] {
        let error = root.bind(&directory, Path::new(path), false).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    }
    root.bind(&directory, Path::new("/data"), false).unwrap();
}

#[test]
#[ignore = "requires unprivileged Linux user and mount namespaces"]
fn role_runs_with_only_its_grants() {
    let dir = env::temp_dir().join(format!("sophia-role-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("input");
    fs::write(&input, "known").unwrap();
    let launch = || {
        let mut command = peer("desktop");
        let mut root = Namespace::new("sophia-domain", Path::new("/")).unwrap();
        root.desktop().unwrap();
        let program = env::current_exe().unwrap();
        root.bind(Path::new("/usr"), Path::new("/usr"), false)
            .unwrap();
        root.bind(&program, &program, false).unwrap();
        root.bind(&input, Path::new("/input"), false).unwrap();
        root.bind(&dir, Path::new("/out"), true).unwrap();
        root.install(&mut command).unwrap();
        command
    };
    assert_eq!(launch().status().unwrap().code(), Some(37));
    assert_eq!(fs::read_to_string(dir.join("report")).unwrap(), "ready");
    let mut changed = launch();
    fs::rename(&input, dir.join("old")).unwrap();
    fs::write(&input, "replacement").unwrap();
    assert_eq!(
        changed.spawn().unwrap_err().raw_os_error(),
        Some(libc::ESTALE)
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires unprivileged Linux namespaces"]
fn only_the_test_driver_keeps_mount_authority() {
    let mut command = peer("driver");
    isolate(&mut command).unwrap();
    assert_eq!(command.status().unwrap().code(), Some(37));
}

#[test]
#[ignore = "requires unprivileged Linux namespaces"]
fn a_program_in_a_read_only_directory_stays_pinned() {
    let dir = env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("sophia-peer-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let program = dir.join("client");
    fs::copy(env::current_exe().unwrap(), &program).unwrap();
    let launch = |writable| {
        let mut command = Command::new(&program);
        command.env_clear().args(["--exact", "child"]);
        let mut root = Namespace::new("sophia-domain", Path::new("/")).unwrap();
        root.desktop().unwrap();
        root.bind(Path::new("/usr"), Path::new("/usr"), false)
            .unwrap();
        root.bind(&dir, &dir, writable).unwrap();
        root.install(&mut command).map(|()| command)
    };
    assert!(launch(true).is_err());
    assert!(launch(false).unwrap().status().unwrap().success());

    let mut changed = launch(false).unwrap();
    let old = dir.join("old");
    fs::rename(&program, &old).unwrap();
    fs::copy(&old, &program).unwrap();
    assert_eq!(
        changed.spawn().unwrap_err().raw_os_error(),
        Some(libc::ESTALE)
    );
    fs::remove_file(&program).unwrap();
    std::os::unix::fs::symlink(&old, &program).unwrap();
    assert!(launch(false).is_err());
    fs::remove_dir_all(dir).unwrap();
}
