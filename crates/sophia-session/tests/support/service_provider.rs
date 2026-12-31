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
        Self::with_launcher(
            label,
            program,
            ServiceName::System,
            &Launcher::Bubblewrap(sophia_runtime::DEFAULT_BUBBLEWRAP_PATH.into()),
        )
    }

    fn with_launcher(
        label: &str,
        program: &str,
        service: ServiceName,
        launcher: &Launcher,
    ) -> Self {
        let auth = factotum::Fixture::new();
        let directory =
            std::env::temp_dir().join(format!("service-{label}-{}", std::process::id()));
        let provider = ServiceProvider::prepare(
            &sophia_config::ServiceProviderConfig {
                id: "facts".into(),
                service,
                executable: program.into(),
            },
            HostServices::new(false),
            &directory,
            launcher,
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
    check_retry_schedule(Fixture::new("retry", "/usr/bin/false"));
}

#[cfg(feature = "experimental-linux-services")]
#[test]
fn a_missing_native_image_keeps_the_private_transport_through_all_three_retries() {
    let fixture = Fixture::with_launcher(
        "native-missing-image",
        "/missing/sophia-system",
        ServiceName::System,
        &Launcher::Native,
    );
    assert!(!fixture.provider.transport.named());
    check_retry_schedule(fixture);
}

fn check_retry_schedule(mut fixture: Fixture) {
    let named = fixture.provider.transport.named();
    for seconds in [1, 5, 30] {
        fixture.until("launched", |p| {
            !matches!(p.state, State::Due(_) | State::Stopped)
        });
        let delay = fixture.delay();
        assert_eq!(fixture.provider.transport.named(), named);
        assert!(fixture.provider.service.state().system.demand().is_none());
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
        assert_eq!(fixture.provider.transport.named(), named);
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

fn publishing_provider(label: &str) -> Fixture {
    let program = std::env::current_exe().unwrap();
    let mut fixture = Fixture::new(label, program.to_str().unwrap());
    let child = concat!(module_path!(), "::provider_child");
    let mut spec = fixture.provider.spec.clone();
    let domain = spec.protection_domain.take().unwrap();
    fixture.provider.spec = spec
        .protection_domain(domain.path(ProtectionPath::read_only(&program)).unwrap())
        .arg("--ignored")
        .arg("--exact")
        .arg(child.split_once("::").unwrap().1)
        .arg("--nocapture");
    fixture
        .provider
        .service
        .state()
        .system
        .set_readers(1, Instant::now());
    fixture
}

fn available(provider: &ServiceProvider) -> bool {
    matches!(
        provider.service.state().system.current().1,
        sophia_protocol::service_files::ServiceState::Available(_)
    )
}

#[test]
fn logout_withdraws_facts_without_closing_the_live_providers_stream() {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::process::{Pid, PidfdFlags, pidfd_open};

    let mut fixture = publishing_provider("logout");
    fixture.until("available", available);
    let provider = &mut fixture.provider;
    let State::Running { child, .. } = &provider.state else {
        panic!("no running provider");
    };
    let pid = Pid::from_raw(child.supervisor.child_id().unwrap() as i32).unwrap();
    let exit = pidfd_open(pid, PidfdFlags::empty()).unwrap();
    let mut fds = [PollFd::new(&exit, PollFlags::IN)];
    let now = Instant::now();
    provider.transport.withdraw_for_shutdown(now);
    assert!(!available(provider));
    let mut connected = false;
    provider.transport.visit_poll_fds(|_| connected = true);
    assert!(connected);
    assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);

    // Final withdrawal is idempotent. The supervisor still owns the child.
    let host = provider.service.clone();
    drop(ServiceProviders {
        host,
        providers: vec![fixture.provider],
    });
    assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 1);
}

#[test]
fn an_exit_clears_the_value_and_the_next_launch_supplies_another() {
    let mut fixture = publishing_provider("exit");
    let service = fixture.provider.service.clone();
    for _ in 0..2 {
        fixture.until("available", available);
        // The child leaves when a lock ends the demand for its value.
        service.state().set_locked(true, fixture.now());
        assert!(!available(&fixture.provider));
        assert!(fixture.delay() <= Duration::from_secs(5));
        assert!(service.state().system.demand().is_none());
        // The next launch is a real second later: Factotum has its own clock.
        service.state().set_locked(false, fixture.now());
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

/// One service failing for good must not stop, or delay, another.
#[test]
fn each_configured_service_has_its_own_provider_and_retries() {
    let mut auth = factotum::Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let selection = |service: ServiceName, program: &str| sophia_config::ServiceProviderConfig {
        id: service.as_str().into(),
        service,
        executable: program.into(),
    };
    let base = std::env::temp_dir().join(format!("services-{}", std::process::id()));
    let mut raw = 1;
    let mut providers = ServiceProviders::prepare(
        &[
            selection(ServiceName::System, "/usr/bin/false"),
            selection(ServiceName::Battery, "/usr/bin/sleep"),
        ],
        &base,
        &Launcher::Bubblewrap(sophia_runtime::DEFAULT_BUBBLEWRAP_PATH.into()),
        || {
            raw += 1;
            Ok(sophia_protocol::NamespaceId::from_raw(raw))
        },
        || auth.coordinator.endpoint(),
    )
    .unwrap();
    let spec = &mut providers.providers[1].spec;
    *spec = spec.clone().arg("30");
    let deadline = Instant::now() + Duration::from_secs(10);
    let failed = |p: &ServiceProviders| matches!(p.providers[0].state, State::Due(at) if at > Instant::now());
    while !(failed(&providers) && running(&providers.providers[1])) {
        assert!(Instant::now() < deadline, "one failed and one running");
        auth.tick();
        providers.poll(Instant::now(), &mut auth.coordinator, wake.notifier());
    }
}

#[test]
fn a_volume_provider_waits_for_the_sound_server_and_reaches_only_its_directory() {
    let root = std::env::temp_dir().join(format!("sophia-volume-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let spec = || {
        let domain =
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::ServiceProvider]).unwrap();
        ProcessLaunchSpec::new("/usr/bin/true").protection_domain(domain)
    };
    assert_eq!(volume::grant(spec(), &root), Ok(None));
    std::fs::write(root.join("native"), []).unwrap();
    let granted = volume::grant(spec(), &root).unwrap().unwrap();
    let expected = spec().protection_domain.unwrap();
    let expected = expected.path(ProtectionPath::read_only(&root)).unwrap();
    let server = format!("unix:{}", root.join("native").display());
    assert_eq!(
        granted,
        spec()
            .env("PULSE_SERVER", server)
            .protection_domain(expected)
    );
    std::fs::remove_dir_all(root).unwrap();
}

/// The socket also gives the host's addresses, so no other provider may have it.
#[test]
fn only_a_network_provider_is_given_the_host_network_socket() {
    for (name, expected) in [(ServiceName::System, false), (ServiceName::Network, true)] {
        let mut fixture = Fixture::new(&format!("host-{}", name.as_str()), "/usr/bin/sleep");
        fixture.provider.name = name;
        fixture.provider.spec = fixture.provider.spec.clone().arg("30");
        fixture.until("running", running);
        let State::Running { child, .. } = &fixture.provider.state else {
            unreachable!()
        };
        let pid = child.supervisor.protection_evidence().unwrap().peer_pid;
        let environment = std::fs::read(format!("/proc/{pid}/environ")).unwrap();
        let socket = environment.split(|byte| *byte == 0).find_map(|entry| {
            let entry = std::str::from_utf8(entry).ok()?;
            entry.strip_prefix("SOPHIA_SERVICE_HOST_FD=")
        });
        assert_eq!(socket.is_some(), expected, "{name:?}");
        if let Some(socket) = socket {
            let link = std::fs::read_link(format!("/proc/{pid}/fd/{socket}")).unwrap();
            assert!(link.to_str().unwrap().starts_with("socket:"));
        }
    }
}

#[test]
fn select_one_service_launcher_and_require_none_for_an_empty_list() {
    let path = Path::new("/missing/bwrap");
    let choice = |args: &[&str]| {
        Launcher::parse(
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            path,
        )
    };
    let default = choice(&[]).unwrap();
    assert_eq!(default, Launcher::Bubblewrap(path.into()));
    assert_eq!(choice(&["--service-launch=bubblewrap"]).unwrap(), default);
    assert!(choice(&["--service-launch"]).is_err());
    assert!(choice(&["--service-launch=other"]).is_err());
    assert!(choice(&["--service-launch=bubblewrap", "--service-launch=native"]).is_err());
    let native = choice(&["--service-launch=native"]);
    assert_eq!(
        native.is_ok(),
        cfg!(feature = "experimental-linux-services")
    );
    for launcher in [
        default,
        native.unwrap_or_else(|_| Launcher::Bubblewrap(path.into())),
    ] {
        let empty = ServiceProviders::prepare(
            &[],
            path,
            &launcher,
            || panic!("namespace"),
            || panic!("endpoint"),
        )
        .unwrap();
        assert!(empty.providers.is_empty());
    }
}

#[cfg(feature = "experimental-linux-services")]
#[path = "service_provider_native.rs"]
mod native;

#[cfg(feature = "experimental-linux-services")]
#[path = "service_provider_joined.rs"]
mod joined;

#[cfg(feature = "experimental-linux-services")]
#[test]
#[ignore = "requires the disposable native provider guest, four packaged providers and private XDG_RUNTIME_DIR"]
fn packaged_native_providers() {
    native::check_packages();
}
