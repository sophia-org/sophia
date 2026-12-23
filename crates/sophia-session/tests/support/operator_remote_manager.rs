//! Real protected handoff, in the subordinate UID namespace only. Separate
//! processes own the manager, launcher, Session, SSH relay and device.
use super::*;
use rustix::{
    fs::{Mode, OFlags, open},
    net::{AddressFamily, SocketFlags, SocketType, socketpair},
};
use ssh_key::{
    LineEnding, PrivateKey,
    private::{Ed25519Keypair, KeypairData},
};
use std::{
    fs::{self, OpenOptions},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, OpenOptionsExt},
    },
    process::Child,
};

fn write(name: &str, data: &[u8]) {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(name)
        .unwrap()
        .write_all(data)
        .unwrap();
}

fn launcher(mode: u8, transport: UnixStream, invalid: &str) -> (OwnedFd, Child) {
    let (parent, child) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let node = open(
        "/tmp",
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .unwrap();
    let profile = File::open(if invalid == "profile" { "bad" } else { "login" }).unwrap();
    let policies = File::open("policy").unwrap();
    let receipts = File::open("receipts").unwrap();
    let relay = File::open("relay-profile").unwrap();
    let host = File::open("test-host").unwrap();
    let mut header = *b"SOPHRM01E";
    header[8] = mode;
    send_files(
        &parent,
        &header,
        &[
            profile.as_fd(),
            policies.as_fd(),
            receipts.as_fd(),
            node.as_fd(),
        ],
    )
    .unwrap();
    let mut second = *b"SOPHRT01E";
    second[8] = if invalid == "purpose" { b'A' } else { mode };
    send_files(
        &parent,
        &second,
        &[relay.as_fd(), host.as_fd(), transport.as_fd()],
    )
    .unwrap();
    if invalid == "extra" {
        send_files(&parent, &second, &[transport.as_fd()]).unwrap();
    }
    let path = module_path!().split_once("::").unwrap().1;
    let manager = Command::new("/session")
        .args([
            "--ignored",
            "--exact",
            "--nocapture",
            &format!("{path}::launch_child"),
        ])
        .stdin(child)
        .env("REFUSE", invalid)
        .spawn()
        .unwrap();
    (parent, manager)
}

#[test]
#[ignore = "private registration launcher child"]
fn launch_child() {
    let case = std::env::var("REFUSE").unwrap();
    let reject = !matches!(case.as_str(), "" | "interrupt");
    let result = launch(io::stdin().as_fd().try_clone_to_owned().unwrap(), |p| {
        assert!(
            !reject,
            "bad registration {case} reached launch preparation"
        );
        let session = session_command(p)?;
        assert_eq!(session.get_program(), "/sophia");
        assert_eq!(session.get_args().next().unwrap(), "_remote-session");
        // No login1, PAM login or native devices. The actual custodian gives
        // its handoff to the simulated display owner under the desktop UID.
        let mut child = Command::new("/session");
        child
            .uid(p.uid)
            .gid(p.gid)
            .env_clear()
            .env("TMPDIR", "/session-tmp")
            .env("CASE", &case)
            .args([
                "--exact",
                "--ignored",
                "--nocapture",
                "live_session::remote_login::tests::remote_as_desktop",
            ]);
        sophia_linux_peer::bind_service_on_exec(&mut child);
        Ok(child)
    });
    if reject {
        assert!(result.is_err());
    } else {
        result.unwrap();
    }
}

#[test]
#[ignore = "run only by tools/check_operator_relay.sh"]
fn registered_logins() {
    assert!(process::getuid().is_root());
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    assert_eq!(
        fs::read("/etc/pam.d/sophia-lock").unwrap(),
        b"auth required pam_deny.so\n"
    );
    fs::write("pam/sophia-remote", "auth required pam_permit.so\n").unwrap();
    for name in ["policy", "receipts"] {
        fs::DirBuilder::new().mode(0o700).create(name).unwrap();
    }
    let host = PrivateKey::new(
        KeypairData::Ed25519(Ed25519Keypair::from_seed(&[3; 32])),
        "",
    )
    .unwrap();
    let host_hash = Sha256::digest(host.public_key().to_bytes().unwrap());
    let program_hash = Sha256::digest(fs::read("/relay").unwrap());
    write(
        "test-host",
        host.to_openssh(LineEnding::LF).unwrap().as_bytes(),
    );
    write("relay-profile", &serde_json::to_vec(&serde_json::json!({
        "version": 1, "uid": 11, "gid": 11, "program": "/relay", "sha256": program_hash.as_slice(),
        "device_key": Ed25519Keypair::from_seed(&[42;32]).public.0, "host_key_sha256": host_hash.as_slice(),
    })).unwrap());
    let expires = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 600;
    let mut profile = serde_json::json!({
        "version":1, "uid":12, "gid":12, "user":"fixture", "owner":7, "authority":12,
        "args":[], "environment":[], "device":42, "expires_unix":expires, "lease_ms":10000,
    });
    write("login", &serde_json::to_vec(&profile).unwrap());
    profile["unchecked"] = true.into();
    write("bad", &serde_json::to_vec(&profile).unwrap());
    for bad in ["purpose", "extra", "profile"] {
        let (transport, _client) = UnixStream::pair().unwrap();
        let (_peer, mut child) = launcher(b'E', transport, bad);
        assert!(child.wait().unwrap().success());
        assert_eq!(fs::read_dir("policy").unwrap().count(), 0);
    }
    let (first, enrollment) = UnixStream::pair().unwrap();
    let (second, admission) = UnixStream::pair().unwrap();
    let (frames, out) = UnixStream::pair().unwrap();
    let (input, events) = UnixStream::pair().unwrap();
    let mut cmd = Command::new("/operator");
    cmd.args(["operator", "1", "enroll,admit", &expires.to_string()])
        .env("ENROLL_TRANSPORT", enrollment.as_raw_fd().to_string())
        .env("ADMIT_TRANSPORT", admission.as_raw_fd().to_string())
        .env("REMOTE_DESKTOP", "1")
        .env("SOPHIA_TEST_REGISTERED", "1")
        .env("TMPDIR", "/device-tmp")
        .uid(13)
        .gid(13)
        .stdin(OwnedFd::from(out))
        .stdout(OwnedFd::from(events));
    sophia_linux_peer::inherit_launch_fds_on_exec(
        &mut cmd,
        enrollment.into(),
        Some(admission.into()),
    )
    .unwrap();
    let mut device = cmd.spawn().unwrap();
    drop(cmd);
    let (_manager, mut enroll) = launcher(b'E', first, "");
    assert!(enroll.wait().unwrap().success());
    // A seat change after the review starts must end it before SSH.
    let (unused, mut probe) = UnixStream::pair().unwrap();
    let (_manager, mut review) = launcher(b'A', unused, "interrupt");
    assert!(review.wait().unwrap().success());
    assert_eq!(probe.read(&mut [0]).unwrap(), 0);
    let (_manager, mut admit) = launcher(b'A', second, "");
    for (role, stream) in [("observe", &frames), ("keys", &input)] {
        let result = Command::new(format!("/{role}"))
            .env_clear()
            .uid(13)
            .gid(13)
            .arg(role)
            .stdin(OwnedFd::from(stream.try_clone().unwrap()))
            .output()
            .unwrap();
        assert!(result.status.success(), "{role}: {:?}", result.stderr);
        assert_eq!(
            result.stdout,
            format!("desktop_peer {role} pass\n").as_bytes()
        );
    }
    drop((frames, input));
    assert!(device.wait().unwrap().success());
    assert!(admit.wait().unwrap().success());
    assert_eq!(
        fs::metadata("receipts/remote-7-12/receipt").unwrap().len(),
        32
    );
    eprintln!("protected relay registered passed");
}
