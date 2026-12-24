//! A bound grant ends with the admitted process, whoever holds the stream.
//! The test keeps each stream open to stand for a descriptor leaked elsewhere.
#[path = "support/admin_files.rs"]
mod support;
use sophia_runtime::{
    OperatorCommands, OperatorCustody, OperatorIdentity, OperatorInput, OperatorPrincipal,
    OperatorProfile, inspection::*,
};
use std::os::fd::OwnedFd;
use std::process::{Child, Command, Stdio};
use support::*;

fn identity() -> OperatorIdentity {
    OperatorIdentity {
        principal: OperatorPrincipal::ConfinedAgent(43.try_into().unwrap()),
        generation: 12.try_into().unwrap(),
        profile: OperatorProfile::Assistant,
    }
}

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(10)
}

// A concurrent child() may retain a copy until exec. Establish socket hangup
// without touching the grant or retrying the operation under test.
fn disconnect(peer: UnixStream, observed: UnixStream) {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    drop(peer);
    let mut fds = [PollFd::new(&observed, PollFlags::IN)];
    let limit = Timespec {
        tv_sec: 2,
        tv_nsec: 0,
    };
    poll(&mut fds, Some(&limit)).unwrap();
    assert!(
        fds[0].revents().contains(PollFlags::HUP),
        "peer did not disconnect"
    );
}

fn child() -> (Child, OwnedFd) {
    let child = Command::new("sleep")
        .arg("30")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let pid = rustix::process::Pid::from_child(&child);
    let pidfd = rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()).unwrap();
    (child, pidfd)
}

fn end(mut child: Child) {
    child.kill().unwrap();
    child.wait().unwrap();
}

fn commands(pidfd: OwnedFd) -> (OperatorCommands, Client) {
    let (service, mut stream) =
        OperatorCommands::issue_bound(identity(), deadline(), catalog(7), pidfd).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(call(&mut stream, &version())[4], 101);
    assert_eq!(call(&mut stream, &attach())[4], 105);
    (service, Client::attached(stream))
}

fn ticket(service: &OperatorCommands) -> ControlTicket {
    let mut next = None;
    until(|| {
        next = service.try_request();
        next.is_some()
    });
    next.unwrap()
}

fn inspection() -> InspectionService {
    let mut source = InspectionService::private().unwrap();
    source.fence(9, None).unwrap();
    source
}

#[test]
fn only_a_live_input_lease_ends_by_expiry() {
    use std::io::ErrorKind::{PermissionDenied, TimedOut};

    let (process, pidfd) = child();
    let expires = Instant::now() + Duration::from_millis(300);
    let grant = || {
        let (watch, peer) = UnixStream::pair().unwrap();
        let observed = watch.try_clone().unwrap();
        let custody = Arc::new(OperatorCustody::Relay(watch));
        let input =
            OperatorInput::bound(identity(), expires, pidfd.try_clone().unwrap(), custody).unwrap();
        input.check_active().unwrap();
        (input, peer, observed)
    };
    let (live, _peer, _) = grant();
    let (revoked, _peer2, _) = grant();
    let (lost, relay, observed) = grant();
    revoked.revoke();
    disconnect(relay, observed);
    std::thread::sleep(expires.saturating_duration_since(Instant::now()));
    assert_eq!(live.check_active().unwrap_err().kind(), TimedOut);
    assert_eq!(revoked.check_active().unwrap_err().kind(), PermissionDenied);
    assert_eq!(lost.check_active().unwrap_err().kind(), PermissionDenied);
    assert!(!live.active());
    end(process);
}

#[test]
fn display_disconnect_fences_the_next_read_without_an_owner_poll() {
    let (service, stream) = OperatorCommands::issue(identity(), deadline(), catalog(7)).unwrap();
    let display = service.visibility();
    let (owner, peer) = std::os::unix::net::UnixStream::pair().unwrap();
    let (coverage, _presenter) = std::os::unix::net::UnixStream::pair().unwrap();
    display.watch(coverage).unwrap();
    let observed = owner.try_clone().unwrap();
    display.watch(owner).unwrap();
    assert!(display.watch(peer.try_clone().unwrap()).is_err());
    let mut client = sophia_runtime::AdminClient::over(stream).unwrap();
    assert_eq!(client.commands().unwrap(), catalog(7));
    disconnect(peer, observed);
    assert!(client.commands().is_err());
    assert!(!service.active());
}

#[test]
fn retiring_the_indicator_fences_a_claim_and_the_combined_view() {
    let expires = deadline();
    let source = inspection();
    let (service, mut stream) = OperatorCommands::issue(identity(), expires, catalog(7)).unwrap();
    let (reader, _view) = source
        .operator_source()
        .unwrap()
        .issue(identity(), expires, Some(&service))
        .unwrap();
    let displayed = service.visibility();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(call(&mut stream, &version())[4], 101);
    assert_eq!(call(&mut stream, &attach())[4], 105);
    let mut peer = Client::attached(stream);
    peer.invoke(1, 7);
    let prepared = ticket(&service);
    claim(&prepared);
    assert!(reader.active());
    drop(displayed);
    assert!(!prepared.commit_operator(7, || panic!("indicator retired")));
    assert!(!service.active() && !reader.active());
    let (other, _view) = source
        .operator_source()
        .unwrap()
        .issue(identity(), expires, None)
        .unwrap();
    assert!(other.active());
    drop(other.visibility());
    assert!(!other.active());
}

#[test]
fn lost_transport_fences_pending_commands_and_both_kinds_of_inspection() {
    use sophia_runtime::OperatorCustody;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;
    let source = inspection();
    let expires = deadline();
    let (service, mut stream) = OperatorCommands::issue(identity(), expires, catalog(7)).unwrap();
    let (reader, _view) = source
        .operator_source()
        .unwrap()
        .issue(identity(), expires, Some(&service))
        .unwrap();
    let (transport, watch) = UnixStream::pair().unwrap();
    let observed = watch.try_clone().unwrap();
    let custody = Arc::new(OperatorCustody::Relay(watch));
    service.bind_custody(custody.clone()).unwrap();
    assert!(reader.bind_custody(custody).is_err());
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(call(&mut stream, &version())[4], 101);
    assert_eq!(call(&mut stream, &attach())[4], 105);
    let mut peer = Client::attached(stream);
    peer.invoke(1, 7);
    let prepared = ticket(&service);
    claim(&prepared);
    assert!(reader.active());
    disconnect(transport, observed);
    assert!(!prepared.commit_operator(7, || panic!("relay lost")));
    assert!(!reader.active() && !service.active());

    let (only, _view) = source
        .operator_source()
        .unwrap()
        .issue(identity(), expires, None)
        .unwrap();
    let (mut transport, watch) = UnixStream::pair().unwrap();
    only.bind_custody(Arc::new(OperatorCustody::Relay(watch)))
        .unwrap();
    assert!(only.active());
    std::io::Write::write_all(&mut transport, b"unexpected").unwrap();
    assert!(!only.active());
}

#[test]
fn child_exit_refuses_a_prepared_commit_and_later_commands() {
    let (process, pidfd) = child();
    let (service, mut peer) = commands(pidfd);
    peer.invoke(1, 7);
    let first = ticket(&service);
    claim(&first);
    assert!(first.commit_operator(7, || ControlOutcome::Committed));
    peer.outcome(ControlOutcome::Committed);
    peer.invoke(2, 7);
    let prepared = ticket(&service);
    claim(&prepared);
    end(process);
    assert!(!service.active());
    assert!(!prepared.commit_operator(7, || panic!("child exited")));
    // The retained stream still accepts bytes. No request comes of them.
    let later = peer.invocation(3, 7);
    let _ = std::io::Write::write_all(&mut peer.stream, &write(6, 2, 0, &later));
    let mut closed = false;
    until(|| {
        assert!(service.try_request().is_none());
        closed |= matches!(std::io::Read::read(&mut peer.stream, &mut [0; 64]), Ok(0));
        closed
    });
    assert!(service.try_request().is_none());
}

#[test]
fn child_exit_cancels_a_queued_request() {
    let (process, pidfd) = child();
    let (service, mut peer) = commands(pidfd);
    peer.invoke(1, 7);
    let queued = ticket(&service);
    end(process);
    assert!(!queued.claim());
    assert!(!service.active());
    drop(peer);
}

#[test]
fn child_exit_ends_an_inspection_only_grant() {
    let (process, pidfd) = child();
    let source = inspection();
    let (reader, mut stream) = source
        .operator_source()
        .unwrap()
        .issue_bound(identity(), deadline(), pidfd)
        .unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(call(&mut stream, &version())[4], 101);
    assert_eq!(call(&mut stream, &attach())[4], 105);
    assert_eq!(call(&mut stream, &walk(3, 1, b"snapshot"))[4], 111);
    assert!(reader.active());
    end(process);
    assert!(!reader.active());
    // Either the walk is refused or the worker has already hung up.
    if std::io::Write::write_all(&mut stream, &walk(4, 1, b"snapshot")).is_ok()
        && let Ok(reply) = receive(&mut stream)
    {
        assert_eq!(reply[4], 7, "walk answered after exit: {reply:?}");
    }
}

#[test]
fn a_combined_grant_inherits_the_command_binding() {
    let (process, pidfd) = child();
    let source = inspection();
    let expires = deadline();
    let (service, _commands) =
        OperatorCommands::issue_bound(identity(), expires, catalog(7), pidfd).unwrap();
    let (reader, _view) = source
        .operator_source()
        .unwrap()
        .issue(identity(), expires, Some(&service))
        .unwrap();
    assert!(service.active() && reader.active());
    end(process);
    assert!(!service.active() && !reader.active());
    assert!(
        source
            .operator_source()
            .unwrap()
            .issue(identity(), expires, Some(&service))
            .is_err()
    );
}

#[test]
fn issuance_refuses_an_exited_child_and_other_descriptors() {
    let (process, pidfd) = child();
    end(process);
    let again = pidfd.try_clone().unwrap();
    assert!(OperatorCommands::issue_bound(identity(), deadline(), catalog(7), pidfd).is_err());
    let source = inspection().operator_source().unwrap();
    assert!(source.issue_bound(identity(), deadline(), again).is_err());
    let (socket, _other) = UnixStream::pair().unwrap();
    assert!(
        OperatorCommands::issue_bound(identity(), deadline(), catalog(7), socket.into()).is_err()
    );
    let (process, pidfd) = child();
    assert!(OperatorCommands::issue_bound(identity(), Instant::now(), catalog(7), pidfd).is_err());
    end(process);
}
