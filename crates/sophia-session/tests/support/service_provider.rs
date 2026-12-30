//! The provider's launches with a real Factotum and sandbox. The clock is
//! supplied, so the retry delays pass without waiting for them.
#![cfg(test)]
use super::*;
use crate::live_session::tests::{lock_provider_factotum as factotum, service_peer};

struct Fixture {
    auth: factotum::Fixture,
    provider: ServiceProvider,
    wake: sophia_wake::Wake,
    /// How far the supplied clock is ahead.
    ahead: Duration,
}

impl Fixture {
    fn new(label: &str, program: &str) -> Self {
        let auth = factotum::Fixture::new();
        let directory =
            std::env::temp_dir().join(format!("service-{label}-{}", std::process::id()));
        let provider = ServiceProvider::prepare(
            &sophia_config::ServiceProviderConfig {
                id: "facts".into(),
                service: sophia_config::ServiceName::System,
                executable: program.into(),
            },
            &directory,
            Path::new(sophia_runtime::DEFAULT_BUBBLEWRAP_PATH),
            sophia_protocol::NamespaceId::from_raw(2),
            auth.coordinator.endpoint(),
        )
        .unwrap();
        Self {
            auth,
            provider,
            wake: sophia_wake::Wake::new().unwrap(),
            ahead: Duration::ZERO,
        }
    }

    fn now(&self) -> Instant {
        Instant::now() + self.ahead
    }

    fn turn(&mut self) {
        self.auth.tick();
        let now = self.now();
        self.provider
            .poll(now, &mut self.auth.coordinator, self.wake.notifier());
    }

    fn until(&mut self, what: &str, done: impl Fn(&ServiceProvider) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(&self.provider) {
            assert!(Instant::now() < deadline, "{what}");
            self.turn();
        }
    }

    /// The delay before the next launch, once this one has failed and been reaped.
    fn delay(&mut self) -> Duration {
        self.until("reaped", |p| matches!(p.state, State::Due(_)));
        let State::Due(at) = self.provider.state else {
            unreachable!()
        };
        at.saturating_duration_since(self.now())
    }
}

fn running(provider: &ServiceProvider) -> bool {
    matches!(provider.state, State::Running { .. })
}

#[test]
fn four_failed_launches_wait_longer_each_time_and_then_stop() {
    let mut fixture = Fixture::new("retry", "/usr/bin/false");
    for seconds in [1, 5, 30] {
        fixture.until("launched", |p| {
            !matches!(p.state, State::Due(_) | State::Stopped)
        });
        let delay = fixture.delay();
        let expected = Duration::from_secs(seconds);
        assert!(
            delay <= expected && delay > expected - Duration::from_millis(500),
            "{delay:?} for {expected:?}"
        );
        // Nothing starts before the delay has passed.
        fixture.turn();
        assert!(matches!(fixture.provider.state, State::Due(_)));
        fixture.ahead += expected;
    }
    fixture.until("stopped", |p| matches!(p.state, State::Stopped));
    fixture.ahead += Duration::from_secs(3600);
    for _ in 0..5 {
        fixture.turn();
        assert!(matches!(fixture.provider.state, State::Stopped));
    }
}

#[test]
fn a_provider_that_never_connects_is_one_failure_and_is_reaped() {
    let mut fixture = Fixture::new("mute", "/usr/bin/sleep");
    fixture.provider.spec = fixture.provider.spec.clone().arg("30");
    fixture.until("running", running);
    fixture.ahead = Duration::from_secs(10);
    fixture.turn();
    assert!(matches!(fixture.provider.state, State::Retiring(..)));
    assert!(fixture.delay() <= Duration::from_secs(1));
    fixture.ahead += Duration::from_secs(1);
    fixture.until("running again", running);
}

#[test]
fn an_exit_clears_the_value_and_the_next_launch_supplies_another() {
    let program = std::env::current_exe().unwrap();
    let mut fixture = Fixture::new("exit", program.to_str().unwrap());
    let child = concat!(module_path!(), "::provider_child");
    let mut spec = fixture.provider.spec.clone();
    let domain = spec.protection_domain.take().unwrap();
    fixture.provider.spec = spec
        .protection_domain(domain.path(ProtectionPath::read_only(&program)).unwrap())
        .arg("--ignored")
        .arg("--exact")
        .arg(child.split_once("::").unwrap().1)
        .arg("--nocapture");
    let service = fixture.provider.service().clone();
    service.state().set_readers(1, Instant::now());
    let available = |p: &ServiceProvider| {
        matches!(
            p.service.state().current().1,
            sophia_protocol::service_files::ServiceState::Available(_)
        )
    };
    for _ in 0..2 {
        fixture.until("available", available);
        // The child leaves when a lock ends the demand for its value.
        fixture.provider.set_locked(true, fixture.now());
        assert!(!available(&fixture.provider));
        assert!(fixture.delay() <= Duration::from_secs(5));
        assert!(service.state().demand().is_none());
        // The next launch is a real second later: Factotum has its own clock.
        fixture.provider.set_locked(false, fixture.now());
    }
}

#[test]
#[ignore = "run by its parent test inside a provider sandbox"]
fn provider_child() {
    use sophia_protocol::service_files::{ServiceFileCandidate, ServiceState, SystemFacts};
    let mut peer = service_peer::Peer::sign_in(b"provider");
    let demand_generation = peer.demand(true);
    peer.submit(ServiceFileCandidate::SystemSnapshot {
        demand_generation,
        state: ServiceState::Available(SystemFacts {
            cpu_busy_permille: Some(250),
            logical_cpus: Some(8),
            memory: None,
            swap: None,
        }),
    });
    peer.demand(false);
}
