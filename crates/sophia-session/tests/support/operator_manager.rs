//! Manager and launcher are separate namespace-root processes. Substitute
//! only the Session command that would need a PAM login and native devices.
use super::*;
use rustix::net::{RecvFlags, SendFlags, recv, send};

#[test]
#[ignore = "requires the standalone Assistant signer and requester"]
fn managed_executables() {
    run_launcher("manager::login_manager");
}

#[test]
#[ignore = "requires the standalone Assistant signer and requester"]
fn button_executables() {
    run_launcher("manager::button_manager");
}

#[test]
#[ignore = "requires the standalone Assistant signer and single-action requester"]
fn action_executables() {
    run_launcher("manager::action_manager");
}

#[test]
#[ignore = "child of the disposable manager"]
fn login_parent() {
    if std::env::var_os("TEST_MASKED").is_some() {
        use std::os::unix::fs::MetadataExt;
        for path in ["/tmp/assistant", "/tmp/policies", "/tmp/receipts"] {
            let root = std::fs::metadata(path).unwrap();
            assert_eq!(root.mode() & 0o777, 0);
            assert_ne!(root.dev(), std::fs::metadata("/tmp").unwrap().dev());
        }
        assert!(File::open("/tmp/assistant/identity").is_err());
    }
    let name = module_path!().split_once("::").unwrap().1;
    let parent = name.strip_suffix("::manager").unwrap();
    let seat = checkpoint_command_with_mounts(
        &format!("{parent}::registered_session"),
        &[
            "--setenv",
            "TEST_MANAGER_LOSS",
            "1",
            "--setenv",
            "TEST_BUTTON",
            &std::env::var("TEST_BUTTON").unwrap(),
            "--setenv",
            "TEST_ACTION",
            &std::env::var("TEST_ACTION").unwrap(),
        ],
    );
    AssistantLogin::with_test_seat(io::stdin().as_fd().try_clone_to_owned().unwrap(), seat)
        .unwrap();
}

fn expect(fd: &OwnedFd, status: u8) {
    let mut reply = [0; 2];
    assert_eq!(recv(fd, &mut reply[..], RecvFlags::empty()).unwrap().0, 1);
    assert_eq!(reply[0], status);
}

#[test]
#[ignore = "private manager in a disposable root"]
fn login_manager() {
    run_manager(false, false);
}

#[test]
#[ignore = "private manager in a disposable root"]
fn button_manager() {
    run_manager(true, false);
}

#[test]
#[ignore = "single-action requester in a disposable root"]
fn action_manager() {
    run_manager(true, true);
}

fn run_manager(button: bool, action: bool) {
    let (policies, receipts) = presenter::roots();
    let public = isolated::provision();
    let mut hash = Sha256::new();
    io::copy(&mut File::open(PROGRAM).unwrap(), &mut hash).unwrap();
    let digest: [u8; 32] = hash.finalize().into();
    let mut profile = serde_json::json!({
        "version":1, "uid":1, "gid":1, "user":"trial",
        "owner":1, "authority":1, "session":"/test", "args":[], "environment":[],
        "agent":77, "principal":77, "audience":2, "program":PROGRAM, "sha256":digest
    });
    if button {
        profile["button_lease_ms"] = serde_json::json!(10_000);
    }
    let profile = selection::stored(&serde_json::to_vec(&profile).unwrap());
    std::fs::rename("selection", "profile").unwrap();
    let mut chosen = selection::selection(public);
    chosen["consent"] = serde_json::json!("AlwaysAllowWhileUnlocked");
    let selection = selection::stored(&serde_json::to_vec(&chosen).unwrap());
    let keyboard = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
    for mode in [1, 2] {
        let module = module_path!().split_once("::").unwrap().1;
        let mut parent = Command::new("/test");
        parent.args([
            "--ignored",
            "--exact",
            &format!("{module}::login_parent"),
            "--nocapture",
        ]);
        parent.env("TEST_BUTTON", if button { "1" } else { "0" });
        parent.env("TEST_ACTION", if action { "1" } else { "0" });
        if button && mode == 1 {
            parent.env("TEST_MASKED", "1");
            AssistantSupervisor::test_login(
                std::path::Path::new(isolated::BINARY),
                parent,
                keyboard.try_clone().unwrap().into(),
            )
            .unwrap();
            assert!(File::open("/tmp/assistant/identity").is_ok());
            if action {
                return;
            }
            continue;
        }
        let (manager, child) = pair();
        let (control, signer) = pair();
        let mut signer = isolated::spawn(false, signer);
        let (stopped, signal) = UnixStream::pair().unwrap();
        parent.stdin(child).stderr(OwnedFd::from(signal));
        let mut launcher = parent.spawn().unwrap();
        drop(parent);
        let mut header = *b"SOPHLM01_";
        header[8] = mode;
        handoff::send(
            &manager,
            &header,
            &[
                profile.as_fd(),
                policies.as_fd(),
                receipts.as_fd(),
                keyboard.as_fd(),
            ],
        );
        header[5] = b'S';
        let mut fds = vec![control.as_fd()];
        if mode == 1 {
            fds.push(selection.as_fd());
        }
        handoff::send(&manager, &header, &fds);
        drop(control);
        expect(&manager, b'R');
        let mut sequence = 0_u64;
        let mut issue = |kind, lease: u64, status| {
            sequence += 1;
            let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
            let ns = t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64;
            let until = ns
                + if status == b'N' {
                    500_000_000
                } else {
                    5_000_000_000
                };
            let mut packet = vec![kind];
            for n in [sequence, lease, until] {
                packet.extend(n.to_le_bytes());
            }
            assert_eq!(send(&manager, &packet, SendFlags::NOSIGNAL).unwrap(), 25);
            expect(&manager, status);
        };
        let mut stopped = bounded(stopped);
        if !button {
            if mode == 1 {
                issue(1, 0, b'Y');
                issue(4, 10_000, b'Y');
                assert_eq!(read::<1>(&mut stopped), *b"!");
                issue(4, 10_000, b'N');
            } else {
                issue(2, 10_000, b'N');
                issue(3, 0, b'Y');
            }
            issue(2, 10_000, b'Y');
        }
        if mode == 2 {
            assert_eq!(read::<1>(&mut stopped), *b"!");
            drop(manager);
        }
        assert!(launcher.wait().unwrap().success());
        assert!(signer.wait().unwrap().success());
    }
}
