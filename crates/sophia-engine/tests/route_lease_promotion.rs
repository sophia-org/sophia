use sophia_engine::{
    ApplicationRouteLease, ApplicationRouteLeaseBinding, ApplicationRouteLeaseCandidate,
    ApplicationRouteLeaseError, ApplicationRouteLeaseOrigin, ApplicationRouteLeasePhase,
    ApplicationRouteLeaseState, ApplicationRouteScope,
};
use sophia_protocol::{
    ClientAdmissionId, DeviceId, NamespaceId, NamespaceProfile, OutputId, SeatId, SurfaceId,
};

fn click() -> ApplicationRouteLeaseCandidate {
    ApplicationRouteLeaseCandidate {
        seat: SeatId::from_raw(1),
        origin: ApplicationRouteLeaseOrigin::PointerBoundary,
        target_surface: SurfaceId::new(40, 3),
        admission: ClientAdmissionId::from_raw(7),
        scope: ApplicationRouteScope {
            profile: NamespaceProfile::Confined,
            authority: NamespaceId::from_raw(4),
        },
        authority_session_epoch: 9,
        binding: ApplicationRouteLeaseBinding::Bound {
            output: OutputId::from_raw(2),
            revision: 11,
        },
        initiating_device: Some(DeviceId::from_raw(5)),
        initiating_button: Some(0x110),
    }
}

#[test]
fn own_click_can_become_explicit_before_or_after_its_confirmation_arrives() {
    for confirmed in [false, true] {
        let mut state = ApplicationRouteLeaseState::default();
        let first = state.begin_provisional(click()).unwrap();
        if confirmed {
            state
                .confirm(
                    first.identity,
                    first.target_surface,
                    first.admission,
                    first.authority_session_epoch,
                )
                .unwrap();
        }
        let candidate = ApplicationRouteLeaseCandidate {
            origin: ApplicationRouteLeaseOrigin::ExplicitPointer,
            initiating_device: None,
            initiating_button: None,
            ..click()
        };
        let next = state
            .replace_explicit_provisional(first.identity, candidate)
            .unwrap();
        assert_ne!(next.identity, first.identity);
        assert_eq!(next.phase, ApplicationRouteLeasePhase::Provisional);
        assert!(
            state
                .confirm(
                    first.identity,
                    first.target_surface,
                    first.admission,
                    first.authority_session_epoch
                )
                .is_err()
        );
        assert!(
            state
                .frontend_release(first.identity, first.admission)
                .is_err()
        );
        let next = state
            .confirm(
                next.identity,
                next.target_surface,
                next.admission,
                next.authority_session_epoch,
            )
            .unwrap();
        // Physical button release is not an explicit ungrab.
        assert_eq!(
            state.frontend_release(next.identity, next.admission),
            Err(ApplicationRouteLeaseError::InvalidOrigin)
        );
        assert_eq!(state.lease(next.identity.seat), Some(next));
        state
            .request_exact_release(next.identity, next.admission, 10)
            .unwrap();
        state
            .acknowledge_release(next.identity, next.admission)
            .unwrap();
        assert!(state.lease(next.identity.seat).is_none());
    }
}

#[test]
fn click_promotion_cannot_change_owner_scope_epoch_or_replace_a_releasing_lease() {
    let mut state = ApplicationRouteLeaseState::default();
    let first = state.begin_provisional(click()).unwrap();
    state
        .confirm(
            first.identity,
            first.target_surface,
            first.admission,
            first.authority_session_epoch,
        )
        .unwrap();
    let original = state.clone();
    let candidate = ApplicationRouteLeaseCandidate {
        origin: ApplicationRouteLeaseOrigin::ExplicitPointer,
        initiating_device: None,
        initiating_button: None,
        ..click()
    };
    for bad in [
        ApplicationRouteLeaseCandidate {
            admission: ClientAdmissionId::from_raw(8),
            ..candidate
        },
        ApplicationRouteLeaseCandidate {
            scope: ApplicationRouteScope {
                authority: NamespaceId::from_raw(5),
                ..candidate.scope
            },
            ..candidate
        },
        ApplicationRouteLeaseCandidate {
            authority_session_epoch: 10,
            ..candidate
        },
        ApplicationRouteLeaseCandidate {
            seat: SeatId::from_raw(2),
            ..candidate
        },
    ] {
        assert!(
            state
                .replace_explicit_provisional(first.identity, bad)
                .is_err()
        );
        assert_eq!(state, original);
    }
    state.request_release(first.identity.seat, 20).unwrap();
    let releasing = state.clone();
    assert_eq!(
        state.replace_explicit_provisional(first.identity, candidate),
        Err(ApplicationRouteLeaseError::InvalidPhase)
    );
    assert_eq!(state, releasing);
}

fn explicit() -> ApplicationRouteLeaseCandidate {
    ApplicationRouteLeaseCandidate {
        origin: ApplicationRouteLeaseOrigin::ExplicitPointer,
        initiating_device: None,
        initiating_button: None,
        ..click()
    }
}

/// `presses` presses of one client, each after the click before it was over.
fn run_of(presses: usize) -> (ApplicationRouteLeaseState, Vec<ApplicationRouteLease>) {
    let mut state = ApplicationRouteLeaseState::default();
    let mut run = vec![state.begin_provisional(click()).unwrap()];
    while run.len() < presses {
        state.settle_boundary(run[run.len() - 1].identity, false);
        run.push(state.follow_finished_click(click()).unwrap());
    }
    (state, run)
}

#[test]
fn a_press_follows_only_a_finished_click_of_its_own_client() {
    let (mut state, run) = run_of(1);
    let held = state.clone();
    assert!(state.follow_finished_click(click()).is_err(), "still held");
    assert_eq!(state, held);

    state.settle_boundary(run[0].identity, false);
    let finished = state.clone();
    for other in [
        ApplicationRouteLeaseCandidate {
            admission: ClientAdmissionId::from_raw(8),
            ..click()
        },
        ApplicationRouteLeaseCandidate {
            authority_session_epoch: 10,
            ..click()
        },
    ] {
        assert!(state.follow_finished_click(other).is_err());
        assert_eq!(state, finished);
    }

    let next = state.follow_finished_click(click()).unwrap();
    assert_eq!(next.run_start, run[0].identity.frontend_sequence);
    // The late notices of the first click change nothing.
    let first = run[0];
    assert!(
        state
            .confirm(
                first.identity,
                first.target_surface,
                first.admission,
                first.authority_session_epoch
            )
            .is_err()
    );
    assert!(
        state
            .frontend_release(first.identity, first.admission)
            .is_err()
    );
    assert_eq!(state.lease(next.identity.seat), Some(next));

    state.take_back_press(next.identity, Some(first));
    assert_eq!(state.lease(next.identity.seat), Some(first));
    assert_eq!(state.finished_click(next.identity.seat), Some(first));
}

#[test]
fn a_grab_may_name_any_press_of_the_run_and_no_other() {
    for named in 0..3 {
        let (mut state, run) = run_of(3);
        let grab = state
            .replace_explicit_provisional(run[named].identity, explicit())
            .unwrap();
        assert_eq!(grab.origin, ApplicationRouteLeaseOrigin::ExplicitPointer);
        assert_eq!(grab.run_start, grab.identity.frontend_sequence);
    }

    // A click before the run: its release was heard, so the next press began a
    // run of its own.
    let mut state = ApplicationRouteLeaseState::default();
    let before = state.begin_provisional(click()).unwrap();
    state
        .frontend_release(before.identity, before.admission)
        .unwrap();
    let first = state.begin_provisional(click()).unwrap();
    state.settle_boundary(first.identity, false);
    let next = state.follow_finished_click(click()).unwrap();
    let mut later = next.identity;
    later.frontend_sequence += 1;
    let mut old_epoch = first.identity;
    old_epoch.control_epoch += 1;
    let current = state.clone();
    for identity in [before.identity, later, old_epoch] {
        assert!(
            state
                .replace_explicit_provisional(identity, explicit())
                .is_err()
        );
        assert_eq!(state, current);
    }
    for other in [
        ApplicationRouteLeaseCandidate {
            admission: ClientAdmissionId::from_raw(8),
            ..explicit()
        },
        ApplicationRouteLeaseCandidate {
            authority_session_epoch: 10,
            ..explicit()
        },
    ] {
        assert!(
            state
                .replace_explicit_provisional(first.identity, other)
                .is_err()
        );
        assert_eq!(state, current);
    }

    state.request_release(next.identity.seat, 20).unwrap();
    assert_eq!(
        state.replace_explicit_provisional(first.identity, explicit()),
        Err(ApplicationRouteLeaseError::InvalidPhase)
    );

    // An explicit grab is no press: only its own name replaces it.
    let (mut state, run) = run_of(2);
    let grab = state
        .replace_explicit_provisional(run[0].identity, explicit())
        .unwrap();
    assert!(
        state
            .replace_explicit_provisional(run[1].identity, explicit())
            .is_err()
    );
    assert_eq!(state.lease(grab.identity.seat), Some(grab));
}

#[test]
fn an_explicit_grab_still_acknowledges_engine_ordered_scope_exit() {
    let mut state = ApplicationRouteLeaseState::default();
    let lease = state
        .begin_provisional(ApplicationRouteLeaseCandidate {
            origin: ApplicationRouteLeaseOrigin::ExplicitPointer,
            initiating_device: None,
            initiating_button: None,
            ..click()
        })
        .unwrap();
    state
        .confirm(
            lease.identity,
            lease.target_surface,
            lease.admission,
            lease.authority_session_epoch,
        )
        .unwrap();
    state.request_release(lease.identity.seat, 20).unwrap();
    state
        .frontend_release(lease.identity, lease.admission)
        .unwrap();
    assert!(state.lease(lease.identity.seat).is_none());
}
