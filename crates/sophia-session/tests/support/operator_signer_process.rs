//! The protected signer gets one directory and an inherited control socket.
//! Only the separate provisioner mounts the directory writable.
use super::*;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::DirBuilderExt;

const STORE: &str = "/tmp/assistant";
pub(super) const BINARY: &str = "/tmp/signer";

pub(super) fn spawn(provision: bool, stdin: OwnedFd) -> std::process::Child {
    let module = module_path!().split_once("::").unwrap().1;
    let mounts = [if provision { "--rw" } else { "--ro" }, STORE, STORE];
    let mut cmd = if !provision && std::env::var_os("TEST_SIGNER").is_some() {
        let mut sandbox = checkpoint_sandbox("signer", &mounts);
        sandbox.args(["--ro", BINARY, BINARY, "--chdir", STORE, "--", BINARY]);
        sandbox
    } else {
        checkpoint_command_with_mounts(&format!("{module}::signer_child"), &mounts)
    };
    cmd.stdin(stdin);
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut cmd);
    cmd.spawn().unwrap()
}

pub(super) fn provision() -> [u8; 32] {
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(STORE)
        .unwrap();
    if std::env::var_os("TEST_SIGNER").is_some() {
        let mut cmd = checkpoint_sandbox("signer", &["--rw", STORE, STORE]);
        cmd.args([
            "--ro",
            BINARY,
            BINARY,
            "--chdir",
            STORE,
            "--",
            BINARY,
            "--provision",
        ]);
        sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut cmd);
        let first = cmd.output().unwrap();
        assert!(first.status.success());
        let again = cmd.output().unwrap();
        assert!(!again.status.success() && again.stdout.is_empty());
        let line = std::str::from_utf8(&first.stdout).unwrap();
        return sophia_factotum::operator::enrollment_key(line.strip_suffix('\n').unwrap())
            .unwrap();
    }
    let (owner, child) = UnixStream::pair().unwrap();
    let mut child = spawn(true, child.into());
    let key = read(&mut bounded(owner));
    assert!(child.wait().unwrap().success());
    key
}

pub(super) fn attach(
    custodian: &mut CheckpointCustodian,
    source: EnrollmentSource,
) -> (std::process::Child, SignerControl) {
    use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
    let (owner, child) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let child = spawn(false, child);
    let control = custodian
        .attach_assistant(
            NonZeroU64::new(u64::from(AGENT)).unwrap(),
            source,
            owner,
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
    (child, control)
}

#[test]
#[ignore = "private signer started by the test launcher"]
fn signer_child() {
    use rustix::net::{SocketType, sockopt};
    assert_eq!(rustix::fs::statfs(STORE).unwrap().f_type, 0x0102_1994);
    assert!(!std::path::Path::new("/tmp/selection").exists());
    assert!(!std::path::Path::new("/tmp/policies").exists());
    let dir = File::open(STORE).unwrap();
    let owner = std::io::stdin().as_fd().try_clone_to_owned().unwrap();
    if sockopt::socket_type(&owner).unwrap() == SocketType::STREAM {
        let line = AssistantKey::provision(&dir).unwrap();
        UnixStream::from(owner)
            .write_all(&sophia_factotum::operator::enrollment_key(&line).unwrap())
            .unwrap();
        return;
    }
    assert!(
        File::options()
            .write(true)
            .open("/tmp/assistant/identity")
            .is_err()
    );
    AssistantKey::load(&dir)
        .unwrap()
        .serve(owner, Instant::now() + Duration::from_secs(10))
        .unwrap();
}
