use std::num::NonZeroUsize;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use sophia_protocol::AuthorityClientId;
use sophia_protocol::{
    AuthorityClientControlAck, AuthorityClientControlCommand, AuthorityControlAck,
    AuthorityControlCommand, AuthorityControlOutcome,
};
use sophia_protocol::{Rect, SurfaceId, TransactionId};
use sophia_session::session_control::{
    FrontendControl, SESSION_CONTROL_ACKNOWLEDGEMENT_TIMEOUT, SessionControlFailure,
    SessionControlQueue,
};
use sophia_x_authority::XServerFrontendRouteBroker;

use sophia_session::session_shutdown::{
    LOGOUT_WAIT, LogoutWait, Program, SessionLogoutDrainDecision, SessionLogoutDrainState,
    SessionQuiescence, SessionQuiescenceDecision, SessionQuiescenceSnapshot,
    session_logout_drain_decision,
};

fn drained_logout() -> SessionLogoutDrainState {
    SessionLogoutDrainState {
        requested: true,
        pending_input_deliveries: 0,
        pending_key_release_barriers: 0,
        pending_controls: 0,
        pending_wm_update: false,
    }
}

#[test]
fn logout_waits_for_the_committed_wm_update_to_enter_engine() {
    let mut state = drained_logout();
    state.pending_wm_update = true;
    assert_eq!(
        session_logout_drain_decision(state),
        SessionLogoutDrainDecision::Draining
    );

    state.pending_wm_update = false;
    assert_eq!(
        session_logout_drain_decision(state),
        SessionLogoutDrainDecision::Complete
    );
}

#[test]
fn logout_waits_for_every_delivery_boundary() {
    for state in [
        SessionLogoutDrainState {
            pending_input_deliveries: 1,
            ..drained_logout()
        },
        SessionLogoutDrainState {
            pending_key_release_barriers: 1,
            ..drained_logout()
        },
        SessionLogoutDrainState {
            pending_controls: 1,
            ..drained_logout()
        },
    ] {
        assert_eq!(
            session_logout_drain_decision(state),
            SessionLogoutDrainDecision::Draining
        );
    }
}

#[test]
fn idle_session_does_not_exit_without_logout() {
    assert_eq!(
        session_logout_drain_decision(SessionLogoutDrainState {
            requested: false,
            ..drained_logout()
        }),
        SessionLogoutDrainDecision::Running
    );
}

#[test]
fn session_quiescence_requires_frontend_authority_cpu_and_native_drain() {
    let started = Instant::now();
    let mut quiescence = SessionQuiescence::new("test", started, Duration::from_millis(20));
    let drained = SessionQuiescenceSnapshot::default();

    assert_eq!(
        quiescence.decision(started + Duration::from_millis(1), drained),
        SessionQuiescenceDecision::Pending
    );
    quiescence.mark_frontend_authority_drained();
    assert_eq!(
        quiescence.decision(
            started + Duration::from_millis(2),
            SessionQuiescenceSnapshot {
                pending_authority_batches: 1,
                pending_coordinator_work: 0,
                pending_controls: 0,
                cpu_update_pending: true,
                native_work_pending: true,
            },
        ),
        SessionQuiescenceDecision::Pending
    );
    assert_eq!(
        quiescence.decision(started + Duration::from_millis(20), drained),
        SessionQuiescenceDecision::Complete,
        "settlement at the deadline must beat cancellation"
    );

    let mut blocked = SessionQuiescence::new("test", started, Duration::from_millis(20));
    blocked.mark_frontend_authority_drained();
    assert_eq!(
        blocked.decision(
            started + Duration::from_millis(20),
            SessionQuiescenceSnapshot {
                cpu_update_pending: true,
                ..SessionQuiescenceSnapshot::default()
            },
        ),
        SessionQuiescenceDecision::TimedOut
    );
}

#[test]
fn quiescence_waits_for_each_accepted_work_domain_without_extending_deadline() {
    let now = Instant::now();
    let mut quiescence = SessionQuiescence::new("test", now, Duration::from_millis(20));
    quiescence.mark_frontend_authority_drained();
    for snapshot in [
        SessionQuiescenceSnapshot {
            pending_authority_batches: 1,
            ..Default::default()
        },
        SessionQuiescenceSnapshot {
            pending_coordinator_work: 1,
            ..Default::default()
        },
        SessionQuiescenceSnapshot {
            pending_controls: 1,
            ..Default::default()
        },
        SessionQuiescenceSnapshot {
            cpu_update_pending: true,
            ..Default::default()
        },
        SessionQuiescenceSnapshot {
            native_work_pending: true,
            ..Default::default()
        },
    ] {
        assert_eq!(
            quiescence.decision(now + Duration::from_millis(1), snapshot),
            SessionQuiescenceDecision::Pending
        );
        assert_eq!(
            quiescence.decision(now + Duration::from_millis(20), snapshot),
            SessionQuiescenceDecision::TimedOut
        );
    }
    assert_eq!(
        quiescence.decision(
            now + Duration::from_millis(20),
            SessionQuiescenceSnapshot::default()
        ),
        SessionQuiescenceDecision::Complete
    );
}

fn configure(sequence: u64) -> AuthorityClientControlCommand {
    AuthorityClientControlCommand {
        client: AuthorityClientId::from_raw(1),
        command: AuthorityControlCommand::ConfigureSurface {
            transaction: TransactionId::from_raw(sequence),
            surface: SurfaceId::new(7, 1),
            geometry: Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
        },
    }
}

fn acknowledge(
    command: AuthorityClientControlCommand,
    outcome: AuthorityControlOutcome,
) -> AuthorityClientControlAck {
    AuthorityClientControlAck {
        client: command.client,
        acknowledgement: AuthorityControlAck {
            transaction: command.command.transaction(),
            surface: command.command.surface(),
            kind: command.command.kind(),
            outcome,
        },
    }
}

fn quiescing(now: Instant) -> SessionQuiescence {
    let mut state = SessionQuiescence::new("runtime_deadline", now, Duration::from_secs(2));
    state.mark_frontend_authority_drained();
    state
}

fn with_controls(queue: &SessionControlQueue) -> SessionQuiescenceSnapshot {
    SessionQuiescenceSnapshot {
        pending_controls: queue.pending_len(),
        ..Default::default()
    }
}

#[test]
fn immediate_departed_client_ack_requires_another_owner_turn_before_shutdown() {
    let now = Instant::now();
    let state = quiescing(now);
    let (acks, receiver) = sync_channel(4);
    let broker =
        XServerFrontendRouteBroker::with_control_ack_sender(NonZeroUsize::new(4).unwrap(), acks);
    let router = FrontendControl::new(broker.control_router());
    let mut queue = SessionControlQueue::default();
    let mut completions = Vec::new();
    queue.enqueue(configure(1), now).unwrap();
    // No client is registered: the real router queues ClientGone while dispatch
    // runs, after this turn has already consumed available acknowledgements.
    queue
        .service(&router, &receiver, now, &mut completions)
        .unwrap();
    assert_eq!(queue.metrics().dispatched, 1);
    assert_eq!(queue.pending_len(), 1);
    assert!(completions.is_empty());
    assert_eq!(
        state.decision(now, with_controls(&queue)),
        SessionQuiescenceDecision::Pending
    );

    queue
        .service(
            &router,
            &receiver,
            now + Duration::from_millis(1),
            &mut completions,
        )
        .unwrap();
    assert_eq!(queue.metrics().stale_targets_retired, 1);
    assert!(queue.metrics().is_drained(queue.pending_len()));
    assert_eq!(
        state.decision(now + Duration::from_millis(1), with_controls(&queue)),
        SessionQuiescenceDecision::Complete
    );
}

#[cfg(all(target_os = "linux", feature = "native-session"))]
#[test]
fn native_windows_get_their_own_commands_and_hear_when_an_x_window_takes_the_focus() {
    use sophia_session::session_control::SessionControlSender as _;
    let (acks, receiver) = sync_channel(4);
    let broker =
        XServerFrontendRouteBroker::with_control_ack_sender(NonZeroUsize::new(4).unwrap(), acks);
    let mut router = FrontendControl::new(broker.control_router());
    let owner = sophia_wake::Wake::new().unwrap();
    let (sender, native) = std::sync::mpsc::channel();
    router.serve_native_windows(sender, owner.notifier());
    let focus = |client| AuthorityClientControlCommand {
        client: AuthorityClientId::from_raw(client),
        command: AuthorityControlCommand::FocusSurface {
            transaction: TransactionId::from_raw(1),
            surface: SurfaceId::new(1, 1),
        },
    };
    let mut other = configure(7);
    router.try_send_control(other).unwrap();
    assert!(native.try_recv().is_err(), "the X frontend's own business");
    router.try_send_control(focus(7)).unwrap();
    assert_eq!(native.try_recv().unwrap(), focus(7));
    // The X frontend answered both, for a client that it does not have.
    assert!(receiver.try_recv().is_ok() && receiver.try_recv().is_ok());
    other.client = AuthorityClientId::from_raw(1 << 62);
    for command in [other, focus(1 << 62)] {
        router.try_send_control(command).unwrap();
        assert_eq!(native.try_recv().unwrap(), command);
        assert!(
            receiver.try_recv().is_err(),
            "it never reached the X frontend"
        );
    }
    drop(native);
    assert!(router.try_send_control(other).is_err());
}

#[test]
fn delayed_ack_and_followup_layout_control_each_hold_quiescence_open() {
    let now = Instant::now();
    let state = quiescing(now);
    let (sender, commands) = sync_channel(4);
    let (acks, receiver) = sync_channel(4);
    let mut queue = SessionControlQueue::default();
    let mut completions = Vec::new();
    for sequence in 1..=2 {
        let turn = now + Duration::from_millis(sequence * 10);
        // The second control represents layout progress produced by the first
        // completion, after the acknowledgement service returned to its owner.
        queue.enqueue(configure(sequence), turn).unwrap();
        queue
            .service(&sender, &receiver, turn, &mut completions)
            .unwrap();
        assert_eq!(
            state.decision(turn, with_controls(&queue)),
            SessionQuiescenceDecision::Pending
        );
        let command = commands.try_recv().unwrap();
        queue
            .service(
                &sender,
                &receiver,
                turn + Duration::from_millis(2),
                &mut completions,
            )
            .unwrap();
        assert_eq!(
            state.decision(turn, with_controls(&queue)),
            SessionQuiescenceDecision::Pending
        );
        acks.send(acknowledge(command, AuthorityControlOutcome::Delivered))
            .unwrap();
        queue
            .service(
                &sender,
                &receiver,
                turn + Duration::from_millis(3),
                &mut completions,
            )
            .unwrap();
    }
    assert_eq!(queue.metrics().delivered, 2);
    assert!(queue.metrics().is_drained(queue.pending_len()));
    assert_eq!(
        state.decision(now + Duration::from_millis(23), with_controls(&queue)),
        SessionQuiescenceDecision::Complete
    );
}

#[test]
fn input_release_barrier_blocks_shutdown_without_extending_quiescence_deadline() {
    let now = Instant::now();
    let state = quiescing(now);
    let (sender, commands) = sync_channel(4);
    let (_acks, receiver) = sync_channel(4);
    let mut queue = SessionControlQueue::default();
    let mut completions = Vec::new();
    queue.enqueue(configure(1), now).unwrap();
    queue
        .service_when(&sender, &receiver, now, &mut completions, false)
        .unwrap();
    assert!(commands.try_recv().is_err());
    assert_eq!(
        state.decision(now, with_controls(&queue)),
        SessionQuiescenceDecision::Pending
    );
    assert_eq!(
        state.decision(now + Duration::from_secs(2), with_controls(&queue)),
        SessionQuiescenceDecision::TimedOut
    );

    // A released input barrier permits dispatch, but does not settle the control.
    queue
        .service_when(
            &sender,
            &receiver,
            now + Duration::from_millis(1),
            &mut completions,
            true,
        )
        .unwrap();
    assert!(commands.try_recv().is_ok());
    assert_eq!(
        state.decision(now + Duration::from_millis(1), with_controls(&queue)),
        SessionQuiescenceDecision::Pending
    );
}

#[test]
fn missing_acknowledgements_and_rejections_remain_failed_terminal_accounting() {
    for outcome in [None, Some(AuthorityControlOutcome::AuthorityRejected)] {
        let now = Instant::now();
        let (sender, commands) = sync_channel(4);
        let (acks, receiver) = sync_channel(4);
        let mut queue = SessionControlQueue::default();
        let mut completions = Vec::new();
        queue.enqueue(configure(1), now).unwrap();
        queue
            .service(&sender, &receiver, now, &mut completions)
            .unwrap();
        let command = commands.try_recv().unwrap();
        if let Some(outcome) = outcome {
            acks.send(acknowledge(command, outcome)).unwrap();
        }
        queue
            .service(
                &sender,
                &receiver,
                now + SESSION_CONTROL_ACKNOWLEDGEMENT_TIMEOUT,
                &mut completions,
            )
            .unwrap();
        assert_eq!(completions.len(), 1);
        let failure = completions[0].failure.unwrap();
        assert!(!failure.is_stale_target_for(command.command.kind()));
        assert!(!queue.metrics().is_drained(queue.pending_len()));
    }
}

#[test]
fn unexpected_acknowledgement_still_fails_service_during_shutdown() {
    let now = Instant::now();
    let (sender, _commands) = sync_channel(4);
    let (acks, receiver) = sync_channel(4);
    let mut queue = SessionControlQueue::default();
    let mut completions = Vec::new();
    acks.send(acknowledge(
        configure(99),
        AuthorityControlOutcome::Delivered,
    ))
    .unwrap();
    assert_eq!(
        queue.service(&sender, &receiver, now, &mut completions),
        Err(SessionControlFailure::UnexpectedAcknowledgement)
    );
    assert!(!queue.metrics().is_drained(queue.pending_len()));
}

fn window(client: u64, index: u32) -> (Program, SurfaceId) {
    let program = Program {
        client: AuthorityClientId::from_raw(client),
        admission: None,
        process: None,
    };
    (program, SurfaceId::new(index, 1))
}

#[test]
fn a_logout_asks_every_window_once_and_ends_with_the_last_program() {
    let start = Instant::now();
    let windows = (0..40).map(|index| window(u64::from(index / 2) + 1, index + 1));
    let mut wait = LogoutWait::new(start, windows);
    let asked: Vec<_> = std::iter::from_fn(|| wait.ask()).collect();
    assert_eq!(asked.len(), 40);
    assert_eq!(wait.ask(), None);
    assert_eq!(wait.left(), 20);

    assert!(!wait.step(start, None, |program| program.client.raw() != 7));
    assert_eq!(wait.left(), 1);
    assert!(wait.step(start, None, |_| true));
    assert_eq!((wait.over(), wait.left()), (Some("ended"), 0));
}

#[test]
fn a_program_that_stays_costs_a_logout_the_whole_time_and_no_more() {
    let start = Instant::now();
    let mut wait = LogoutWait::new(start, [window(1, 1), window(2, 2)]);
    let almost = start + LOGOUT_WAIT - Duration::from_millis(1);
    // One program ending late does not give the other more time.
    assert!(!wait.step(almost, None, |program| program.client.raw() == 1));
    assert!(wait.step(start + LOGOUT_WAIT, None, |_| false));
    assert_eq!((wait.over(), wait.left()), (Some("time"), 1));
}

#[test]
fn a_logout_does_not_wait_for_a_window_that_cannot_be_asked() {
    let start = Instant::now();
    let mut wait = LogoutWait::new(start, [window(1, 1), window(2, 2)]);
    wait.cannot_ask(SurfaceId::new(1, 1));
    assert!(!wait.step(start, None, |_| false));
    wait.cannot_ask(SurfaceId::new(2, 1));
    assert!(wait.step(start, None, |_| false));
    assert_eq!(wait.over(), Some("ended"));
    assert!(LogoutWait::new(start, []).step(start, None, |_| false));
}

#[test]
fn a_logout_that_is_cut_stays_over_for_its_first_reason() {
    let start = Instant::now();
    let mut wait = LogoutWait::new(start, [window(1, 1)]);
    assert!(wait.step(start, Some("again"), |_| false));
    assert!(wait.step(start + LOGOUT_WAIT, None, |_| true));
    assert_eq!((wait.over(), wait.left()), (Some("again"), 1));
}
