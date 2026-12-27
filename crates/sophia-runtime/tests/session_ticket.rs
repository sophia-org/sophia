//! A command that Session takes from its own agent connection.
use sophia_protocol::{ControlCommand, ControlOutcome, ControlOwner};
use sophia_runtime::ControlTicket;

fn ticket() -> ControlTicket {
    let command = ControlCommand {
        owner: ControlOwner::Policy,
        name: "focus-next".into(),
    };
    ControlTicket::by_session(3, command).unwrap()
}

#[test]
fn it_is_dispatched_once_and_an_end_before_that_cancels_it() {
    let sent = ticket();
    assert!(!sent.cancelled() && sent.outcome().is_none());
    assert!(sent.claim());
    assert!(!sent.claim() && sent.dispatched());
    assert!(sent.outcome().is_none());
    sent.finish(ControlOutcome::Committed);
    // The first outcome stays.
    sent.finish(ControlOutcome::Denied);
    assert_eq!(sent.outcome(), Some(ControlOutcome::Committed));

    let queued = ticket();
    queued.clone().finish(ControlOutcome::Denied);
    assert!(queued.cancelled() && !queued.claim());
    assert_eq!(queued.outcome(), Some(ControlOutcome::Denied));
}
