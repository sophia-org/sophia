#[path = "support/admin_files.rs"]
mod support;
use sophia_runtime::{OperatorCommands, OperatorIdentity, OperatorProfile};
use support::*;

fn identity() -> OperatorIdentity {
    OperatorIdentity {
        principal: sophia_runtime::OperatorPrincipal::ConfinedAgent(43.try_into().unwrap()),
        generation: 12.try_into().unwrap(),
        profile: OperatorProfile::Assistant,
    }
}

fn channel() -> (OperatorCommands, Client) {
    let (service, mut stream) = OperatorCommands::issue(
        identity(),
        Instant::now() + Duration::from_secs(10),
        catalog(7),
    )
    .unwrap();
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
    let ticket = next.unwrap();
    assert_eq!(ticket.operator(), Some(identity()));
    assert_eq!(ticket.command, action());
    ticket
}

#[test]
fn private_command_rejects_unadvertised_stale_and_replayed_writes() {
    let (service, mut peer) = channel();
    assert_eq!(peer.info.connection, 12);
    for (request, owner, name) in [
        (1, ControlOwner::Session, "logout"),
        (2, ControlOwner::Policy, "other"),
    ] {
        let data = encode_admin_invocation(&AdminInvocation {
            connection: peer.info.connection,
            request,
            generation: 7,
            command: ControlCommand {
                owner,
                name: name.into(),
            },
        })
        .unwrap();
        assert_eq!(call(&mut peer.stream, &write(6, 2, 0, &data))[4], 119);
        peer.outcome(ControlOutcome::Rejected);
    }
    peer.invoke(3, 8);
    peer.outcome(ControlOutcome::Stale);
    assert!(service.try_request().is_none());
    peer.invoke(4, 7);
    let next = ticket(&service);
    claim(&next);
    assert!(next.commit_operator(7, || ControlOutcome::Committed));
    peer.outcome(ControlOutcome::Committed);
    assert_eq!(peer.invoke(4, 7)[4], 7);
    assert!(service.try_request().is_none());
    peer.invoke(5, 7);
    let pending = ticket(&service);
    service.revoke();
    assert!(!pending.claim());
    assert!(pending.cancelled());
    assert!(!service.active());
}

#[test]
fn issuer_and_client_loss_cancel_pending_work() {
    for drop_owner in [true, false] {
        let (service, mut peer) = channel();
        peer.invoke(1, 7);
        let queued = ticket(&service);
        if drop_owner {
            drop(service);
        } else {
            drop(peer);
            until(|| !service.active());
        }
        assert!(!queued.claim());
        assert!(queued.cancelled());
    }
}

#[test]
fn refuse_expired_and_privileged_catalogs_and_retire_idle_peer() {
    assert!(OperatorCommands::issue(identity(), Instant::now(), catalog(7)).is_err());
    let mut privileged = catalog(7);
    privileged.commands[0] = ControlCommand {
        owner: ControlOwner::Session,
        name: "logout".into(),
    };
    assert!(
        OperatorCommands::issue(
            identity(),
            Instant::now() + Duration::from_secs(2),
            privileged
        )
        .is_err()
    );
    let (service, mut stream) = OperatorCommands::issue(
        identity(),
        Instant::now() + Duration::from_millis(150),
        catalog(7),
    )
    .unwrap();
    until(|| !service.active());
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(std::io::Read::read(&mut stream, &mut [0]).unwrap(), 0);
}

#[test]
#[ignore = "requires an independent SDK command peer in SOPHIA_OPERATOR_PEER"]
fn independent_operator_client() {
    use std::process::{Command, Stdio};
    let (service, stream) = OperatorCommands::issue(
        identity(),
        Instant::now() + Duration::from_secs(12),
        catalog(7),
    )
    .unwrap();
    let mut child = Command::new(std::env::var_os("SOPHIA_OPERATOR_PEER").unwrap())
        .args(["-", "-", "operator"])
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(stream)))
        .spawn()
        .unwrap();
    let next = ticket(&service);
    assert_eq!(next.request, 1);
    claim(&next);
    assert!(next.commit_operator(7, || ControlOutcome::Committed));
    until(|| child.try_wait().unwrap().is_some());
    assert!(child.wait().unwrap().success());
    until(|| !service.active());
    assert!(service.try_request().is_none());
}

#[test]
fn observation_and_command_streams_are_distinct_and_end_together() {
    use sophia_runtime::inspection::*;
    let mut source = InspectionService::private().unwrap();
    source.fence(9, None).unwrap();
    let grant = source.operator_source().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let (service, command_stream) =
        OperatorCommands::issue(identity(), deadline, catalog(7)).unwrap();
    let mut wrong = identity();
    wrong.generation = 66.try_into().unwrap();
    assert!(grant.issue(wrong, deadline, Some(&service)).is_err());
    let (reader, mut stream) = grant.issue(identity(), deadline, Some(&service)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(call(&mut stream, &version())[4], 101);
    assert_eq!(call(&mut stream, &attach())[4], 105);
    assert_eq!(errno(&call(&mut stream, &walk(2, 1, b"ctl"))), 2);
    assert_eq!(call(&mut stream, &walk(3, 1, b"snapshot"))[4], 111);
    assert_eq!(errno(&call(&mut stream, &open(4, 1, 1))), 13);
    let mut client = sophia_runtime::AdminClient::over(command_stream).unwrap();
    assert_eq!(client.commands().unwrap(), catalog(7));
    source.fence(10, None).unwrap();
    until(|| !reader.active() && !service.active());
    assert!(client.commands().is_err());
    assert!(grant.issue(identity(), deadline, None).is_err());
}

#[test]
fn prepared_operator_effects_are_checked_again_and_never_replayed() {
    let (service, mut peer) = channel();
    peer.invoke(1, 7);
    let first = ticket(&service);
    claim(&first);
    assert!(!first.commit_operator(8, || panic!("catalog changed")));
    peer.outcome(ControlOutcome::Stale);
    peer.invoke(2, 7);
    let second = ticket(&service);
    claim(&second);
    let mut applied = 0;
    assert!(second.commit_operator(7, || {
        applied += 1;
        ControlOutcome::Committed
    }));
    assert!(!second.clone().commit_operator(7, || panic!("duplicate")));
    assert_eq!(applied, 1);
    peer.outcome(ControlOutcome::Committed);
    peer.invoke(3, 7);
    let third = ticket(&service);
    claim(&third);
    service.revoke();
    assert!(!third.commit_operator(7, || panic!("revoked")));
}
