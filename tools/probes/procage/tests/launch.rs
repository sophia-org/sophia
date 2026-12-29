//! Check the supervisor's launch descriptor requirements with no desktop or grant.
#![forbid(unsafe_code)]

use procage::policy::{AbsPath, Access, Base, Exec, FsRule, Policy};
use procage::{Cage, SpawnArgs};
use rustix::io::{FdFlags, fcntl_getfd, fcntl_setfd};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Command, Stdio};
use std::time::Duration;

#[test]
fn launch_channel() {
    exercise(Trial::Channel);
}

#[test]
#[ignore = "qualify WM filesystem and socket requirements on a particular host"]
fn wm_resources() {
    exercise(Trial::Resources);
}

#[test]
fn private_role_stream() {
    exercise(Trial::PrivateStream);
}

#[test]
#[ignore = "qualify WM files with a private stream and no socket grant"]
fn private_wm_resources() {
    exercise(Trial::PrivateResources);
}

enum Trial {
    Channel,
    Resources,
    PrivateStream,
    PrivateResources,
}

fn exercise(trial: Trial) {
    let wm = matches!(trial, Trial::Resources | Trial::PrivateResources);
    let private = matches!(trial, Trial::PrivateStream | Trial::PrivateResources);
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().canonicalize().unwrap().join("launch-probe");
    let fixture = include_bytes!(concat!(env!("OUT_DIR"), "/launch-probe"));
    std::fs::write(&binary, fixture).unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();

    let mut policy = Policy::default();
    policy.base = Base::Runtime;
    // Linux must allow the ELF interpreter at initial exec. macOS can
    // restrict later exec to this same program. Neither case allows fork.
    policy.process.exec = if cfg!(target_os = "linux") {
        Exec::Never
    } else {
        Exec::Program
    };
    let root = dir.path().canonicalize().unwrap();
    let candidate = root.join("policy");
    let checkpoint = root.join("state");
    let socket = root.join("wm.sock");
    let other = root.join("other");
    let unrelated = root.join("other.sock");
    let listener = wm.then(|| {
        std::fs::write(&other, b"unrelated").unwrap();
        let excluded = UnixListener::bind(&unrelated).unwrap();
        excluded.set_nonblocking(true).unwrap();
        std::fs::write(&candidate, b"candidate").unwrap();
        std::fs::create_dir(&checkpoint).unwrap();
        policy.fs.push(FsRule::file(
            Access::Read,
            AbsPath::try_from(candidate.as_path()).unwrap(),
        ));
        policy.fs.push(FsRule::tree(
            Access::Write,
            AbsPath::try_from(checkpoint.as_path()).unwrap(),
        ));
        if !private {
            policy
                .ipc
                .unix_sockets
                .push(AbsPath::try_from(socket.as_path()).unwrap());
        }
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        (listener, excluded)
    });
    let cage = Cage::new(&policy).unwrap_or_else(|e| panic!("{e:#}"));

    // An inheritable but unlisted descriptor must stay in the parent only.
    let sentinel = File::open("/dev/null").unwrap();
    fcntl_setfd(&sentinel, FdFlags::empty()).unwrap();
    for stop in [false, true] {
        let (mut owner, channel) = UnixStream::pair().unwrap();
        owner
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut command = Command::new(&binary);
        command
            .env_clear()
            .env("SOPHIA_LAUNCH_AUTH_FD", channel.as_raw_fd().to_string())
            .stdin(Stdio::null());
        if wm {
            std::fs::write(checkpoint.join("current"), b"old").unwrap();
            command
                .env("PROBE_UNRELATED_FILE", &other)
                .env("PROBE_UNRELATED_SOCKET", &unrelated)
                .env("SOPHIA_WM_POLICY_CANDIDATE", &candidate)
                .env("SOPHIA_WM_POLICY_CHECKPOINT", checkpoint.join("current"));
            if !private {
                command.env("SOPHIA_WM_9P_SOCKET", &socket);
            }
        }
        // A private stream requests no Unix socket grant.
        let role = private.then(|| UnixStream::pair().unwrap());
        let mut args = SpawnArgs::new().fd(channel.as_fd());
        if let Some((_, client)) = &role {
            command.env("PROBE_ROLE_FD", client.as_raw_fd().to_string());
            args = args.fd(client.as_fd());
        }
        let mut child = cage
            .spawn_with(&mut command, &args)
            .unwrap_or_else(|e| panic!("{e:#}"));
        drop(channel);
        let mut server = role.map(|(server, _)| server);
        if let Some(server) = &mut server {
            server
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            server.write_all(b"R").unwrap();
        }
        let mut reply = [0; 6];
        owner.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"READY\n");
        if let Some(stream) = &mut server {
            let mut response = [0; 4];
            stream.read_exact(&mut response).unwrap();
            assert_eq!(&response, b"ROLE");
        }
        if let Some((listener, excluded)) = &listener {
            assert_eq!(
                excluded.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            assert_eq!(std::fs::read(&candidate).unwrap(), b"candidate");
            assert!(!checkpoint.join("current.tmp").exists());
            if private {
                assert_eq!(
                    listener.accept().unwrap_err().kind(),
                    std::io::ErrorKind::WouldBlock
                );
            } else {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_nonblocking(true).unwrap();
                let mut record = [0; 9];
                stream.read_exact(&mut record).unwrap();
                assert_eq!(&record, b"candidate");
            }
            assert_eq!(
                std::fs::read(checkpoint.join("current")).unwrap(),
                b"candidate"
            );
            std::fs::remove_file(checkpoint.join("current")).unwrap();
        }
        assert_eq!(fcntl_getfd(&sentinel).unwrap(), FdFlags::empty());
        let program = child.program_id().expect("live program identity");
        eprintln!("stop={stop} child={} program={program}", child.id());
        if stop {
            child.kill().unwrap();
        } else {
            owner.write_all(b"Q").unwrap();
        }
        let status = child.wait().unwrap();
        assert_eq!(status.success(), !stop);
        let receipt = child.receipt().expect("launch receipt");
        eprintln!("backend={:?}", receipt.backend);
        assert!(receipt.enforced_as_written);
        drop(child);
        assert_eq!(owner.read(&mut reply).unwrap(), 0);
        if let Some(stream) = &mut server {
            assert_eq!(stream.read(&mut reply).unwrap(), 0);
        }
    }
}
