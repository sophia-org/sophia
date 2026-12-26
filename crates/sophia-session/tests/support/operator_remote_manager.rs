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

fn login_profile(expires: u64) -> serde_json::Value {
    serde_json::json!({
        "version":1, "uid":12, "gid":12, "user":"fixture", "owner":7, "authority":12,
        "args":[], "environment":[], "device":71, "expires_unix":expires, "lease_ms":10000,
    })
}

fn relay_profile(device: [u8; 32], host: &[u8], program: &[u8]) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "version": 1, "uid": 11, "gid": 11, "program": "/relay", "sha256": program,
        "device_key": device, "host_key_sha256": host,
    }))
    .unwrap()
}

#[test]
#[ignore = "private manager receiver, the registration directory must be masked"]
fn masked_child() {
    let socket = io::stdin().as_fd().try_clone_to_owned().unwrap();
    control::check_parent(&socket).unwrap();
    let guard = sophia_linux_peer::socket_peer_pidfd(socket.as_fd()).unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    let ([profile, policies, receipts, keyboard], mode) =
        control::packet(&socket, &guard, end, b"SOPHRM01").unwrap();
    let ([relay, host, carrier], intent) =
        control::packet(&socket, &guard, end, b"SOPHRT01").unwrap();
    assert_eq!(mode, intent);
    assert_eq!([mode], std::env::var("MODE").unwrap().as_bytes());
    assert!(owner::quiet(&socket));
    for (fd, name, expected) in [
        (
            profile,
            "profile",
            login_profile(4_102_444_800).to_string().into_bytes(),
        ),
        (relay, "relay", relay_profile([1; 32], &[2; 32], &[3; 32])),
        (host, "host", b"host".to_vec()),
    ] {
        let mut data = Vec::new();
        File::from(fd).read_to_end(&mut data).unwrap();
        assert_eq!(data, expected);
        assert!(File::open(format!("/installed/{name}")).is_err());
    }
    protected_pair(&policies.into(), &receipts.into()).unwrap();
    keyboard_directory(&keyboard.into()).unwrap();
    UnixStream::from(carrier).write_all(&[mode]).unwrap();
}

#[test]
#[ignore = "tools/check_operator_relay.sh supplies an empty private root"]
fn installed_manager() {
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/installed")
    );
    let root = installed_state().unwrap();
    for name in ["policies", "receipts"] {
        fs::DirBuilder::new().mode(0o700).create(name).unwrap();
    }
    write("host", b"host");
    let login = login_profile(4_102_444_800).to_string();
    write("profile", login.as_bytes());
    write("relay", &relay_profile([1; 32], &[2; 32], &[3; 32]));
    let run = |mode| {
        let key = open(
            "/tmp",
            OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .unwrap();
        let path = module_path!().split_once("::").unwrap().1;
        let mut child = Command::new("/session");
        child
            .current_dir("/")
            .env_clear()
            .env("MODE", char::from(mode).to_string())
            .args([
                "--exact",
                "--ignored",
                "--nocapture",
                &format!("{path}::masked_child"),
            ]);
        manager::transfer(&root, mode, key.into(), child)
    };
    let policy = "remote.kdl";
    let enabled = b"schema 1\nremote-access enabled=#true\n";
    write(policy, enabled);
    let admin = |mode| run_remote_manager(mode, File::open(".").unwrap());
    assert!(
        admin("--check-enabled").is_err(),
        "missing revocation directory"
    );
    fs::DirBuilder::new()
        .mode(0o700)
        .create("receipts/revoked")
        .unwrap();
    fs::write("profile", login_profile(1).to_string()).unwrap();
    assert!(
        admin("--check-enabled").is_err(),
        "expired before local PAM"
    );
    fs::write("profile", &login).unwrap();
    admin("--check-enabled").unwrap();
    assert!(run(b'E').is_err(), "accepted a missing carrier");
    let listener = UnixListener::bind("transport").unwrap();
    fs::set_permissions("transport", fs::Permissions::from_mode(0o666)).unwrap();
    assert!(run(b'E').is_err(), "accepted a shared carrier");
    fs::set_permissions("transport", fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_file(policy).unwrap();
    for mode in b"EA" {
        assert!(run(*mode).is_err(), "missing remote policy");
    }
    write(policy, b"schema 1\nremote-access enabled=#false\n");
    assert!(run(b'E').is_err(), "disabled enrollment");
    assert!(run(b'A').is_err(), "disabled admission");
    fs::write(policy, [enabled.as_slice(), &[b' '; 4096]].concat()).unwrap();
    assert!(run(b'A').is_err(), "oversized policy");
    fs::write(policy, enabled).unwrap();
    fs::set_permissions(policy, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(run(b'A').is_err(), "unprotected policy");
    fs::set_permissions(policy, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(policy, "moved-policy").unwrap();
    std::os::unix::fs::symlink("moved-policy", policy).unwrap();
    assert!(run(b'A').is_err(), "indirect policy");
    fs::remove_file(policy).unwrap();
    fs::rename("moved-policy", policy).unwrap();
    listener.set_nonblocking(true).unwrap();
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    listener.set_nonblocking(false).unwrap();
    for mode in b"EA" {
        run(*mode).unwrap();
        let mut wire = listener.accept().unwrap().0;
        let mut data = vec![];
        wire.read_to_end(&mut data).unwrap();
        assert_eq!(data, [*mode]);
    }
    fs::rename("host", "moved").unwrap();
    std::os::unix::fs::symlink("moved", "host").unwrap();
    assert!(run(b'A').is_err(), "followed an indirect key");
    fs::remove_file("host").unwrap();
    fs::rename("moved", "host").unwrap();
    admin("--check-enabled").unwrap();
    assert!(admin("--revoke-agent").is_err());
    fs::write(policy, b"schema 1\nremote-access enabled=#false\n").unwrap();
    admin("--revoke-device").unwrap();
    admin("--revoke-device").unwrap();
    assert_eq!(fs::read_dir("receipts/revoked").unwrap().count(), 1);
    let record = format!("receipts/revoked/{:x}", Sha256::digest([1; 32]));
    fs::set_permissions(&record, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(admin("--revoke-device").is_err(), "unprotected record");
    fs::write(policy, enabled).unwrap();
    assert!(admin("--check-enabled").is_err());
    fs::set_permissions(&record, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(run(b'A').is_err(), "restoring policy revived a revoked key");
    assert!(run(b'E').is_err(), "could re-enroll a revoked key");
    fs::write("relay", relay_profile([4; 32], &[2; 32], &[3; 32])).unwrap();
    admin("--check-enabled").unwrap();
    let mut pair = login_profile(4_102_444_800);
    pair["version"] = 2.into();
    pair["agent"] = serde_json::json!({
        "id": 19, "key": vec![1; 32], "app": 77, "namespace": 2, "audience": 9, "sha256": vec![8; 32]
    });
    fs::write("profile", pair.to_string()).unwrap();
    assert!(
        admin("--check-enabled").is_err(),
        "revoked device became agent"
    );
    pair["agent"]["key"] = serde_json::json!(vec![5; 32]);
    fs::write("profile", pair.to_string()).unwrap();
    admin("--check-enabled").unwrap();
    admin("--revoke-agent").unwrap();
    assert!(admin("--check-enabled").is_err());
    assert_eq!(fs::read_dir("receipts/revoked").unwrap().count(), 2);
    eprintln!("protected relay manager passed");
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
    let reject = !matches!(
        case.as_str(),
        "" | "interrupt" | "disconnect" | "lost-launcher" | "revoke-review"
    );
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
        sophia_linux_peer::bind_login_on_exec(&mut child);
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
    for name in ["policy", "receipts", "receipts/revoked"] {
        fs::DirBuilder::new().mode(0o700).create(name).unwrap();
    }
    // Only the separate device UID has its fresh private key.
    assert!(
        Command::new("/usr/bin/ssh-keygen")
            .args([
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-f",
                "/device-tmp/identity"
            ])
            .env_clear()
            .uid(13)
            .gid(13)
            .status()
            .unwrap()
            .success()
    );
    let public =
        ssh_key::PublicKey::read_openssh_file(std::path::Path::new("/device-tmp/identity.pub"))
            .unwrap();
    let device_key = public.key_data().ed25519().unwrap().0;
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
    write(
        "relay-profile",
        &relay_profile(device_key, &host_hash, &program_hash),
    );
    let expires = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 600;
    let mut profile = login_profile(expires);
    write("login", &serde_json::to_vec(&profile).unwrap());
    profile["unchecked"] = true.into();
    write("bad", &serde_json::to_vec(&profile).unwrap());
    for bad in ["purpose", "extra", "profile"] {
        let (transport, _client) = UnixStream::pair().unwrap();
        let (_peer, mut child) = launcher(b'E', transport, bad);
        assert!(child.wait().unwrap().success());
        assert_eq!(fs::read_dir("policy").unwrap().count(), 0);
    }
    let device = |transport: UnixStream, streams: Option<(UnixStream, UnixStream, UnixStream)>| {
        let mut cmd = Command::new("/device-client");
        cmd.env_clear().uid(13).gid(13).args([
            if streams.is_some() { "admit" } else { "enroll" },
            "/device-tmp/identity",
            &format!("{host_hash:x}"),
            "71",
            &expires.to_string(),
            &transport.as_raw_fd().to_string(),
        ]);
        let prompt = streams.map(|(out, events, ui)| {
            cmd.arg("10000")
                .arg(ui.as_raw_fd().to_string())
                .stdin(OwnedFd::from(out))
                .stdout(OwnedFd::from(events));
            ui.into()
        });
        sophia_linux_peer::inherit_launch_fds_on_exec(&mut cmd, transport.into(), prompt).unwrap();
        cmd.spawn().unwrap()
    };
    let (first, enrollment) = UnixStream::pair().unwrap();
    let mut enrolling = device(enrollment, None);
    let (_manager, mut enroll) = launcher(b'E', first, "");
    assert!(enrolling.wait().unwrap().success());
    assert!(enroll.wait().unwrap().success());
    // A seat change after the review starts must end it before SSH.
    let (unused, mut probe) = UnixStream::pair().unwrap();
    let (_manager, mut review) = launcher(b'A', unused, "interrupt");
    assert!(review.wait().unwrap().success());
    assert_eq!(probe.read(&mut [0]).unwrap(), 0);
    // Lose SSH after the prompt, with the verifier still waiting for a person.
    {
        let (wire, carrier) = UnixStream::pair().unwrap();
        let (_frames, out) = UnixStream::pair().unwrap();
        let (_input, events) = UnixStream::pair().unwrap();
        let (mut verifier, ui) = UnixStream::pair().unwrap();
        let mut pending = device(carrier, Some((out, events, ui)));
        let (_manager, mut session) = launcher(b'A', wire.try_clone().unwrap(), "disconnect");
        verifier
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = [0; 33];
        verifier.read_exact(&mut request).unwrap();
        assert_eq!(request[0], b'P');
        wire.shutdown(std::net::Shutdown::Both).unwrap();
        verifier
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        assert_eq!(verifier.read(&mut [0]).unwrap(), 0);
        assert!(!pending.wait().unwrap().success());
        assert!(session.wait().unwrap().success());
    }
    let (second, admission) = UnixStream::pair().unwrap();
    let (frames, out) = UnixStream::pair().unwrap();
    let (input, events) = UnixStream::pair().unwrap();
    let (mut verifier, ui) = UnixStream::pair().unwrap();
    let mut device = device(admission, Some((out, events, ui)));
    let (_manager, mut admit) = launcher(b'A', second, "");
    verifier
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut prompt = [0; 33];
    verifier.read_exact(&mut prompt).unwrap();
    assert_eq!(prompt[0], b'P');
    assert_ne!(prompt[1..], [0; 32]);
    verifier.write_all(&prompt[1..]).unwrap();
    verifier.write_all(b"\x07\x00fixture").unwrap();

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
    // End a visible review before SSH, first with the key still valid.
    for case in ["lost-launcher", "revoke-review"] {
        let (wire, mut device) = UnixStream::pair().unwrap();
        let (manager, mut review) = launcher(b'A', wire, case);
        let end = Instant::now() + Duration::from_secs(3);
        let shown = std::path::Path::new("/session-tmp").join(case);
        while !shown.exists() {
            assert!(Instant::now() < end, "{case} never reached review");
            std::thread::sleep(Duration::from_millis(5));
        }
        if case == "lost-launcher" {
            // The launcher closes its control stream when the manager goes away.
            drop(manager);
        } else {
            revocation::retire(&File::open("receipts").unwrap(), device_key).unwrap();
        }
        device
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        assert_eq!(device.read(&mut [0]).unwrap(), 0, "SSH started in {case}");
        assert!(review.wait().unwrap().success(), "{case}");
    }
    for mode in b"EA" {
        let (wire, _peer) = UnixStream::pair().unwrap();
        let (_manager, mut blocked) = launcher(*mode, wire, "retired");
        assert!(blocked.wait().unwrap().success());
    }
    eprintln!("protected relay registered passed");
}
