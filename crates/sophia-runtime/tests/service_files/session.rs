//! `session`, which Session supplies and acts on itself.
use super::*;

const ALL: SessionFacts = SessionFacts {
    can_lock: true,
    can_log_out: true,
};

fn bar(service: &HostServices, epoch: u64, actions: &[ServiceId]) -> Peer {
    let access = ServiceAccess::Reader {
        services: vec![ServiceId::Session],
        actions: actions.to_vec(),
    };
    let mut bar = Peer::with(service, epoch, access);
    bar.export.set_component(7);
    bar.negotiate_up_to(SERVICE_FILE_REVISION);
    bar.drain();
    bar
}

/// A service that offers both actions, and one bar that may use them.
fn session() -> (HostServices, Peer) {
    let service = HostServices::new(false);
    service.state().session.offer(ALL);
    let bar = bar(&service, 1, &[ServiceId::Session]);
    (service, bar)
}

fn seen(bar: &mut Peer) -> (u64, ServiceState<SessionFacts>) {
    match decode_service_file_object(&bar.read(Node::Session).unwrap()).unwrap() {
        (
            _,
            ServiceFileObject::Session {
                target_generation,
                state,
                ..
            },
        ) => (target_generation, state),
        other => panic!("{other:?}"),
    }
}

fn submit(bar: &mut Peer, target_generation: u64, action: SessionAction) -> Result<u32, Errno> {
    bar.submit(ServiceFileCandidate::SessionAction {
        target_generation,
        action,
    })
}

fn act(bar: &mut Peer, action: SessionAction) -> Result<u32, Errno> {
    let target = seen(bar).0;
    submit(bar, target, action)
}

fn results(bar: &mut Peer) -> Vec<ActionOutcome> {
    let result = |event| match event {
        ServiceFileEvent::ActionResult { outcome, .. } => Some(outcome),
        _ => None,
    };
    bar.drain().into_iter().filter_map(result).collect()
}

#[test]
fn a_bar_learns_what_could_start_and_of_each_change_once() {
    let service = HostServices::new(false);
    let mut bar = bar(&service, 1, &[]);
    let (first, state) = seen(&mut bar);
    assert_eq!(state, Waiting, "Session has not said yet");
    service.state().session.offer(ALL);
    let (second, state) = seen(&mut bar);
    assert_eq!(state, Available(ALL));
    assert_ne!(first, second);
    assert_eq!(published(&bar.drain()), [ServiceId::Session]);
    service.state().session.offer(ALL);
    assert_eq!(seen(&mut bar).0, second);
    assert_eq!(published(&bar.drain()), []);
    service.state().session.offer(SessionFacts::default());
    let (third, state) = seen(&mut bar);
    assert_eq!(state, Available(SessionFacts::default()));
    assert_ne!(second, third);
}

#[test]
fn an_older_client_neither_sees_nor_uses_it() {
    let service = HostServices::new(false);
    service.state().session.offer(ALL);
    let access = ServiceAccess::Reader {
        services: vec![ServiceId::Session],
        actions: vec![ServiceId::Session],
    };
    let mut bar = Peer::with(&service, 1, access);
    bar.negotiate_up_to(4);
    assert_eq!(published(&bar.drain()), []);
    assert_eq!(bar.read(Node::Session), Err(Errno::EACCES));
    assert_eq!(submit(&mut bar, 2, SessionAction::Lock), Err(Errno::EACCES));
}

#[test]
fn each_refusal_changes_nothing() {
    let (service, mut bar) = session();
    let mut reader = super::session::bar(&service, 2, &[]);
    assert_eq!(act(&mut reader, SessionAction::Lock), Err(Errno::EACCES));
    let old = seen(&mut bar).0;
    service.state().session.offer(SessionFacts {
        can_lock: true,
        can_log_out: false,
    });
    assert_eq!(
        submit(&mut bar, old, SessionAction::Lock),
        Err(Errno::ESTALE)
    );
    assert_eq!(act(&mut bar, SessionAction::LogOut), Err(Errno::EINVAL));
    assert_eq!(service.state().session.take(), None);
    act(&mut bar, SessionAction::Lock).unwrap();
    bar.drain();
    assert_eq!(act(&mut bar, SessionAction::Lock), Err(Errno::EAGAIN));
}

#[test]
fn session_takes_an_action_once_and_the_bar_hears_once() {
    let (service, mut bar) = session();
    act(&mut bar, SessionAction::LogOut).unwrap();
    let (id, action) = service.state().session.take().unwrap();
    assert_eq!(action, SessionAction::LogOut);
    assert_eq!(service.state().session.take(), None);
    assert_eq!(results(&mut bar), []);
    service.state().session.finish(id, ActionOutcome::Done);
    service.state().session.finish(id, ActionOutcome::Failed);
    assert_eq!(results(&mut bar), [ActionOutcome::Done]);
    assert_eq!(results(&mut bar), []);
}

#[test]
fn a_cancelled_question_makes_its_component_wait_even_over_a_new_connection() {
    let (service, mut bar) = session();
    let now = Instant::now();
    act(&mut bar, SessionAction::LogOut).unwrap();
    let (id, _) = service.state().session.take().unwrap();
    service.state().session.cancel(id, now);
    assert_eq!(results(&mut bar), [ActionOutcome::Refused]);
    assert_eq!(act(&mut bar, SessionAction::LogOut), Err(Errno::EAGAIN));
    drop(bar);
    let mut again = super::session::bar(&service, 2, &[ServiceId::Session]);
    assert_eq!(act(&mut again, SessionAction::LogOut), Err(Errno::EAGAIN));
    let mut other = super::session::bar(&service, 3, &[ServiceId::Session]);
    other.export.set_component(8);
    act(&mut other, SessionAction::LogOut).unwrap();
    // The wait is over once its time has passed.
    let (id, _) = service.state().session.take().unwrap();
    let past = now - Duration::from_secs(10);
    service.state().session.cancel(id, past);
    other.drain();
    act(&mut other, SessionAction::LogOut).unwrap();
}

#[test]
fn a_lock_needs_no_question_and_is_not_held_back_by_one() {
    let (service, mut bar) = session();
    act(&mut bar, SessionAction::LogOut).unwrap();
    let (id, _) = service.state().session.take().unwrap();
    service.state().session.cancel(id, Instant::now());
    bar.drain();
    act(&mut bar, SessionAction::Lock).unwrap();
}

#[test]
fn a_lock_cancels_a_question_and_answers_the_lock_action() {
    for (action, outcome) in [
        (SessionAction::LogOut, ActionOutcome::Refused),
        (SessionAction::Lock, ActionOutcome::Done),
    ] {
        let (service, mut bar) = session();
        let before = seen(&mut bar).0;
        act(&mut bar, action).unwrap();
        let (id, _) = service.state().session.take().unwrap();
        service.state().set_locked(true, Instant::now());
        assert!(!service.state().session.outstanding(id));
        assert_eq!(results(&mut bar), [outcome]);
        assert_eq!(bar.read(Node::Session), Err(Errno::EAGAIN), "hidden");
        assert_eq!(
            submit(&mut bar, before, action),
            Err(match action {
                SessionAction::Lock => Errno::ESTALE,
                SessionAction::LogOut => Errno::EAGAIN,
            })
        );
        service.state().set_locked(false, Instant::now());
        let (after, state) = seen(&mut bar);
        assert_eq!(state, Available(ALL));
        assert_ne!(before, after);
    }
}

#[test]
fn a_bar_that_leaves_does_not_withdraw_its_action() {
    let (service, mut bar) = session();
    act(&mut bar, SessionAction::LogOut).unwrap();
    drop(bar);
    let (id, _) = service.state().session.take().unwrap();
    let mut next = super::session::bar(&service, 2, &[ServiceId::Session]);
    assert_eq!(act(&mut next, SessionAction::Lock), Err(Errno::EAGAIN));
    service.state().session.finish(id, ActionOutcome::Refused);
    assert_eq!(results(&mut next), []);
    act(&mut next, SessionAction::Lock).unwrap();
}
