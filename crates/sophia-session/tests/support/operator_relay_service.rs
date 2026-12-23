//! Four identities in a private user namespace. Only the test launcher
//! has the host file. No remote shell, network, login or live keys.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    os::unix::{fs::OpenOptionsExt, process::CommandExt},
    process::Command,
};

fn private(name: &str, bytes: &[u8]) -> File {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(name)
        .unwrap();
    file.write_all(bytes).unwrap();
    File::open(name).unwrap()
}

#[test]
#[ignore = "child of the protected relay launcher"]
fn receive_as_desktop() {
    assert!(File::open("host").is_err());
    assert!(File::open("registration").is_err());
    let mode = std::env::var("CASE").unwrap();
    let socket = io::stdin().as_fd().try_clone_to_owned().unwrap();
    let end = Instant::now() + Duration::from_secs(4);
    let purpose = if mode == "enroll" || mode == "purpose" {
        Purpose::Enroll
    } else {
        Purpose::Admit
    };
    let result = RelayProcess::receive(socket, purpose, end);
    if matches!(mode.as_str(), "device" | "host" | "purpose" | "desktop") {
        assert!(result.is_err());
        return;
    }
    let (_peer, mut owner, _control) = result.unwrap();
    owner.write_all(&[7; 88]).unwrap();
    let mut proof = [0; 5];
    owner.read_exact(&mut proof).unwrap();
    assert_eq!(proof, [1, 0, 0, 0, 7]);
    if mode == "enroll" {
        owner.write_all(&[1]).unwrap();
        return;
    }
    let binding = [15; 32];
    owner.write_all(b"P").unwrap();
    owner.write_all(&binding).unwrap();
    assert_eq!(
        remote::read_verification(&mut owner, &binding)
            .unwrap()
            .as_slice(),
        &[19]
    );
    io::stderr().write_all(b"R").unwrap();
    assert_eq!(owner.read(&mut proof).unwrap(), 0);
}

#[test]
#[ignore = "requires the isolated relay launcher and device"]
fn protected_relay() {
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let mut seed = [0; 32];
    assert_eq!(
        rustix::rand::getrandom(&mut seed, rustix::rand::GetRandomFlags::empty()).unwrap(),
        32
    );
    let pair = Ed25519Keypair::from_seed(&seed);
    let host = pair
        .public
        .0
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let key = PrivateKey::new(KeypairData::Ed25519(pair), "").unwrap();
    let digest = Sha256::digest(key.public_key().to_bytes().unwrap());
    private("host", key.to_openssh(LineEnding::LF).unwrap().as_bytes());
    let relay = Sha256::digest(fs::read("/relay").unwrap());
    for mode in [
        "account", "program", "device", "host", "desktop", "purpose", "enroll", "accepted",
        "thread",
    ] {
        let (mut transport, client) = UnixStream::pair().unwrap();
        let mut device = Command::new("/device")
            .args(["-test.run=^TestRelayDevice$", "-test.timeout=8s"])
            .env("SOPHIA_RELAY_TEST", mode)
            .env("SOPHIA_RELAY_HOST", &host)
            .uid(13)
            .gid(13)
            .stdin(OwnedFd::from(client))
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut public = [0; 32];
        transport.read_exact(&mut public).unwrap();
        if mode == "device" {
            public[0] ^= 1;
        }
        let mut profile = serde_json::json!({
            "version": 1, "uid": 11, "gid": 11, "program": "/relay", "sha256": relay.as_slice(),
            "device_key": public, "host_key_sha256": digest.as_slice(),
        });
        match mode {
            "account" => profile["uid"] = 12.into(),
            "program" => profile["sha256"][0] = (relay[0] ^ 1).into(),
            "host" => profile["host_key_sha256"][0] = (digest[0] ^ 1).into(),
            _ => {}
        }
        let registration = private("registration", &serde_json::to_vec(&profile).unwrap());
        let purpose = if mode == "enroll" {
            Purpose::Enroll
        } else {
            Purpose::Admit
        };
        let (started, launch) = std::sync::mpsc::channel();
        let (stop, end) = std::sync::mpsc::channel::<()>();
        let parent = std::thread::spawn(move || {
            started
                .send(RelayProcess::start(
                    registration,
                    File::open("host").unwrap(),
                    12,
                    purpose,
                    transport,
                ))
                .unwrap();
            let _ = end.recv();
        });
        let launch = launch.recv().unwrap();
        if matches!(mode, "account" | "program") {
            assert!(launch.is_err());
        } else {
            let (guard, socket) = launch.unwrap();
            if matches!(mode, "purpose" | "desktop") {
                let mut ready = [0];
                device
                    .stdout
                    .as_mut()
                    .unwrap()
                    .read_exact(&mut ready)
                    .unwrap();
                assert_eq!(ready, *b"S");
            }
            let (mut signal, output) = UnixStream::pair().unwrap();
            let name = module_path!().split_once("::").unwrap().1;
            let mut cmd = Command::new("/session");
            cmd.args([
                "--exact",
                "--ignored",
                &format!("{name}::receive_as_desktop"),
                "--nocapture",
            ])
            .uid(if mode == "desktop" { 14 } else { 12 })
            .gid(12)
            .env("CASE", mode)
            .stdin(socket);
            if matches!(mode, "accepted" | "thread") {
                cmd.stderr(OwnedFd::from(output));
            }
            let mut session = cmd.spawn().unwrap();
            drop(cmd);
            if matches!(mode, "accepted" | "thread") {
                let mut ack = [0];
                signal.read_exact(&mut ack).unwrap();
                assert_eq!(ack, *b"R");
                if mode == "thread" {
                    // The guard survives the launching thread.
                    stop.send(()).unwrap();
                } else {
                    drop(guard);
                }
            }
            assert!(session.wait().unwrap().success(), "{mode}");
        }
        drop(stop);
        parent.join().unwrap();
        assert!(device.wait().unwrap().success(), "{mode}");
        fs::remove_file("registration").unwrap();
        eprintln!("protected relay {mode} passed");
    }
}
