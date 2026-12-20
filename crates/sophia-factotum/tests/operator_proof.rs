//! Operator key proofs through the private launch control handle. Keys are
//! derived from fixed seeds and exist only in this test.

use sophia_9p::Errno;
use sophia_factotum::{
    launch::{
        Nonce, Refusal,
        control::LaunchControl,
        wire::{Command, MAX_RECORD_BYTES, Response},
    },
    operator::{
        CHALLENGE_MSEC, Challenges, MAX_CHALLENGES, MAX_PROOF_BYTES, Proof, Purpose, message,
        namespace,
    },
};
use ssh_key::{
    HashAlg, LineEnding, PrivateKey, SshSig,
    private::{Ed25519Keypair, KeypairData},
};

const SEED: [u8; 32] = [0x41; 32];
const BINDING: [u8; 32] = [0x5a; 32];
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn keypair(seed: [u8; 32]) -> Ed25519Keypair {
    Ed25519Keypair::from_seed(&seed)
}

fn public(seed: [u8; 32]) -> [u8; 32] {
    keypair(seed).public.0
}

fn sign(seed: [u8; 32], name: &str, hash: HashAlg, signed: &[u8]) -> Vec<u8> {
    let key = PrivateKey::new(KeypairData::Ed25519(keypair(seed)), "").unwrap();
    SshSig::sign(&key, name, hash, signed)
        .unwrap()
        .to_pem(LineEnding::LF)
        .unwrap()
        .into_bytes()
}

fn proof(seed: [u8; 32], purpose: Purpose, binding: [u8; 32], nonce: Nonce) -> Proof {
    let armor = sign(
        seed,
        namespace(purpose),
        HashAlg::Sha512,
        &message(purpose, binding, nonce.0),
    );
    Proof::new(&armor).unwrap()
}

/// The signature blob inside the armor.
fn blob(armor: &[u8]) -> Vec<u8> {
    let text: Vec<u8> = std::str::from_utf8(armor)
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .flat_map(str::bytes)
        .filter(|byte| *byte != b'=')
        .collect();
    let mut out = Vec::new();
    for chunk in text.chunks(4) {
        let bits = chunk.iter().fold(0u32, |bits, byte| {
            (bits << 6) | B64.iter().position(|c| c == byte).unwrap() as u32
        }) << (6 * (4 - chunk.len()));
        out.extend(&bits.to_be_bytes()[1..chunk.len()]);
    }
    out
}

fn armor(blob: &[u8]) -> Proof {
    let mut text = String::new();
    for chunk in blob.chunks(3) {
        let mut bytes = [0; 4];
        bytes[1..=chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes(bytes);
        for index in 0..4 {
            text.push(if index <= chunk.len() {
                char::from(B64[(bits >> (18 - 6 * index)) as usize & 63])
            } else {
                '='
            });
        }
    }
    let mut out = String::from("-----BEGIN SSH SIGNATURE-----\n");
    for line in text.as_bytes().chunks(70) {
        out.push_str(std::str::from_utf8(line).unwrap());
        out.push('\n');
    }
    out.push_str("-----END SSH SIGNATURE-----\n");
    Proof::new(out.as_bytes()).unwrap()
}

/// A valid admission signature blob, for one field to be altered.
fn good(nonce: Nonce) -> Vec<u8> {
    blob(proof(SEED, Purpose::Admit, BINDING, nonce).as_bytes())
}

fn call(control: &mut LaunchControl, command: Command) -> Result<Response, Errno> {
    control.write(&command.encode())?;
    Response::decode(&control.read(MAX_RECORD_BYTES)?)
}

fn control() -> LaunchControl {
    let mut control = LaunchControl::default();
    assert!(matches!(
        call(&mut control, Command::Initialize { session: 3 }),
        Ok(Response::Done)
    ));
    control
}

fn begin(control: &mut LaunchControl, purpose: Purpose, binding: [u8; 32]) -> Nonce {
    let command = Command::OperatorBegin {
        purpose,
        binding,
        key: public(SEED),
    };
    match call(control, command) {
        Ok(Response::Challenge(nonce)) => nonce,
        _ => panic!("no challenge"),
    }
}

fn verify(control: &mut LaunchControl, binding: [u8; 32], proof: Proof) -> Result<(), Errno> {
    match call(control, Command::OperatorVerify { binding, proof })? {
        Response::Done => Ok(()),
        _ => panic!("verification has one success response"),
    }
}

#[test]
fn a_fresh_proof_verifies_once_for_each_purpose() {
    let mut control = control();
    for purpose in [Purpose::Enroll, Purpose::Admit] {
        let nonce = begin(&mut control, purpose, BINDING);
        let proof = proof(SEED, purpose, BINDING, nonce);
        assert_eq!(verify(&mut control, BINDING, proof), Ok(()));
        assert_eq!(verify(&mut control, BINDING, proof), Err(Errno::ESTALE));
    }
    let first = begin(&mut control, Purpose::Admit, BINDING);
    assert!(matches!(
        call(&mut control, Command::OperatorCancel { binding: BINDING }),
        Ok(Response::Done)
    ));
    let second = begin(&mut control, Purpose::Admit, BINDING);
    assert!(first.0 != second.0, "each challenge is fresh");
    let stale = proof(SEED, Purpose::Admit, BINDING, first);
    assert_eq!(verify(&mut control, BINDING, stale), Err(Errno::EACCES));
}

#[test]
fn a_failed_proof_spends_its_challenge() {
    let mut control = control();
    let nonce = begin(&mut control, Purpose::Admit, BINDING);
    let wrong = proof([0x42; 32], Purpose::Admit, BINDING, nonce);
    assert_eq!(verify(&mut control, BINDING, wrong), Err(Errno::EACCES));
    let right = proof(SEED, Purpose::Admit, BINDING, nonce);
    assert_eq!(verify(&mut control, BINDING, right), Err(Errno::ESTALE));
}

#[test]
fn every_unexpected_field_is_refused() {
    type Forge = fn(Nonce) -> Proof;
    let cases: [(&str, Forge); 10] = [
        ("another key", |nonce| {
            proof([0x42; 32], Purpose::Admit, BINDING, nonce)
        }),
        ("the other purpose", |nonce| {
            proof(SEED, Purpose::Enroll, BINDING, nonce)
        }),
        ("another binding", |nonce| {
            proof(SEED, Purpose::Admit, [0x5b; 32], nonce)
        }),
        ("another challenge", |_| {
            proof(SEED, Purpose::Admit, BINDING, Nonce([1; 32]))
        }),
        ("sha256", |nonce| {
            let signed = message(Purpose::Admit, BINDING, nonce.0);
            let name = namespace(Purpose::Admit);
            Proof::new(&sign(SEED, name, HashAlg::Sha256, &signed)).unwrap()
        }),
        ("no armor", |_| Proof::new(b"not a signature").unwrap()),
        ("version 0", |nonce| {
            let mut bytes = good(nonce);
            assert_eq!(bytes[6..10], [0, 0, 0, 1]);
            bytes[9] = 0;
            armor(&bytes)
        }),
        ("trailing bytes", |nonce| {
            let mut bytes = good(nonce);
            bytes.push(0);
            armor(&bytes)
        }),
        ("a reserved field", |nonce| {
            let mut bytes = good(nonce);
            let reserved = 65 + 4 + namespace(Purpose::Admit).len();
            assert_eq!(bytes[reserved..reserved + 4], [0; 4]);
            bytes.splice(reserved..reserved + 4, [0, 0, 0, 1, b'x']);
            armor(&bytes)
        }),
        ("an altered signature", |nonce| {
            let mut bytes = good(nonce);
            *bytes.last_mut().unwrap() ^= 1;
            armor(&bytes)
        }),
    ];
    let mut control = control();
    // The unmodified round trip through the test's own armor must pass, or
    // the forged cases below would be refused for the wrong reason.
    let nonce = begin(&mut control, Purpose::Admit, BINDING);
    assert_eq!(verify(&mut control, BINDING, armor(&good(nonce))), Ok(()));
    for (name, forge) in cases {
        let nonce = begin(&mut control, Purpose::Admit, BINDING);
        assert_eq!(
            verify(&mut control, BINDING, forge(nonce)),
            Err(Errno::EACCES),
            "{name}"
        );
    }
}

#[test]
fn challenges_are_bounded_by_binding_and_need_an_initialized_owner() {
    let mut cold = LaunchControl::default();
    let begin_cold = Command::OperatorBegin {
        purpose: Purpose::Admit,
        binding: BINDING,
        key: public(SEED),
    };
    assert!(matches!(call(&mut cold, begin_cold), Err(Errno::EINVAL)));

    let mut control = control();
    for index in 0..MAX_CHALLENGES {
        begin(&mut control, Purpose::Admit, [index as u8; 32]);
    }
    let over = Command::OperatorBegin {
        purpose: Purpose::Admit,
        binding: [0xff; 32],
        key: public(SEED),
    };
    assert!(matches!(call(&mut control, over), Err(Errno::EAGAIN)));
    let again = Command::OperatorBegin {
        purpose: Purpose::Enroll,
        binding: [0; 32],
        key: public(SEED),
    };
    assert!(matches!(call(&mut control, again), Err(Errno(16))));
    for _ in 0..2 {
        assert!(matches!(
            call(&mut control, Command::OperatorCancel { binding: [0; 32] }),
            Ok(Response::Done)
        ));
    }
    let nonce = begin(&mut control, Purpose::Admit, [0xff; 32]);
    let proof = proof(SEED, Purpose::Admit, [0xff; 32], nonce);
    assert_eq!(verify(&mut control, [0xff; 32], proof), Ok(()));
    // A new handle, as after a clunk, holds none of the old challenges.
    let mut fresh = self::control();
    let unused = Proof::new(b"x").unwrap();
    assert_eq!(verify(&mut fresh, [1; 32], unused), Err(Errno::ESTALE));
}

#[test]
fn a_challenge_expires_after_thirty_seconds() {
    assert_eq!(CHALLENGE_MSEC, 30_000);
    let key = public(SEED);
    let mut owner = Challenges::default();
    let nonce = owner.begin(Purpose::Admit, BINDING, key, 1_000).unwrap();
    let signed = proof(SEED, Purpose::Admit, BINDING, nonce);
    assert_eq!(owner.verify(BINDING, &signed, 31_000), Err(Refusal::Stale));

    let nonce = owner.begin(Purpose::Admit, BINDING, key, 40_000).unwrap();
    let signed = proof(SEED, Purpose::Admit, BINDING, nonce);
    assert_eq!(owner.verify(BINDING, &signed, 69_999), Ok(()));

    for index in 0..MAX_CHALLENGES {
        owner
            .begin(Purpose::Admit, [index as u8; 32], key, 70_000)
            .unwrap();
    }
    assert_eq!(
        owner.begin(Purpose::Admit, [0xff; 32], key, 99_999).err(),
        Some(Refusal::Capacity)
    );
    assert!(
        owner
            .begin(Purpose::Admit, [0xff; 32], key, 100_000)
            .is_ok()
    );
}

#[test]
fn records_round_trip_and_malformed_records_are_refused() {
    let longest = Proof::new(&[b'A'; MAX_PROOF_BYTES]).unwrap();
    let verify = Command::OperatorVerify {
        binding: BINDING,
        proof: longest,
    }
    .encode();
    assert_eq!(verify.len(), MAX_RECORD_BYTES);
    assert_eq!(verify[..8], [1, 0, 0, 0, 11, 0, 0, 0]);
    match Command::decode(&verify) {
        Ok(Command::OperatorVerify { binding, proof }) => {
            assert_eq!(binding, BINDING);
            assert_eq!(proof.as_bytes(), longest.as_bytes());
        }
        _ => panic!("verify did not round trip"),
    }
    let begin = Command::OperatorBegin {
        purpose: Purpose::Enroll,
        binding: BINDING,
        key: [3; 32],
    }
    .encode();
    assert_eq!(begin.len(), 76);
    assert_eq!(begin[4..12], [10, 0, 0, 0, 1, 0, 0, 0]);
    assert!(matches!(
        Command::decode(&begin),
        Ok(Command::OperatorBegin {
            purpose: Purpose::Enroll,
            binding: BINDING,
            key
        }) if key == [3; 32]
    ));
    let cancel = Command::OperatorCancel { binding: BINDING }.encode();
    assert_eq!(cancel.len(), 40);
    assert!(matches!(
        Command::decode(&cancel),
        Ok(Command::OperatorCancel { binding: BINDING })
    ));

    let refused = |bytes: &[u8]| matches!(Command::decode(bytes), Err(Errno::EINVAL));
    for purpose in [0u8, 3] {
        let mut bad = begin.clone();
        bad[8] = purpose;
        assert!(refused(&bad));
    }
    assert!(refused(&begin[..75]));
    assert!(refused(&[begin.as_slice(), &[0]].concat()));
    assert!(refused(&[cancel.as_slice(), &[0]].concat()));
    let short = Command::OperatorVerify {
        binding: BINDING,
        proof: Proof::new(b"abc").unwrap(),
    }
    .encode();
    for length in [0u8, 2, 4] {
        let mut bad = short.clone();
        bad[40] = length;
        assert!(refused(&bad), "declared length {length}");
    }
    let mut high = short.clone();
    high[44] = 0x80;
    assert!(refused(&high));
    assert!(refused(&short[..44]));

    assert!(Proof::new(b"").is_none());
    assert!(Proof::new(&[b'A'; MAX_PROOF_BYTES + 1]).is_none());
    assert!(Proof::new(&[0x80]).is_none());
}

#[test]
#[ignore = "requires ssh-keygen on PATH"]
fn openssh_produces_an_accepted_proof() {
    use std::process::{Command as Process, Stdio};
    let directory = std::env::temp_dir().join(format!("sophia-operator-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let key = directory.join("key");
    let run = |arguments: &[&str]| {
        let status = Process::new("ssh-keygen")
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "ssh-keygen {arguments:?}");
    };
    let key_path = key.to_str().unwrap();
    run(&["-q", "-t", "ed25519", "-N", "", "-C", "", "-f", key_path]);
    let line = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    let raw = ssh_key::PublicKey::from_openssh(&line)
        .unwrap()
        .key_data()
        .ed25519()
        .unwrap()
        .0;

    let mut control = control();
    let begin = Command::OperatorBegin {
        purpose: Purpose::Admit,
        binding: BINDING,
        key: raw,
    };
    let Ok(Response::Challenge(nonce)) = call(&mut control, begin) else {
        panic!("no challenge");
    };
    let signed = directory.join("message");
    std::fs::write(&signed, message(Purpose::Admit, BINDING, nonce.0)).unwrap();
    let name = namespace(Purpose::Admit);
    run(&[
        "-Y",
        "sign",
        "-f",
        key_path,
        "-n",
        name,
        signed.to_str().unwrap(),
    ]);
    let armor = std::fs::read(directory.join("message.sig")).unwrap();
    let result = verify(&mut control, BINDING, Proof::new(&armor).unwrap());
    std::fs::remove_dir_all(&directory).unwrap();
    assert_eq!(result, Ok(()));
    assert!(armor.len() < MAX_PROOF_BYTES, "{} bytes", armor.len());
}
