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
#[ignore = "requires the standalone Assistant signer and focus agent"]
fn focus_executables() {
    run_launcher("manager::focus_manager");
}

#[test]
#[ignore = "requires the standalone Assistant signer and focus agent"]
fn withdrawal_executables() {
    run_launcher("manager::withdrawal_manager");
}

#[test]
#[ignore = "requires the standalone Assistant signer and takeover agent"]
fn takeover_executables() {
    run_launcher("manager::takeover_manager");
}

#[test]
#[ignore = "requires the standalone Assistant signer and demo agent"]
fn demo_executables() {
    run_launcher("manager::demo_manager");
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
            "TEST_SKIP_ENROLLMENT",
            &std::env::var("TEST_SKIP_ENROLLMENT").unwrap(),
            "--setenv",
            "TEST_BUTTON",
            &std::env::var("TEST_BUTTON").unwrap(),
            "--setenv",
            "TEST_ACTION",
            &std::env::var("TEST_ACTION").unwrap(),
            "--setenv",
            "TEST_FOCUS",
            &std::env::var("TEST_FOCUS").unwrap(),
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
    run_manager(false, Requester::Fixture);
}

#[test]
#[ignore = "private manager in a disposable root"]
fn button_manager() {
    run_manager(true, Requester::Fixture);
}

#[test]
#[ignore = "single-action requester in a disposable root"]
fn action_manager() {
    run_manager(true, Requester::Action);
}

#[test]
#[ignore = "focus agent in a disposable root"]
fn focus_manager() {
    run_manager(true, Requester::Focus);
}

#[test]
#[ignore = "attended focus check in a disposable root"]
fn withdrawal_manager() {
    run_manager(true, Requester::Withdrawal);
}

#[test]
#[ignore = "active Pause in a disposable root"]
fn takeover_manager() {
    run_manager(true, Requester::Takeover);
}

#[test]
#[ignore = "demo agent in a disposable root"]
fn demo_manager() {
    run_manager(true, Requester::Demo);
}

enum Requester {
    Demo,
    Fixture,
    Action,
    Focus,
    Withdrawal,
    Takeover,
}

fn run_manager(button: bool, client: Requester) {
    let focus = matches!(
        client,
        Requester::Focus | Requester::Withdrawal | Requester::Takeover
    );
    let demo = matches!(client, Requester::Demo);
    let action = !demo && !matches!(client, Requester::Fixture);
    let _roots = presenter::roots();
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
    let _profile = selection::stored(&serde_json::to_vec(&profile).unwrap());
    std::fs::rename("selection", "profile").unwrap();
    let mut chosen = selection::selection(public);
    chosen["inspection"] = serde_json::json!(focus);
    chosen["consent"] = serde_json::json!("AlwaysAllowWhileUnlocked");
    if demo {
        chosen["commands"] = serde_json::json!([]);
        chosen["consent"] = serde_json::json!("AskEveryTime");
        chosen["demo"] =
            serde_json::json!({"recipe": "demo", "size": [100, 100], "click": [30, 60]});
    }
    let _selection = selection::stored(&serde_json::to_vec(&chosen).unwrap());
    let keyboard = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
    let resume = if button {
        "--resume-pending"
    } else {
        "--resume"
    };
    // Action clients also restart with an enrolled, unchanged catalog.
    let rounds: &[(&str, &str)] = if demo {
        &[("--create", "demo"), (resume, "demo-again")]
    } else if matches!(client, Requester::Takeover) {
        &[
            ("--create", "1"),
            (resume, "takeover"),
            (resume, "withdrawn"),
        ]
    } else if matches!(client, Requester::Withdrawal) {
        &[
            ("--create", "1"),
            (resume, "withdraw"),
            (resume, "withdrawn"),
        ]
    } else if action {
        &[("--create", "1"), (resume, "1"), (resume, "restart")]
    } else {
        &[("--create", "0"), (resume, "0")]
    };
    for &(mode, action_mode) in rounds {
        let module = module_path!().split_once("::").unwrap().1;
        let mut parent = Command::new("/test");
        parent.args([
            "--ignored",
            "--exact",
            &format!("{module}::login_parent"),
            "--nocapture",
        ]);
        parent.env(
            "TEST_SKIP_ENROLLMENT",
            if action && mode == "--create" {
                "1"
            } else {
                "0"
            },
        );
        parent.env("TEST_BUTTON", if button { "1" } else { "0" });
        parent.env("TEST_ACTION", action_mode);
        parent.env("TEST_FOCUS", if focus { "1" } else { "0" });
        parent.env("TEST_MASKED", "1");
        let (stopped, signal) = UnixStream::pair().unwrap();
        if !button {
            parent.stderr(OwnedFd::from(signal));
        }
        let (receive, reply) = pair();
        let keyboard = keyboard.try_clone().unwrap();
        let supervisor = std::thread::spawn(move || {
            AssistantSupervisor::test_login(
                std::path::Path::new(isolated::BINARY),
                parent,
                keyboard.into(),
                (!button).then_some(reply),
                mode,
            )
        });
        if button {
            supervisor.join().unwrap().unwrap();
            assert!(File::open("/tmp/assistant/identity").is_ok());
            continue;
        }
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let mut fds = [PollFd::new(&receive, PollFlags::IN)];
        let timeout = Timespec {
            tv_sec: 15,
            tv_nsec: 0,
        };
        assert_eq!(poll(&mut fds, Some(&timeout)).unwrap(), 1);
        let mut ready = [0];
        let rights = sophia_linux_peer::receive_rights(receive.as_fd(), &mut ready).unwrap();
        assert_eq!((ready, rights.bytes, rights.count), (*b"R", 1, 1));
        let manager = rights.descriptors.into_iter().flatten().next().unwrap();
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
        if mode == "--create" {
            issue(1, 0, b'Y');
            issue(4, 10_000, b'Y');
            assert_eq!(read::<1>(&mut stopped), *b"!");
            issue(4, 10_000, b'N');
        } else {
            issue(2, 10_000, b'N');
            issue(3, 0, b'Y');
        }
        issue(2, 10_000, b'Y');
        if mode == "--resume" {
            assert_eq!(read::<1>(&mut stopped), *b"!");
            drop(manager);
        }
        supervisor.join().unwrap().unwrap();
    }
}
