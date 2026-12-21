//! Disposable signer for one human and two frames-only grants.
use super::*;
use sophia_factotum::operator::{Purpose, message, namespace};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

#[path = "operator_agent_io.rs"]
mod agent_io;
use agent_io::{bounded, read, receive_stream};

pub(super) fn policy(key: [u8; 32], expires_unix: u64) -> Policy {
    Policy {
        principal: Principal::ConfinedAgent(NonZeroU64::new(19).unwrap()),
        key,
        expires_unix,
        profile: OperatorProfile::Operator,
        consent: AssistantConsent::AskEveryTime,
        commands: ControlCatalog {
            generation: 5,
            commands: vec![],
        },
        inspection: None,
        window_access: None,
        desktop_access: Some(DesktopAccess::Frames),
    }
}

#[test]
#[ignore = "spawned in a supervised domain by the remote holder trial"]
fn confined_child() {
    let mut wire = bounded(UnixStream::connect("/run/fixture/owner").unwrap());
    let mut seed = zeroize::Zeroizing::new([0; 32]);
    std::fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut *seed)
        .unwrap();
    let pair = Ed25519Keypair::from_seed(&seed);
    let key = pair.public.0;
    let signer = PrivateKey::new(KeypairData::Ed25519(pair), "").unwrap();
    wire.write_all(&key).unwrap();
    let expires = std::env::var("TEST_EXPIRES").unwrap().parse().unwrap();
    let mut agent = Statement {
        seat: read(&mut wire),
        session: u64::from_le_bytes(read(&mut wire)),
        channel: Channel::Launch {
            principal: 77,
            namespace: 2,
            launch: u64::from_le_bytes(read(&mut wire)),
            audience: 2,
        },
        desktop: Desktop::Disposable,
        policy: policy(key, expires),
        purpose: Purpose::Enroll,
        attempt: 2,
        credential: 2,
        lease_ms: 0,
        lock_epoch: 0,
        window: None,
    };
    let sign = |wire: &mut UnixStream, name: &str, data: &[u8]| {
        let armor = SshSig::sign(&signer, name, HashAlg::Sha512, data)
            .unwrap()
            .to_pem(LineEnding::LF)
            .unwrap();
        wire.write_all(&(armor.len() as u32).to_le_bytes()).unwrap();
        wire.write_all(armor.as_bytes()).unwrap();
    };
    let nonce = read(&mut wire);
    sign(
        &mut wire,
        namespace(Purpose::Enroll),
        &message(Purpose::Enroll, agent.binding().unwrap(), nonce),
    );
    agent.lease_ms = 10000;
    agent.lock_epoch = 1;
    agent.purpose = Purpose::Admit;
    let mut previous = 2;
    for peer in ["/reader-c", "/reader-rust"] {
        agent.attempt = u64::from_le_bytes(read(&mut wire));
        assert!(agent.attempt > previous);
        previous = agent.attempt;
        let mut session_id = vec![8; 32];
        session_id[..8].copy_from_slice(&read::<8>(&mut wire));
        let mut holder = agent.clone();
        holder.channel = Channel::Ssh {
            host_key_sha256: [3; 32],
            session_id,
        };
        holder.policy.principal = Principal::HumanDevice(NonZeroU64::MIN);
        holder.policy.key = Signer::new(8).key().public.0;
        holder.policy.desktop_access = Some(DesktopAccess::InputAndFrames);
        holder.credential = 1;
        let challenge = remote::RemoteChallenge {
            statement: holder.clone(),
            agent: Some(agent.clone()),
            signer: remote::Signer::Agent,
            nonce: read(&mut wire),
        };
        let (name, data) = challenge
            .signing_input(&holder, Some(&agent), remote::Signer::Agent)
            .unwrap();
        sign(&mut wire, name, &data);
        let mut frames = receive_stream(&wire, b'F');
        let result = std::process::Command::new(peer)
            .env_clear()
            .arg("observe")
            .stdin(std::os::fd::OwnedFd::from(frames.try_clone().unwrap()))
            .output()
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"desktop_peer observe pass\n");
        wire.write_all(b"R").unwrap();
        frames.set_nonblocking(false).unwrap();
        frames
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        assert_eq!(frames.read(&mut [0]).unwrap(), 0);
        wire.write_all(b"X").unwrap();
    }
}
