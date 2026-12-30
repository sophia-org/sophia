//! Demand, expiry, lock and retry rules for one service, on a supplied clock.
use std::time::{Duration, Instant};

use sophia_9p::Errno;
use sophia_protocol::service_files::ServiceId;
use sophia_protocol::service_files::ServiceState::{Available, Unsupported, Waiting};
use sophia_runtime::service_state::*;

const EPOCH: u64 = 5;

fn after(start: Instant, millis: u64) -> Instant {
    start + Duration::from_millis(millis)
}

/// Unlocked, with one reader and a provider that has just negotiated.
fn running(start: Instant) -> GrantedService<u32> {
    let mut service = GrantedService::new(ServiceId::System, false);
    service.set_readers(1, start);
    service.provider_ready(EPOCH, start).unwrap();
    service
}

fn demand(service: &GrantedService<u32>) -> (u64, bool) {
    let demand = service.demand().unwrap();
    (demand.generation, demand.active)
}

#[test]
fn nothing_is_asked_for_without_a_reader() {
    let t = Instant::now();
    let mut service = GrantedService::new(ServiceId::System, false);
    service.provider_ready(EPOCH, t).unwrap();
    assert_eq!(demand(&service), (1, false));
    assert_eq!(
        service.submit(EPOCH, 1, Available(1), t),
        Err(Errno::ESTALE)
    );
    assert_eq!(service.deadline(), None);

    service.set_readers(1, t);
    assert_eq!(demand(&service), (2, true));
    service.set_readers(2, t);
    assert_eq!(
        demand(&service),
        (2, true),
        "a second reader changes nothing"
    );
    service.submit(EPOCH, 2, Available(1), t).unwrap();

    service.set_readers(0, t);
    assert_eq!(demand(&service), (3, false));
    assert_eq!(service.current().1, Waiting);
}

#[test]
fn a_candidate_must_answer_the_current_demand_and_connection() {
    let t = Instant::now();
    let mut service = running(t);
    let before = service.current();
    for (epoch, generation) in [(EPOCH, 0), (EPOCH, 2), (EPOCH + 1, 1)] {
        assert_eq!(
            service.submit(epoch, generation, Available(1), t),
            Err(Errno::ESTALE)
        );
    }
    assert_eq!(service.current(), before);
    service.submit(EPOCH, 1, Available(1), t).unwrap();
    assert_eq!(service.current().1, Available(1));
}

#[test]
fn every_kind_of_report_is_rate_limited() {
    let t = Instant::now();
    let mut service = running(t);
    service.submit(EPOCH, 1, Waiting, t).unwrap();
    assert_eq!(
        service.submit(EPOCH, 1, Available(1), after(t, 999)),
        Err(Errno::EAGAIN)
    );
    // A new demand generation does not open the limit early.
    service.set_readers(0, after(t, 999));
    service.set_readers(1, after(t, 999));
    assert_eq!(
        service.submit(EPOCH, 3, Available(1), after(t, 999)),
        Err(Errno::EAGAIN)
    );
    service
        .submit(EPOCH, 3, Available(1), after(t, 1000))
        .unwrap();
}

#[test]
fn silence_withdraws_facts_and_then_fails_the_provider() {
    let t = Instant::now();
    let mut service = running(t);
    service
        .submit(EPOCH, 1, Available(1), after(t, 500))
        .unwrap();
    assert_eq!(service.deadline(), Some(after(t, 3500)));
    assert_eq!(service.expire(after(t, 3499)), ServiceHealth::Running);
    assert_eq!(service.current().1, Available(1));

    assert_eq!(service.expire(after(t, 3500)), ServiceHealth::Running);
    let (revision, state) = service.current();
    assert_eq!(state, Waiting);
    assert_eq!(service.deadline(), Some(after(t, 30_500)));
    assert_eq!(service.expire(after(t, 30_499)), ServiceHealth::Running);
    assert_eq!(service.current().0, revision, "withdrawn once");
    assert_eq!(service.expire(after(t, 30_500)), ServiceHealth::Failed);
}

#[test]
fn a_provider_that_never_reports_fails_from_its_first_demand() {
    let t = Instant::now();
    let mut service = running(t);
    assert_eq!(service.expire(after(t, 30_000)), ServiceHealth::Failed);

    // Time without demand is not silence.
    let mut idle = GrantedService::<u32>::new(ServiceId::System, false);
    idle.provider_ready(EPOCH, t).unwrap();
    assert_eq!(idle.expire(after(t, 90_000)), ServiceHealth::Running);
    idle.set_readers(1, after(t, 90_000));
    assert_eq!(idle.expire(after(t, 119_999)), ServiceHealth::Running);
    assert_eq!(idle.expire(after(t, 120_000)), ServiceHealth::Failed);
}

#[test]
fn no_facts_from_before_or_during_a_lock_survive_it() {
    let t = Instant::now();
    let mut service = running(t);
    service.submit(EPOCH, 1, Available(1), t).unwrap();
    service.set_locked(true, after(t, 10));
    assert!(!service.published());
    assert_eq!(service.current().1, Waiting);
    assert_eq!(demand(&service), (2, false));
    for generation in [1, 2] {
        assert_eq!(
            service.submit(EPOCH, generation, Available(2), after(t, 2000)),
            Err(Errno::ESTALE)
        );
    }

    service.set_locked(false, after(t, 90_000));
    assert!(service.published());
    assert_eq!(service.current().1, Waiting);
    assert_eq!(demand(&service), (3, true));
    assert_eq!(service.expire(after(t, 90_001)), ServiceHealth::Running);
    assert_eq!(
        service.submit(EPOCH, 1, Available(2), after(t, 90_001)),
        Err(Errno::ESTALE)
    );

    // An unlock without a reader asks for nothing.
    service.set_locked(true, after(t, 91_000));
    service.set_readers(0, after(t, 91_000));
    service.set_locked(false, after(t, 92_000));
    assert_eq!(demand(&service), (4, false));
}

#[test]
fn unsupported_is_final_for_its_connection() {
    let t = Instant::now();
    let mut service = running(t);
    service.submit(EPOCH, 1, Unsupported, t).unwrap();
    assert_eq!(demand(&service), (2, false));
    assert_eq!(service.deadline(), None);
    assert_eq!(service.expire(after(t, 90_000)), ServiceHealth::Running);
    service.set_locked(true, after(t, 90_000));
    service.set_locked(false, after(t, 91_000));
    service.set_readers(2, after(t, 91_000));
    assert_eq!(demand(&service), (2, false));
    assert_eq!(service.current().1, Unsupported);

    service.provider_ended(EPOCH);
    assert_eq!(service.current().1, Waiting);
    service.provider_ready(EPOCH + 1, after(t, 92_000)).unwrap();
    assert_eq!(demand(&service), (1, true));
}

#[test]
fn replacement_clears_the_old_value_and_ignores_late_reports() {
    let t = Instant::now();
    let mut service = running(t);
    service.submit(EPOCH, 1, Available(1), t).unwrap();
    assert_eq!(
        service.provider_ready(EPOCH + 1, t),
        Err(Errno::EINVAL),
        "the first connection has not ended"
    );
    service.provider_ended(EPOCH);
    assert_eq!(service.current().1, Waiting);
    assert_eq!(service.demand(), None);

    service.provider_ready(EPOCH + 1, after(t, 100)).unwrap();
    // The interval belongs to a connection, so the new one may report now.
    service
        .submit(EPOCH + 1, 1, Available(2), after(t, 100))
        .unwrap();
    service.provider_ended(EPOCH);
    assert_eq!(service.current().1, Available(2));
}

#[test]
fn an_expired_fact_is_withdrawn_before_a_late_candidate_replaces_it() {
    let t = Instant::now();
    let mut service = running(t);
    service.submit(EPOCH, 1, Available(1), t).unwrap();
    let (before, _) = service.current();
    service
        .submit(EPOCH, 1, Available(2), after(t, 5000))
        .unwrap();
    assert_eq!(service.current(), (before + 2, Available(2)));
    assert_eq!(service.deadline(), Some(after(t, 8000)));
}

#[test]
fn three_retries_then_stop_until_a_steady_run() {
    let t = Instant::now();
    let seconds = |value| Some(Duration::from_secs(value));
    let mut retry = ServiceRetry::default();
    for delay in [seconds(1), seconds(5), seconds(30), None, None] {
        assert_eq!(retry.failed(t), delay);
    }

    let mut retry = ServiceRetry::default();
    assert_eq!(retry.failed(t), seconds(1));
    retry.negotiated(t);
    assert_eq!(retry.failed(after(t, 599_999)), seconds(5));
    retry.negotiated(t);
    assert_eq!(retry.failed(after(t, 600_000)), seconds(1));
    // A launch that never negotiated cannot borrow the earlier steady run.
    assert_eq!(retry.failed(after(t, 1_300_000)), seconds(5));
}

#[test]
fn a_battery_may_be_silent_for_longer() {
    let t = Instant::now();
    let mut service = GrantedService::new(ServiceId::Battery, false);
    service.set_readers(1, t);
    service.provider_ready(EPOCH, t).unwrap();
    service.submit(EPOCH, 1, Available(1), t).unwrap();
    assert_eq!(service.expire(after(t, 29_999)), ServiceHealth::Running);
    assert_eq!(service.current().1, Available(1));
    assert_eq!(service.deadline(), Some(after(t, 30_000)));
    assert_eq!(service.expire(after(t, 30_000)), ServiceHealth::Running);
    assert_eq!(service.current().1, Waiting);
    assert_eq!(service.expire(after(t, 89_999)), ServiceHealth::Running);
    assert_eq!(service.expire(after(t, 90_000)), ServiceHealth::Failed);
}
