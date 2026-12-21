//! The launcher's private channel never enters the Session. These checks
//! run under the storage test's namespace root and private tmpfs.
use super::*;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;

fn pair() -> (OwnedFd, OwnedFd) {
    socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap()
}

pub(super) fn check(keys: &File, other: &File) {
    let public = AssistantKey::load(keys).unwrap().public_key();
    let (policies, receipts) = presenter::roots();
    let (mut owner, _checkpoint) = checkpoint_scope(Desktop::Personal)
        .create(&policies, &receipts)
        .unwrap();
    let selected = selection::selection(public);
    owner
        .select_assistant(selection::stored(&serde_json::to_vec(&selected).unwrap()))
        .unwrap();
    let agent = NonZeroU64::new(77).unwrap();
    let source = |audience| EnrollmentSource::Launch {
        principal: 77,
        namespace: 2,
        audience,
    };
    let deadline = Instant::now() + Duration::from_secs(5);

    // A different registration must fail without asking the signer anything.
    let (channel, child) = pair();
    assert!(
        owner
            .attach_assistant(agent, source(3), channel, deadline)
            .is_err()
    );
    assert_eq!(
        sophia_linux_peer::recv_plain(child.as_fd(), &mut [0; 512], false).unwrap(),
        0
    );
    let (channel, _child) = UnixStream::pair().unwrap();
    assert!(
        owner
            .attach_assistant(agent, source(2), channel.into(), deadline)
            .is_err()
    );

    // A failed binding cannot occupy the correct signer's slot.
    let (channel, child) = pair();
    let wrong = AssistantKey::load(other).unwrap();
    let failed = std::thread::spawn(move || wrong.serve(child, deadline));
    assert!(
        owner
            .attach_assistant(agent, source(2), channel, deadline)
            .is_err()
    );
    assert!(failed.join().unwrap().is_err());

    let (channel, child) = pair();
    let retained = channel.try_clone().unwrap();
    let signer = AssistantKey::load(keys).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || tx.send(signer.serve(child, deadline)).unwrap());
    let mut control = owner
        .attach_assistant(agent, source(2), channel, deadline)
        .unwrap();
    let start = OwnerStartup {
        seat: [1; 32],
        session: 5,
        last_attempt: 0,
    };
    use SignerInstruction::*;
    assert!(control.arm(Enroll, deadline).is_err());
    control.start(start, 0, deadline).unwrap();
    assert!(control.start(start, 0, deadline).is_err());
    assert!(control.collect(deadline).is_err());
    assert!(control.arm(Admit { lease_ms: 1 }, deadline).is_err());
    assert!(control.arm(ReapproveCatalog, deadline).is_err());
    assert!(control.arm(Enroll, Instant::now()).is_err());
    control
        .arm(Enroll, Instant::now() + Duration::from_millis(80))
        .unwrap();
    assert!(control.arm(Enroll, deadline).is_err());
    assert_eq!(
        control.collect(Instant::now()).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(control.collect(deadline).unwrap(), SignerOutcome::Idle);
    // Hold the proof wire open. Loss of control alone must wake the signer.
    control.arm(Enroll, deadline).unwrap();
    drop(control);
    assert!(rx.recv_timeout(Duration::from_secs(1)).unwrap().is_err());
    drop(retained);
    worker.join().unwrap();
}
