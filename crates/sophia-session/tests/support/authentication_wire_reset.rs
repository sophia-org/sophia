//! A wire reset ends the verdict, not the principal or its launch custody.
//! Factotum, the protected relay and both owners are real; wire dispatch is
//! called directly.
use super::*;
use sophia_9p::{Errno, Fid, ReadOutcome, authentication::Identity, export::*};
use sophia_runtime::ProtectionPath;
use sophia_runtime::authenticated_files::{
    AuthenticatedFiles, FileAuthentication, FileAuthenticationFactory,
};
use sophia_runtime::lock_files::LockFileExport;
use sophia_session::launch_authentication::Authority;
use sophia_session::launch_authentication::files::TransportBudget;
use sophia_session::launch_authentication::role::{RoleAuthentication, RoleScope};
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

const CONNECTION: ConnectionId = ConnectionId(12);

struct Peer {
    f: Fixture,
    id: LaunchId,
    supervisor: ProcessSupervisor,
    directory: PathBuf,
}
impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.supervisor.terminate();
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}
impl Peer {
    /// A protected child that relays one challenge for each login.
    fn start() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "wire-reset-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .unwrap();
        let program = directory.join("peer");
        assert!(
            std::process::Command::new("/usr/bin/cc")
                .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-O2"])
                .arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/support/custody_dispatch_peer.c"
                ))
                .arg("-o")
                .arg(&program)
                .status()
                .unwrap()
                .success()
        );
        let mut f = Fixture::new();
        let id = f.reserve();
        let domain = ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::MetadataShell])
            .unwrap()
            .path(ProtectionPath::read_only(&directory))
            .unwrap();
        let mut supervisor = ProcessSupervisor::new(
            SupervisedProcessKind::Shell,
            ProcessLaunchSpec::new(&program)
                .arg(directory.join("first"))
                .arg(directory.join("second"))
                .protection_domain(domain),
        );
        supervisor
            .start_with_launch_channel(f.book.take_channel(id, Instant::now()).unwrap())
            .unwrap();
        f.activate(id, &mut supervisor);
        Self {
            f,
            id,
            supervisor,
            directory,
        }
    }
}

/// Read the challenge, let the child relay it, then read the verified status.
fn verify(
    f: &mut Fixture,
    nonce_path: &Path,
    mut read: impl FnMut(&mut Fixture, u64, u32) -> Result<ReadOutcome, Errno>,
) {
    let end = deadline();
    let mut ready = |f: &mut Fixture, offset, count| loop {
        f.tick(end);
        match read(f, offset, count) {
            Ok(ReadOutcome::Ready(bytes)) => return bytes,
            Ok(ReadOutcome::Pending) | Err(Errno::EAGAIN) => {}
            other => panic!("afid read: {other:?}"),
        }
    };
    let challenge = ready(f, 0, 40);
    let nonce = sophia_factotum::launch::relay::decode_challenge(&challenge).unwrap();
    let hex: String = nonce.0.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(nonce_path, hex).unwrap();
    assert_eq!(ready(f, 40, 8), [1, 0, 0, 0, 0, 0, 0, 0]);
}

fn log_in_role(auth: &mut RoleAuthentication, peer: &mut Peer, nonce: &str) -> Identity {
    let end = deadline();
    let attempt = loop {
        peer.f.tick(end);
        match auth.begin(7, Instant::now()) {
            Ok(attempt) => break attempt,
            // The attempt before the reset is still being cancelled.
            Err(Errno::EAGAIN) => {}
            Err(error) => panic!("begin: {error:?}"),
        }
    };
    let supervisor = &mut peer.supervisor;
    verify(
        &mut peer.f,
        &peer.directory.join(nonce),
        |f, offset, count| {
            auth.read(
                attempt,
                offset,
                count,
                Instant::now(),
                &mut Authority::Owner {
                    book: &mut f.book,
                    supervisor,
                },
            )
        },
    );
    auth.commit_attach(
        attempt,
        Instant::now(),
        &mut Authority::Owner {
            book: &mut peer.f.book,
            supervisor: &mut peer.supervisor,
        },
    )
    .unwrap()
}

fn check_role(auth: &mut RoleAuthentication, peer: &mut Peer) -> Result<Identity, Errno> {
    auth.check_admitted(
        Instant::now(),
        &mut Authority::Owner {
            book: &mut peer.f.book,
            supervisor: &mut peer.supervisor,
        },
    )
}

#[test]
fn wire_reset_ends_the_verdict_until_a_new_attach_commits() {
    let mut peer = Peer::start();
    let mut auth = RoleAuthentication::new(
        RoleScope {
            server: 1,
            connection: CONNECTION,
            session: 3,
            audience: 4,
            uname: b"role".to_vec(),
            aname: b"view".to_vec(),
        },
        peer.f.ingress.clone(),
        Instant::now(),
    )
    .unwrap();
    let identity = log_in_role(&mut auth, &mut peer, "first");
    assert_eq!(check_role(&mut auth, &mut peer), Ok(identity));

    auth.reset(Instant::now()).unwrap();
    assert_eq!(
        check_role(&mut auth, &mut peer),
        Err(Errno::EACCES),
        "the verdict from before the reset must not admit anything"
    );
    assert_eq!(auth.pinned(), Some(identity), "the principal stays pinned");
    assert_eq!(
        peer.f.book.phase(peer.id),
        Some(Phase::Active),
        "the launch custody stays"
    );

    assert_eq!(log_in_role(&mut auth, &mut peer, "second"), identity);
    assert_eq!(check_role(&mut auth, &mut peer), Ok(identity));
}

fn log_in_files(files: &mut AuthenticatedFiles<LockFileExport>, peer: &mut Peer, nonce: &str) {
    let context = AttachContext {
        connection: CONNECTION,
        peer: None,
        uname: b"role",
        aname: b"view",
        n_uname: u32::MAX,
    };
    let end = deadline();
    let AuthAttachment {
        node, mut handle, ..
    } = loop {
        peer.f.tick(end);
        match files.auth(&context, Fid(7)) {
            Ok(auth) => break auth,
            Err(Errno::EAGAIN) => {}
            Err(error) => panic!("auth: {error:?}"),
        }
    };
    verify(
        &mut peer.f,
        &peer.directory.join(nonce),
        |_, offset, count| files.read(&node, &mut handle, offset, count),
    );
    files
        .attach_authenticated(&context, &node, &mut handle)
        .unwrap();
    files.release(node, Some(handle));
}

#[test]
fn side_channel_is_refused_after_a_wire_reset_until_a_new_attach() {
    let mut peer = Peer::start();
    let worker = peer
        .f
        .book
        .worker_authority(peer.id, &mut peer.supervisor, Instant::now())
        .unwrap();
    let budget = TransportBudget::new(peer.f.namespaces.clone());
    let mut factory = budget
        .endpoint()
        .bind(worker, b"role".to_vec(), b"view".to_vec())
        .unwrap();
    let owner = factory
        .create(CONNECTION, Instant::now(), peer.f.wake.clone())
        .unwrap();
    let mut files = AuthenticatedFiles::pending(lock_authentication::view());
    files.install(owner).unwrap();
    log_in_files(&mut files, &mut peer, "first");
    let context = files
        .check_side_channel(CONNECTION, Instant::now())
        .unwrap();

    // The core has released every fid before it reports a Tversion.
    files.wire_reset(CONNECTION);
    assert_eq!(
        files.check_side_channel(CONNECTION, Instant::now()),
        Err(Errno::EACCES),
        "an image channel must not keep the authority a Tversion ended"
    );
    assert_eq!(
        files.admission_context(),
        Some(context),
        "the admission lease is retained custody"
    );

    log_in_files(&mut files, &mut peer, "second");
    assert_eq!(
        files.check_side_channel(CONNECTION, Instant::now()),
        Ok(context),
        "the same principal regains the same admission"
    );

    let mut owner = files.retire(Instant::now()).unwrap();
    let end = deadline();
    while !owner.drained() {
        peer.f.tick(end);
        let _ = owner.poll(Instant::now());
    }
}

/// A login as Session serves it, verified and not yet attached.
fn verified_login(peer: &mut Peer) -> (Box<dyn FileAuthentication>, Attempt) {
    let worker = peer
        .f
        .book
        .worker_authority(peer.id, &mut peer.supervisor, Instant::now())
        .unwrap();
    let mut owner = TransportBudget::new(peer.f.namespaces.clone())
        .endpoint()
        .bind(worker, b"role".to_vec(), b"view".to_vec())
        .unwrap()
        .create(CONNECTION, Instant::now(), peer.f.wake.clone())
        .unwrap();
    let attempt = owner.begin(Fid(7), Instant::now()).unwrap();
    let nonce = peer.directory.join("first");
    verify(&mut peer.f, &nonce, |_, offset, count| {
        owner.read(attempt, offset, count, Instant::now())
    });
    (owner, attempt)
}

#[test]
fn an_attach_that_waited_for_the_registry_still_needs_its_deadline_and_its_launch() {
    // What happens while another thread holds the registry, and the answer.
    for (case, answer) in [
        ("nothing", Ok(())),
        ("the login's time ends", Err(Errno::ESTALE)),
        ("the launch ends", Err(Errno::ESTALE)),
        ("the holder panics", Err(Errno::EIO)),
    ] {
        let mut peer = Peer::start();
        let (mut owner, attempt) = verified_login(&mut peer);
        let (held, ready) = mpsc::sync_channel(1);
        let namespaces = peer.f.namespaces.clone();
        let child = rustix::process::Pid::from_raw(peer.supervisor.peer_id().unwrap() as i32);
        let holder = std::thread::spawn(move || {
            let _namespaces = namespaces.lock().unwrap();
            held.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            if case == "the launch ends" {
                rustix::process::kill_process(child.unwrap(), rustix::process::Signal::KILL)
                    .unwrap();
                std::thread::sleep(Duration::from_millis(300));
            }
            assert_ne!(case, "the holder panics");
        });
        ready.recv().unwrap();
        // A login has five seconds. This attach comes in time and is served late.
        let mut now = Instant::now();
        if case == "the login's time ends" {
            now += Duration::from_millis(4_800);
        }
        assert_eq!(owner.commit(attempt, now), answer, "{case}");
        assert_eq!(owner.admitted(), answer.is_ok(), "{case}");
        let holder = holder.join();
        assert_eq!(holder.is_err(), case == "the holder panics");
        if let Ok(namespaces) = peer.f.namespaces.lock() {
            let admissions = namespaces.admission_count();
            assert_eq!(admissions, usize::from(answer.is_ok()), "{case}");
        }
        owner.close(now + Duration::from_secs(1));
    }
}
