//! The assistant's signing key lives in one file, `identity`, in a directory
//! the launcher opens beforehand. The child runs as root of a private user
//! namespace on a tmpfs /tmp, as the other checkpoint cases do. The file's
//! bytes are compared but never printed.
use super::*;
#[path = "operator_signer_control.rs"]
mod control;
use std::{
    fs::{DirBuilder, File, Permissions},
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
};

fn directory(name: &str) -> File {
    DirBuilder::new().mode(0o700).create(name).unwrap();
    File::open(name).unwrap()
}

fn chmod(path: &str, mode: u32) {
    std::fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

/// The key the canonical line names, decoded independently of the library.
fn named(line: &str) -> [u8; 32] {
    let mut parts = line.split(' ');
    assert!(
        parts.next() == Some("ssh-ed25519") && parts.next().is_some() && parts.next().is_none()
    );
    assert!(line.trim() == line && line.is_ascii());
    let key = ssh_key::PublicKey::from_openssh(line).unwrap();
    assert!(key.to_openssh().unwrap() == line, "not canonical");
    key.key_data().ed25519().unwrap().0
}

#[test]
fn assistant_key_is_provisioned_once_into_a_protected_file() {
    let test = module_path!().split_once("::").unwrap().1;
    checkpoint_process(
        &format!("{test}::storage_child"),
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "run by assistant_key_is_provisioned_once_into_a_protected_file in a fresh user namespace"]
fn storage_child() {
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    assert_eq!(rustix::fs::statfs("/tmp").unwrap().f_type, 0x0102_1994);

    // Nothing to load before provisioning, and loading creates nothing.
    let keys = directory("keys");
    assert!(AssistantKey::load(&keys).is_err());
    assert!(std::fs::read_dir("keys").unwrap().next().is_none());

    // Provision once. The line names the key that load returns.
    let line = AssistantKey::provision(&keys).unwrap();
    let public = named(&line);
    let file = std::fs::symlink_metadata("keys/identity").unwrap();
    assert!(
        file.is_file()
            && file.uid() == 0
            && file.mode() & 0o7777 == 0o600
            && file.nlink() == 1
            && (1..=1024).contains(&file.len())
    );
    assert_eq!(std::fs::read_dir("keys").unwrap().count(), 1);
    let stored = std::fs::read("keys/identity").unwrap();
    for _ in 0..2 {
        assert!(AssistantKey::load(&keys).unwrap().public_key() == public);
    }
    // A second provision is refused and replaces nothing.
    assert!(AssistantKey::provision(&keys).is_err());
    assert!(std::fs::read("keys/identity").unwrap() == stored);
    assert!(
        AssistantKey::load(&File::open("keys").unwrap())
            .unwrap()
            .public_key()
            == public
    );
    // Another directory gets another key.
    let other = directory("other");
    assert!(named(&AssistantKey::provision(&other).unwrap()) != public);
    control::check(&keys, &other);
    fixed_signer_scope(&keys);
    proof_scope(
        AssistantKey::load(&keys).unwrap(),
        AssistantKey::load(&other).unwrap(),
    );

    // The directory must be a root-owned 0700 directory.
    for mode in [0o750, 0o701, 0o1700] {
        chmod("keys", mode);
        assert!(AssistantKey::load(&keys).is_err(), "directory {mode:o}");
        let fresh = directory("fresh");
        chmod("fresh", mode);
        assert!(
            AssistantKey::provision(&fresh).is_err(),
            "directory {mode:o}"
        );
        assert!(std::fs::read_dir("fresh").unwrap().next().is_none());
        std::fs::remove_dir("fresh").unwrap();
    }
    chmod("keys", 0o700);
    let plain = File::open("keys/identity").unwrap();
    assert!(AssistantKey::load(&plain).is_err() && AssistantKey::provision(&plain).is_err());

    // The file must be a private, single-link regular file of bounded size.
    for mode in [0o640, 0o604, 0o700, 0o4600] {
        chmod("keys/identity", mode);
        assert!(AssistantKey::load(&keys).is_err(), "file {mode:o}");
    }
    chmod("keys/identity", 0o600);
    std::fs::hard_link("keys/identity", "keys/again").unwrap();
    assert!(AssistantKey::load(&keys).is_err());
    std::fs::remove_file("keys/again").unwrap();
    assert!(AssistantKey::load(&keys).unwrap().public_key() == public);

    for bytes in [
        Vec::new(),
        stored[..stored.len() / 2].to_vec(),
        [stored.as_slice(), b"extra"].concat(),
        [
            stored.as_slice(),
            vec![b'\n'; 1025 - stored.len()].as_slice(),
        ]
        .concat(),
    ] {
        std::fs::write("keys/identity", &bytes).unwrap();
        assert!(AssistantKey::load(&keys).is_err(), "length {}", bytes.len());
    }
    std::fs::write("keys/identity", &stored).unwrap();
    assert!(AssistantKey::load(&keys).unwrap().public_key() == public);

    // A symbolic link or a directory under the fixed name is never followed,
    // on load or on provision.
    let linked = directory("linked");
    std::os::unix::fs::symlink("../keys/identity", "linked/identity").unwrap();
    assert!(AssistantKey::load(&linked).is_err());
    assert!(AssistantKey::provision(&linked).is_err());
    std::fs::remove_file("linked/identity").unwrap();
    std::os::unix::fs::symlink("elsewhere", "linked/identity").unwrap();
    assert!(AssistantKey::provision(&linked).is_err());
    assert!(!std::path::Path::new("linked/elsewhere").exists());
    std::fs::remove_file("linked/identity").unwrap();
    drop(directory("linked/identity"));
    assert!(AssistantKey::load(&linked).is_err() && AssistantKey::provision(&linked).is_err());

    // Every refusal above left the first key as it was.
    assert!(std::fs::read("keys/identity").unwrap() == stored);
}

fn proof_scope(key: AssistantKey, other: AssistantKey) {
    use sophia_factotum::operator::Purpose;
    let mut intent = super::presenter_wire::statement(Purpose::Enroll);
    intent.policy.key = key.public_key();
    intent.channel = Channel::Launch {
        principal: 42,
        namespace: 2,
        audience: 2,
        launch: 3,
    };
    let requested = intent.binding().unwrap();
    assert!(key.prove(&intent, requested, [1; 32]).is_ok());
    assert!(other.prove(&intent, requested, [1; 32]).is_err());
    let refuse = |s: &Statement| {
        assert!(key.prove(s, s.binding().unwrap(), [1; 32]).is_err());
    };
    let mut changed = intent.clone();
    changed.channel = Channel::Ssh {
        host_key_sha256: [1; 32],
        session_id: vec![3; 32],
    };
    refuse(&changed);
    let mut changed = intent.clone();
    changed.policy.expires_unix = 1;
    refuse(&changed);
    let mut changed = intent.clone();
    changed.policy.commands.commands[0].name = "focus previous".into();
    assert!(
        key.prove(&intent, changed.binding().unwrap(), [1; 32])
            .is_err()
    );
    intent.purpose = Purpose::Admit;
    refuse(&intent);
    intent.attempt += 1;
    intent.lease_ms = 10000;
    assert!(key.prove(&intent, requested, [1; 32]).is_err());
    assert!(
        key.prove(&intent, intent.binding().unwrap(), [1; 32])
            .is_ok()
    );
    intent.lease_ms = 300001;
    refuse(&intent);
}

// Build the private record independently. A second launch under the same
// registration must never continue the first one's proof exchange.
fn fixed_signer_scope(dir: &File) {
    use sophia_factotum::operator::Purpose;
    use std::{io::Write, os::unix::net::UnixStream};
    let mut s = presenter_wire::statement(Purpose::Admit);
    s.policy.key = AssistantKey::load(dir).unwrap().public_key();
    s.policy.inspection = NonZeroU64::new(11);
    s.channel = Channel::Launch {
        principal: 42,
        namespace: 2,
        audience: 2,
        launch: 3,
    };
    let source = EnrollmentSource::Launch {
        principal: 42,
        namespace: 2,
        audience: 2,
    };
    let startup = OwnerStartup {
        seat: s.seat,
        session: s.session,
        last_attempt: s.credential,
    };
    let packet = |s: &Statement| {
        let Channel::Launch { launch, .. } = s.channel else {
            unreachable!()
        };
        let mut bytes = Vec::new();
        for n in [
            launch,
            s.attempt,
            s.lock_epoch,
            s.policy.commands.generation,
            s.policy.inspection.map_or(0, NonZeroU64::get),
        ] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend(s.binding().unwrap());
        bytes.extend([1; 32]);
        bytes
    };
    let deadline = Instant::now() + Duration::from_secs(3);
    for field in [
        "attempt",
        "launch",
        "epoch",
        "stale epoch digest",
        "catalog",
        "inspection",
        "lease",
        "action",
        "purpose",
    ] {
        let (mut client, wire) = UnixStream::pair().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut signer = AssistantSigner::open(
            AssistantKey::load(dir).unwrap(),
            wire,
            startup,
            s.policy.clone(),
            source,
            s.lock_epoch,
            NonZeroU64::new(s.credential),
        )
        .unwrap();
        client.write_all(&packet(&s)).unwrap();
        signer.admit(s.lease_ms, deadline).unwrap();
        crate::live_session::operator_process::read_proof(&mut client).unwrap();
        let mut changed = s.clone();
        changed.attempt += 1;
        match field {
            "attempt" => changed.attempt = s.attempt,
            "launch" => {
                if let Channel::Launch { launch, .. } = &mut changed.channel {
                    *launch += 1
                }
            }
            "epoch" => changed.lock_epoch -= 1,
            "stale epoch digest" => (),
            "catalog" => changed.policy.commands.generation += 1,
            "inspection" => changed.policy.inspection = NonZeroU64::new(12),
            "lease" => changed.lease_ms += 1,
            "action" => changed.policy.commands.commands[0].name = "focus previous".into(),
            "purpose" => {
                changed.purpose = Purpose::Enroll;
                changed.credential = changed.attempt;
                changed.lease_ms = 0;
            }
            _ => unreachable!(),
        }
        let mut request = packet(&changed);
        if field == "stale epoch digest" {
            request[16..24].copy_from_slice(&(changed.lock_epoch + 1).to_le_bytes());
        }
        client.write_all(&request).unwrap();
        assert!(signer.admit(s.lease_ms, deadline).is_err(), "{field}");
        assert!(signer.admit(s.lease_ms, deadline).is_err());
        assert_eq!(std::io::Read::read(&mut client, &mut [0; 1]).unwrap(), 0);
    }
    for change in [
        "valid",
        "decline",
        "wrong attempt",
        "inspection change",
        "standing",
        "command",
        "expiry",
        "drop inspection",
        "partial",
    ] {
        let (mut client, wire) = UnixStream::pair().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut signer = AssistantSigner::open(
            AssistantKey::load(dir).unwrap(),
            wire,
            startup,
            s.policy.clone(),
            source,
            s.lock_epoch,
            NonZeroU64::new(s.credential),
        )
        .unwrap();
        let short = Instant::now() + Duration::from_millis(40);
        if change == "partial" {
            client.write_all(&[1]).unwrap();
            assert!(signer.reapprove_catalog(short).is_err());
            assert_eq!(std::io::Read::read(&mut client, &mut [0; 1]).unwrap(), 0);
            continue;
        }
        if change == "valid" {
            assert_eq!(
                signer.reapprove_catalog(short).unwrap_err().kind(),
                io::ErrorKind::TimedOut
            );
        }
        let mut next = s.clone();
        next.purpose = Purpose::Enroll;
        next.credential = next.attempt;
        next.lease_ms = 0;
        next.policy.commands.generation += 1;
        next.policy.consent = AssistantConsent::AskEveryTime;
        match change {
            "standing" => next.policy.consent = AssistantConsent::AlwaysAllowWhileUnlocked,
            "command" => next.policy.commands.commands[0].name = "focus previous".into(),
            "expiry" => next.policy.expires_unix += 1,
            "drop inspection" => next.policy.inspection = None,
            "valid" | "decline" | "wrong attempt" => (),
            "inspection change" => {
                next.policy.commands.generation = s.policy.commands.generation;
                next.policy.inspection = NonZeroU64::new(12);
            }
            _ => unreachable!(),
        }
        client.write_all(&packet(&next)).unwrap();
        if matches!(
            change,
            "valid" | "decline" | "wrong attempt" | "inspection change"
        ) {
            let result = std::thread::scope(|scope| {
                let signing = scope.spawn(|| signer.reapprove_catalog(deadline));
                crate::live_session::operator_process::read_proof(&mut client).unwrap();
                let ack = next.attempt + u64::from(change == "wrong attempt");
                client.write_all(&ack.to_le_bytes()).unwrap();
                client.write_all(&[u8::from(change != "decline")]).unwrap();
                signing.join().unwrap()
            });
            if change == "wrong attempt" {
                assert!(result.is_err());
                continue;
            }
            assert_eq!(result.unwrap(), change != "decline");
            let mut admission = s.clone();
            admission.attempt += 1;
            if change != "decline" {
                admission.policy = next.policy;
                admission.credential = next.attempt;
            }
            client.write_all(&packet(&admission)).unwrap();
            signer.admit(admission.lease_ms, deadline).unwrap();
            crate::live_session::operator_process::read_proof(&mut client).unwrap();
        } else {
            assert!(signer.reapprove_catalog(deadline).is_err(), "{change}");
            assert_eq!(std::io::Read::read(&mut client, &mut [0; 1]).unwrap(), 0);
        }
    }
}
