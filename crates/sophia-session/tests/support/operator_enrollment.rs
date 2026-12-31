//! Two lasting disposable clients. The launcher, each Session and each
//! signer are separate processes, and the store is on a private tmpfs. The
//! Session half uses a real Factotum and the agent's own signing helper.
use super::*;
use crate::operator::enrollment::{self, Client, Role, State};
use std::{
    fs::{DirBuilder, File},
    io::Read,
    os::fd::AsFd,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::Command,
};
#[path = "../../examples/operator_agent/enrollment.rs"]
mod agent;
use agent::{Facts, sign};
use sophia_factotum::operator::Purpose;

const MODULE: &str = "operator_admission::enrollment";

#[test]
fn two_clients_persist_and_are_revoked_independently() {
    checkpoint_process(
        &format!("{MODULE}::launcher_child"),
        std::process::Stdio::null(),
    );
}

const EXPIRES: u64 = 4_102_444_800;

fn enroll(name: &str, authority: u64) -> PathBuf {
    let root = Path::new("/tmp").join(name);
    DirBuilder::new().mode(0o700).create(&root).unwrap();
    Client::enroll(&root, NonZeroU64::new(authority).unwrap(), EXPIRES).unwrap();
    root
}

fn child(name: &str, mounts: &[&str]) -> Command {
    checkpoint_command_with_mounts(&format!("{MODULE}::{name}"), mounts)
}

type Launch = (CheckpointCustodian, File, enrollment::Signers);
/// Session's end of the console, then the owner's.
type Console = (UnixStream, UnixStream);

fn launch(root: &Path) -> io::Result<(Launch, Console, serde_json::Value)> {
    let (console, mut owner) = UnixStream::pair()?;
    let launch = enrollment::launch(root, &console, |keys| {
        let mut command = child(
            "signer_child",
            &["--ro-bind", keys.to_str().unwrap(), "/tmp/key"],
        );
        sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut command);
        Ok(command)
    })?;
    let mut size = [0; 4];
    owner.read_exact(&mut size)?;
    let mut record = vec![0; u32::from_le_bytes(size) as usize];
    owner.read_exact(&mut record)?;
    Ok((
        launch,
        (console, owner),
        serde_json::from_slice(&record).unwrap(),
    ))
}

/// One whole Session in its own process, committed on a clean exit.
fn session(root: &Path) -> serde_json::Value {
    let ((custodian, policy, _signers), console, record) = launch(root).unwrap();
    custodian
        .run_session(policy, &console.0, child("session_child", &[]))
        .unwrap();
    record
}

fn files(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    found.sort();
    found
}

fn copy(from: &Path, to: &Path) {
    let data = std::fs::read(from).unwrap();
    // Keep the inode, its owner and its mode.
    std::fs::write(to, data).unwrap();
}

#[test]
#[ignore = "run by two_clients_persist_and_are_revoked_independently in a fresh user namespace"]
fn launcher_child() {
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(rustix::fs::statfs("/tmp").unwrap().f_type, 0x0102_1994);
    let codex = enroll("codex", 1);
    let claude = enroll("claude", 2);
    assert!(Client::enroll(&codex, NonZeroU64::new(3).unwrap(), EXPIRES).is_err());

    // Nothing is approved yet, and both clients can run at once.
    let first = session(&codex);
    assert_eq!(first["next_attempt"], 1);
    assert!(first["roles"]["capture"]["credential"].is_null());
    assert_eq!(first["roles"]["driver"]["principal"], 102);
    let ((custodian, policy, signers), console, _) = launch(&claude).unwrap();
    assert!(launch(&claude).is_err(), "one launch per client");
    let second = session(&codex);
    custodian
        .run_session(policy, &console.0, child("session_child", &[]))
        .unwrap();
    drop(signers);

    // The approvals and the attempt count survived. The keys never changed.
    assert_eq!(second["next_attempt"], 7);
    for (role, credential) in [("inspect", 1), ("driver", 3), ("capture", 5)] {
        assert_eq!(second["roles"][role]["credential"], credential);
        assert_eq!(second["roles"][role]["key"], first["roles"][role]["key"]);
    }

    // Another client's key or a readable registration stops before the
    // receipt is spent.
    let (mine, other) = (
        claude.join("keys/driver/identity"),
        codex.join("keys/driver/identity"),
    );
    let key = std::fs::read(&mine).unwrap();
    let before = files(&claude);
    copy(&other, &mine);
    assert!(launch(&claude).is_err());
    std::fs::write(&mine, key).unwrap();
    let registration = claude.join("client.json");
    let mode = |m| std::fs::set_permissions(&registration, PermissionsExt::from_mode(m)).unwrap();
    mode(0o644);
    assert!(launch(&claude).is_err());
    mode(0o600);
    assert!(before == files(&claude));

    // Revoking one leaves every byte of the other and its access.
    let old = codex.join("policies/disposable-1-1/policy");
    let approved = std::fs::read(&old).unwrap();
    Client::load(&codex).unwrap().revoke(&codex).unwrap();
    assert!(before == files(&claude));
    let retired = std::fs::read(&old).unwrap();
    std::fs::write(&old, approved).unwrap();
    assert!(launch(&codex).is_err(), "earlier policy restored");
    std::fs::write(&old, retired).unwrap();
    assert!(launch(&codex).is_err(), "revoked");
    let again = session(&claude);
    assert_eq!(again["next_attempt"], 7);
    assert_eq!(again["roles"]["driver"]["credential"], 3);

    // A launch that never ends cleanly disables that client for good.
    drop(launch(&claude).unwrap());
    assert!(launch(&claude).is_err());
    assert!(Client::load(&claude).unwrap().revoke(&claude).is_err());
}

#[test]
#[ignore = "one role's signer, started by launcher_child"]
fn signer_child() {
    assert!(!Path::new("/tmp/codex").exists() && !Path::new("/tmp/claude").exists());
    std::env::set_current_dir("/tmp/key").unwrap();
    assert!(enrollment::run(&["signer".into()]).unwrap());
}

/// Enroll whatever is new, then prove every role afresh.
#[test]
#[ignore = "one Session, started by launcher_child"]
fn session_child() {
    assert!(!Path::new("/tmp/codex").exists() && !Path::new("/tmp/claude").exists());
    let channel = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().unwrap());
    let mut f = Fixture::new();
    let mut handoff = SessionHandoff::receive_disposable(channel).unwrap();
    let state: State = enrollment::state(&handoff).unwrap();
    let mut wires = state
        .roles
        .map(|r| handoff.take_signer(r.principal).unwrap());
    assert!(handoff.take_signer(state.roles[0].principal).is_err());
    let mut seat = handoff.open(Desktop::Disposable, &f.coordinator).unwrap();
    let lock = SessionLockState::new();
    let catalog = restart::catalog();
    let mut attempt = state.next_attempt;
    for (r, wire) in state.roles.iter().zip(&mut wires) {
        wire.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        let (_registration, mut process, worker) = protected_process(
            &mut f.coordinator,
            LaunchPolicy {
                principal: r.principal.get(),
                namespace: r.role.namespace(),
                audience: r.principal.get(),
                role: sophia_runtime::ProtectionDomainRole::NamespaceClient,
            },
            sophia_runtime::ProcessLaunchSpec::new("/usr/bin/sleep")
                .arg("20")
                .protection_domain(
                    sophia_runtime::ProtectionDomainSpec::linux_namespace([
                        sophia_runtime::ProtectionDomainRole::NamespaceClient,
                    ])
                    .unwrap(),
                ),
        )
        .unwrap();
        let id = Principal::ConfinedAgent(r.principal);
        let inspection = (r.role == Role::Inspect).then_some(NonZeroU64::MIN);
        let admit = || match r.role {
            Role::Driver => Request::Drive {
                principal: id,
                lease_ms: 10_000,
                window: enrollment::target().unwrap(),
            },
            _ => Request::Admit {
                principal: id,
                lease_ms: 10_000,
            },
        };
        let mut requests = vec![admit()];
        if r.credential.is_none() {
            assert!(
                seat.begin(
                    admit(),
                    seat.protected_peer(worker.clone()).unwrap(),
                    &lock,
                    &catalog
                )
                .is_err()
            );
            let policy = r
                .role
                .policy(r.principal, r.key, EXPIRES, catalog.generation, inspection)
                .unwrap();
            requests.insert(0, Request::Enroll(policy));
        }
        let mut last = None;
        for request in requests {
            let peer = seat.protected_peer(worker.clone()).unwrap();
            seat.begin(request, peer, &lock, &catalog).unwrap();
            let ch = challenge(&mut seat, &lock, &catalog);
            let s = &ch.statement;
            assert_eq!(s.attempt, attempt);
            let Channel::Launch { launch, .. } = s.channel else {
                panic!()
            };
            let facts = Facts {
                purpose: s.purpose,
                seat: s.seat,
                session: s.session,
                launch,
                attempt,
                catalog: s.policy.commands.generation,
                inspection: s.policy.inspection.map_or(0, NonZeroU64::get),
                nonce: ch.nonce,
            };
            let armor = sign(wire, &facts).unwrap();
            seat.submit_proof(attempt, &armor).unwrap();
            let Progress::Verified(s) = progress(&mut seat, &lock, &catalog).unwrap() else {
                panic!("missing verdict")
            };
            let enrolling = s.purpose == Purpose::Enroll;
            let decision = if enrolling {
                Decision::ConfirmEnrollment
            } else {
                Decision::ApproveOnce
            };
            let shown = seat.settle(&s, decision, &lock, &catalog).unwrap();
            assert_eq!(shown.is_some(), !enrolling);
            seat.cancel();
            attempt += 1;
            last = Some(facts);
        }
        // One wrong fact per role ends that signer.
        let mut wrong = last.unwrap();
        match r.role {
            Role::Inspect => wrong.purpose = Purpose::Enroll,
            Role::Driver => wrong.catalog += 1,
            Role::Capture => wrong.launch += 1,
        }
        wrong.attempt = attempt;
        assert!(sign(wire, &wrong).is_err());
        wrong.attempt += 1;
        assert!(sign(wire, &wrong).is_err());
        process.request_termination().unwrap();
        while process.poll().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    seat.finish_session().unwrap();
}
