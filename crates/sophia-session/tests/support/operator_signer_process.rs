//! One dedicated signer per launch. Only provisioning mounts its store writable.
//! The presenter supplies Session startup facts on a separate inherited pair.
use super::*;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::DirBuilderExt;

const STORE: &str = "/tmp/assistant";

pub(super) struct Process {
    child: std::process::Child,
    control: UnixStream,
    pub(super) public: [u8; 32],
}

impl Process {
    pub(super) fn start(provision: bool) -> Self {
        if provision {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(STORE)
                .unwrap();
        }
        let module = module_path!().split_once("::").unwrap().1;
        let mounts = [if provision { "--bind" } else { "--ro-bind" }, STORE, STORE];
        let (owner, child) = UnixStream::pair().unwrap();
        let child = checkpoint_command_with_mounts(&format!("{module}::signer_child"), &mounts)
            .stdin(OwnedFd::from(child))
            .spawn()
            .unwrap();
        let mut control = bounded(owner);
        control.write_all(&[u8::from(provision)]).unwrap();
        let public = read(&mut control);
        Self {
            child,
            control,
            public,
        }
    }

    pub(super) fn attach(&self, custodian: &mut CheckpointCustodian) {
        let endpoint = receive_stream(&self.control, b'S');
        custodian
            .attach_assistant(
                NonZeroU64::new(u64::from(AGENT)).unwrap(),
                self.public,
                endpoint,
            )
            .unwrap();
    }

    pub(super) fn authorize(&mut self, start: OwnerStartup, credential: u64, admit: bool) {
        self.control.write_all(&start.seat).unwrap();
        for n in [start.session, start.last_attempt, credential] {
            self.control.write_all(&n.to_le_bytes()).unwrap();
        }
        self.control.write_all(&[u8::from(admit)]).unwrap();
    }

    pub(super) fn finish(mut self) {
        self.control.shutdown(std::net::Shutdown::Write).unwrap();
        assert!(self.child.wait().unwrap().success());
    }
}

#[test]
#[ignore = "private signer started by the test launcher"]
fn signer_child() {
    assert_eq!(rustix::fs::statfs(STORE).unwrap().f_type, 0x0102_1994);
    assert!(!std::path::Path::new("/tmp/selection").exists());
    assert!(!std::path::Path::new("/tmp/policies").exists());
    let dir = File::open(STORE).unwrap();
    let mut owner = bounded(UnixStream::from(
        std::io::stdin().as_fd().try_clone_to_owned().unwrap(),
    ));
    if read::<1>(&mut owner) == [1] {
        let line = AssistantKey::provision(&dir).unwrap();
        owner
            .write_all(&sophia_factotum::operator::enrollment_key(&line).unwrap())
            .unwrap();
        return;
    }
    assert!(
        File::options()
            .write(true)
            .open("/tmp/assistant/identity")
            .is_err()
    );
    let key = AssistantKey::load(&dir).unwrap();
    let (wire, peer) = UnixStream::pair().unwrap();
    owner.write_all(&key.public_key()).unwrap();
    send_stream(&owner, b'S', peer).unwrap();
    let seat = read(&mut owner);
    let session = u64::from_le_bytes(read(&mut owner));
    let last_attempt = u64::from_le_bytes(read(&mut owner));
    let credential = NonZeroU64::new(u64::from_le_bytes(read(&mut owner)));
    let admit = read::<1>(&mut owner) == [1];
    let phase = match (credential, admit) {
        (Some(_), _) => "personal-resume",
        (None, true) => "personal-standing",
        (None, false) => "personal-refused",
    };
    let mut policy = policy(u64::from(AGENT), key.public_key(), EXPIRES, phase);
    let source = EnrollmentSource::Launch {
        principal: u64::from(AGENT),
        namespace: 2,
        audience: 2,
    };
    let startup = OwnerStartup {
        seat,
        session,
        last_attempt,
    };
    if credential.is_none() {
        // First enrollment knows the actions before Session assigns generations.
        policy.commands.generation = 1;
    }
    let mut signer =
        AssistantSigner::open(key, wire, startup, policy, source, 0, credential).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    if credential.is_none() {
        assert_eq!(signer.enroll(deadline).unwrap(), admit);
    }
    if admit {
        signer.admit(10_000, deadline).unwrap();
    }
    if credential.is_some() {
        assert!(signer.reapprove_catalog(deadline).unwrap());
        signer.admit(10_000, deadline).unwrap();
    }
    // Keep the signer alive through the worker's final peer check.
    assert_eq!(owner.read(&mut [0]).unwrap(), 0);
}
