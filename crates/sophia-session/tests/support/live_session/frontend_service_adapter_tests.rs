//! The service adapter keeps the queue's order, errors and returned payloads.
use crate::live_session::FrontendService;
use sophia_protocol::{
    AuthorityAllocationPreferences, AuthorityAllocationUpdate, AuthorityOutputUpdateOutcome,
    AuthorityServiceCommand, ClientAdmissionId, OutputId, OutputTopologySnapshot,
};
use sophia_x_authority::XServerFrontendServiceCommand as XCommand;
use std::sync::mpsc::{SendError, TrySendError, sync_channel};

fn topology(generation: u64) -> OutputTopologySnapshot {
    OutputTopologySnapshot {
        generation,
        primary: OutputId::from_raw(1),
        outputs: Vec::new(),
    }
}

fn preferences(generation: u64) -> AuthorityAllocationPreferences {
    AuthorityAllocationPreferences {
        generation,
        topology_generation: 1,
        windows: Vec::new(),
    }
}

#[test]
fn one_way_commands_arrive_in_order_as_the_x_commands_they_name() {
    let (sender, queue) = sync_channel(4);
    let service = FrontendService::new(&sender);
    let admission = ClientAdmissionId::from_raw(9);
    service
        .send(AuthorityServiceCommand::StopAccepting)
        .unwrap();
    service
        .try_send(AuthorityServiceCommand::RevokeAdmission { admission })
        .unwrap();
    service
        .send(AuthorityServiceCommand::DrainAndDisconnect)
        .unwrap();
    service
        .send(AuthorityServiceCommand::StopAndDisconnect)
        .unwrap();
    assert!(matches!(queue.recv().unwrap(), XCommand::StopAccepting));
    assert!(matches!(
        queue.recv().unwrap(),
        XCommand::RevokeAdmission { admission: got } if got == admission
    ));
    assert!(matches!(
        queue.recv().unwrap(),
        XCommand::DrainAndDisconnect
    ));
    assert!(matches!(queue.recv().unwrap(), XCommand::StopAndDisconnect));
}

#[test]
fn a_full_queue_returns_the_command_and_a_closed_one_says_so() {
    let (sender, queue) = sync_channel(1);
    let service = FrontendService::new(&sender);
    let command = AuthorityServiceCommand::RevokeAdmission {
        admission: ClientAdmissionId::from_raw(3),
    };
    service
        .try_send(AuthorityServiceCommand::StopAccepting)
        .unwrap();
    assert_eq!(service.try_send(command), Err(TrySendError::Full(command)));
    drop(queue);
    assert_eq!(
        service.try_send(command),
        Err(TrySendError::Disconnected(command))
    );
    assert_eq!(service.send(command), Err(SendError(command)));
}

#[test]
fn a_refused_allocation_update_retries_once_with_the_same_request_and_receiver() {
    let (sender, queue) = sync_channel(1);
    let service = FrontendService::new(&sender);
    service
        .try_send(AuthorityServiceCommand::StopAccepting)
        .unwrap();
    let (reply, outcome) = sync_channel(1);
    let Err(TrySendError::Full((snapshot, reply))) =
        service.try_update_allocation_preferences(preferences(7), reply)
    else {
        panic!("a full queue must return the request");
    };
    assert_eq!(snapshot, preferences(7));
    assert!(matches!(queue.recv().unwrap(), XCommand::StopAccepting));
    service
        .try_update_allocation_preferences(snapshot, reply)
        .unwrap();
    let XCommand::UpdateWindowAllocationPreferences {
        snapshot,
        acknowledgement,
    } = queue.recv().unwrap()
    else {
        panic!("the retried update must be the queued command");
    };
    assert_eq!(snapshot, preferences(7));
    acknowledgement
        .send(AuthorityAllocationUpdate::Applied)
        .unwrap();
    assert_eq!(outcome.recv().unwrap(), AuthorityAllocationUpdate::Applied);
}

#[test]
fn a_disconnected_queue_returns_each_update_with_its_live_reply_sender() {
    let (sender, queue) = sync_channel(1);
    let service = FrontendService::new(&sender);
    drop(queue);

    let (reply, outcome) = sync_channel(1);
    let Err(TrySendError::Disconnected((snapshot, reply))) =
        service.try_update_allocation_preferences(preferences(2), reply)
    else {
        panic!("a closed queue must return the request");
    };
    assert_eq!(snapshot, preferences(2));
    reply.send(AuthorityAllocationUpdate::Stale).unwrap();
    assert_eq!(outcome.recv().unwrap(), AuthorityAllocationUpdate::Stale);

    let (reply, outcome) = sync_channel(1);
    let Err(SendError((snapshot, reply))) = service.update_output_topology(topology(5), reply)
    else {
        panic!("a closed queue must return the request");
    };
    assert_eq!(snapshot, topology(5));
    let applied = AuthorityOutputUpdateOutcome::Applied {
        generation: 5,
        notifications: 0,
    };
    reply.send(applied).unwrap();
    assert_eq!(outcome.recv().unwrap(), applied);
}

#[test]
fn an_output_topology_update_carries_the_callers_reply_channel() {
    let (sender, queue) = sync_channel(1);
    let service = FrontendService::new(&sender);
    let (reply, outcome) = sync_channel(1);
    service.update_output_topology(topology(4), reply).unwrap();
    let XCommand::UpdateOutputTopology {
        snapshot,
        acknowledgement,
    } = queue.recv().unwrap()
    else {
        panic!("the update must be the queued command");
    };
    assert_eq!(snapshot, topology(4));
    drop(acknowledgement);
    assert!(outcome.recv().is_err());
}
