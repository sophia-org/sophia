//! What the window manager hears when Session gives up a change that a silent
//! monitor keeps from being rolled back.

use super::*;
use sophia_protocol::OutputV1OutcomeKind;

#[test]
fn a_given_up_change_is_refused_once_and_the_next_one_is_admitted() {
    let mut rig = rig("rollback-given-up");
    let mut peer = rig.peer();
    let (epoch, _, _) = peer.negotiate();
    peer.propose(11, rig.apply());
    rig.admitted(11);
    let heads = rig.dispatch(11);
    rig.apply_heads(11, &heads);
    let transaction = TransactionId::from_raw(11);
    // The missing picture starts the rollback, the same picture ends it.
    rig.public()
        .reject_output_topology_effect(
            transaction,
            OutputTopologyTransactionFailure::FirstPresentation,
        )
        .unwrap();
    assert!(
        rig.public().output_effect_dispatched,
        "not settled before it is given up"
    );
    rig.public()
        .observe_output_topology_rollback_failed(transaction)
        .unwrap();

    let Seen::Outcome(body) = peer.call(Step::Outcome) else {
        panic!("expected the outcome");
    };
    let (about, outcome) = decode_output_file_outcome(&body, epoch).unwrap();
    assert_eq!(about, transaction);
    assert_eq!(outcome.kind, OutputV1OutcomeKind::Failed);
    peer.quiet();
    let snapshot = rig.snapshot.clone();
    assert_eq!(rig.public().published_output_snapshot(), Some(snapshot));
    assert!(!rig.public().output_effect_dispatched);

    peer.propose(12, rig.apply());
    rig.admitted(12);
    peer.close();
}
