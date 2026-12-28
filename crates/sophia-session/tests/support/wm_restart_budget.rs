//! What ends the restarts of a window manager that fails each time, what is left
//! without one and how it comes back,
//! and what a profile with unknown policy actions costs. The owner's real visits
//! decide; a channel stands in for the process, so nothing is started.
use super::*;

type Commands = std::sync::mpsc::Receiver<PolicyTransportCommand>;

fn action(raw: u64, name: &str) -> sophia_protocol::PolicyActionRegistration {
    sophia_protocol::PolicyActionRegistration {
        action: WmActionId::from_raw(raw),
        name: name.to_owned(),
        session_operation_slot: None,
    }
}

const SESSION_KEYS: [(u64, &str, Option<u16>); 5] = [
    (11, "close-window", Some(3)),
    (12, "logout", Some(4)),
    (13, "reload-profile", Some(5)),
    (14, "restart-wm", Some(6)),
    (15, "focus", None),
];

struct Restarts {
    fixture: ReloadFixture,
    launches: crate::launch_authentication::LaunchCoordinator,
    wake: OwnerWake,
    layout: PersistentLiveLayout,
    _commands: Option<Commands>,
    /// How long the last restart waits.
    delay: Duration,
}

impl Restarts {
    fn new(committed: usize) -> Self {
        let namespaces = crate::live_session::tests::lock_provider_factotum::namespaces();
        let launches = crate::launch_authentication::LaunchCoordinator::new(
            Default::default(),
            namespaces,
        );
        let mut fixture = ReloadFixture::new();
        fixture.wm.committed = committed;
        fixture.wm.authentication = Some(WmLaunchAuthentication {
            namespace: sophia_protocol::NamespaceId::from_raw(2),
            endpoint: launches.endpoint(),
            registration: None,
            lease: None,
            pending: None,
        });
        Self {
            fixture,
            launches,
            wake: OwnerWake::new().unwrap(),
            layout: PersistentLiveLayout::default(),
            _commands: None,
            delay: Duration::ZERO,
        }
    }

    /// The window manager connects and sends a configuration.
    fn configure(&mut self, accepted: bool) {
        let mut configuration = self.fixture.configuration();
        if !accepted {
            configuration.actions = vec![action(u64::MAX, "reserved")];
        }
        let (worker, commands, events) =
            policy_transport_worker::worker_capture::capturing_worker();
        self._commands = Some(commands);
        self.fixture.wm.public.as_mut().unwrap().worker = Some(worker);
        let output = sophia_engine::HeadlessOutput::deterministic();
        // The channel holds one event.
        for event in [
            PolicyTransportEvent::Negotiated,
            PolicyTransportEvent::Configuration {
                transaction: sophia_protocol::TransactionId::from_raw(1),
                configuration,
            },
        ] {
            events.try_send(event).unwrap();
            let polled = self
                .fixture
                .wm
                .poll_public_request(&mut self.layout, output, false);
            assert!(polled.unwrap().is_none());
        }
        assert_eq!(self.fixture.wm.force_transport_restart, !accepted);
    }

    /// The owner's visit after the process is gone. True if another one is due,
    /// which then runs at once.
    fn restart(&mut self) -> Result<bool, String> {
        let output = sophia_engine::HeadlessOutput::deterministic();
        let wm = &mut self.fixture.wm;
        wm.force_transport_restart = true;
        wm.poll_public_restart(&mut self.layout, output)
            .map_err(|error| error.to_string())?;
        if let Some(auth) = wm.authentication.as_mut() {
            let pending = auth.pending.as_ref().unwrap();
            if let sophia_runtime::SupervisorCommand::StartProcess { delay, .. } = pending.command {
                self.delay = delay;
                let epoch = pending.epoch;
                auth.pending = None;
                let public = wm.public.as_mut().unwrap();
                public.reducer.connect(epoch).unwrap();
                public.connection_epoch = epoch;
                public.transport_unavailable = false;
                return Ok(true);
            }
        }
        wm.poll_wm_authentication(
            &mut self.launches,
            self.wake.notifier(),
            &mut self.layout,
            output,
        )
        .map_err(|error| error.to_string())?;
        Ok(false)
    }

    /// The window manager has run for so long since its configuration was accepted.
    fn run_for(&mut self, tenure: Duration) {
        let accepted_at = self.fixture.wm.accepted_at.as_mut().unwrap();
        *accepted_at = accepted_at.checked_sub(tenure).unwrap();
    }

    /// Its last accepted configuration names Session's operations, and it then
    /// fails until Session gives up.
    fn stopped() -> Self {
        let mut wm = Self::new(1);
        let mut configuration = wm.fixture.configuration();
        configuration.actions = SESSION_KEYS
            .iter()
            .map(|(raw, name, slot)| sophia_protocol::PolicyActionRegistration {
                session_operation_slot: *slot,
                ..action(*raw, name)
            })
            .collect();
        wm.fixture.wm.public.as_mut().unwrap().accepted_configuration = Some(configuration);
        for _ in 0..3 {
            wm.configure(true);
            assert!(wm.restart().unwrap());
        }
        wm.configure(true);
        assert!(!wm.restart().unwrap());
        assert!(wm.fixture.wm.degraded);
        wm
    }

    fn key(&mut self, raw: u64) -> Option<WmSessionAction> {
        let wm = &mut self.fixture.wm;
        let pressed = wm.session_key_without_window_manager(WmActionId::from_raw(raw));
        pressed.unwrap().map(|(_, action, _)| action)
    }

    fn attempts(&self) -> u32 {
        self.fixture.wm.supervisor_state.restart_attempts
    }
}

#[test]
fn a_rejected_configuration_counts_and_a_healthy_run_starts_the_count_over() {
    let mut wm = Restarts::new(0);
    for attempts in 1..=2 {
        wm.configure(false);
        assert!(wm.restart().unwrap());
        assert_eq!(wm.attempts(), attempts);
    }
    wm.configure(true);
    assert_eq!(wm.attempts(), 2);
    wm.run_for(WM_HEALTHY_TENURE);
    // It crashes, and what comes after it is rejected: the crash is the first.
    assert!(wm.restart().unwrap());
    for attempts in 1..=3 {
        assert_eq!(wm.attempts(), attempts);
        wm.configure(false);
        assert_eq!(wm.restart().is_ok(), attempts < 3);
    }
}

#[test]
fn giving_up_ends_the_login_before_the_first_layout_and_names_the_rejection() {
    let mut wm = Restarts::new(0);
    for _ in 0..3 {
        wm.configure(false);
        assert!(wm.restart().unwrap());
    }
    wm.configure(false);
    let error = wm.restart().unwrap_err();
    assert!(
        error.contains("configuration was rejected: policy action collides"),
        "{error}"
    );
}

#[test]
fn a_rejection_is_not_named_for_a_later_failure() {
    let mut wm = Restarts::new(0);
    wm.configure(false);
    // The three replacements end before they configure anything.
    for _ in 0..3 {
        assert!(wm.restart().unwrap());
    }
    let error = wm.restart().unwrap_err();
    assert!(!error.contains("configuration"), "{error}");
    // The same without authentication.
    let mut wm = Restarts::new(0);
    wm.fixture.wm.supervisor_state.restart_attempts = 2;
    wm.configure(false);
    assert!(wm.restart().unwrap());
    wm.fixture.wm.authentication = None;
    let error = wm.restart().unwrap_err();
    assert_eq!(error, "public WM restarts are used up");
}

#[test]
fn giving_up_after_the_first_layout_leaves_the_desktop_without_a_window_manager() {
    let mut wm = Restarts::new(1);
    for _ in 0..3 {
        wm.configure(false);
        assert!(wm.restart().unwrap());
    }
    wm.configure(false);
    assert!(!wm.restart().unwrap());
    assert!(wm.fixture.wm.degraded);
    assert!(wm.fixture.wm.public.is_some());
}

/// Without authentication the supervisor is asked directly.
#[test]
fn giving_up_ends_in_the_same_two_ways_without_authentication() {
    for committed in [0, 1] {
        let mut wm = Restarts::new(committed);
        wm.fixture.wm.authentication = None;
        wm.configure(false);
        wm.fixture.wm.supervisor_state.restart_attempts = 3;
        match wm.restart() {
            Err(error) => {
                assert_eq!(committed, 0, "{error}");
                assert!(error.contains("restarts are used up"), "{error}");
                assert!(error.contains("policy action collides"), "{error}");
            }
            Ok(again) => {
                assert_eq!((committed, again), (1, false));
                assert!(wm.fixture.wm.degraded);
                assert!(wm.fixture.wm.public.is_some());
            }
        }
    }
}

#[test]
fn one_that_is_accepted_and_crashes_each_time_is_restarted_slower_and_then_not_at_all() {
    let mut wm = Restarts::new(1);
    for delay in [0, 500, 1000] {
        wm.configure(true);
        wm.run_for(WM_HEALTHY_TENURE - Duration::from_secs(5));
        assert!(wm.restart().unwrap());
        assert_eq!(wm.delay, Duration::from_millis(delay));
    }
    wm.configure(true);
    assert!(!wm.restart().unwrap());
    let session = &mut wm.fixture.wm;
    assert!(session.degraded && !session.force_transport_restart);
    let text = session.profile_report.text();
    assert!(text.starts_with("complete\nno-window-manager "), "{text}");
    assert!(text.ends_with(" after 3 restarts: public WM restarts are used up\n"), "{text}");
}

#[test]
fn crashes_a_healthy_run_apart_do_not_add_up() {
    let mut wm = Restarts::new(1);
    for _ in 0..8 {
        wm.configure(true);
        wm.run_for(WM_HEALTHY_TENURE);
        assert!(wm.restart().unwrap());
        assert_eq!((wm.attempts(), wm.delay), (1, Duration::ZERO));
    }
}

#[test]
fn restarts_that_somebody_asked_for_are_no_failures() {
    let mut wm = Restarts::new(1);
    for _ in 0..8 {
        wm.configure(true);
        wm.fixture.wm.request_deliberate_restart();
        assert!(wm.restart().unwrap());
        assert_eq!((wm.attempts(), wm.delay), (0, Duration::ZERO));
    }
    // The next one that nobody asked for is the first failure.
    wm.configure(true);
    assert!(wm.restart().unwrap());
    assert_eq!(wm.attempts(), 1);
}

#[test]
fn without_a_window_manager_two_keys_of_the_last_profile_still_work() {
    let mut wm = Restarts::stopped();
    assert_eq!(wm.key(12), Some(WmSessionAction::Logout));
    assert_eq!(wm.key(14), Some(WmSessionAction::RestartWm));
    for other in [11, 13, 15, 99] {
        assert_eq!(wm.key(other), None);
    }
    // While one runs, it is the one to ask.
    wm.fixture.wm.degraded = false;
    assert_eq!((wm.key(12), wm.key(14)), (None, None));
}

#[test]
fn a_window_manager_that_was_given_up_comes_back_with_a_fresh_count() {
    let mut wm = Restarts::stopped();
    let session = &mut wm.fixture.wm;
    session.begin_control_restart(sophia_engine::HeadlessOutput::deterministic()).unwrap();
    assert!(!session.degraded);
    assert!(wm.restart().unwrap());
    assert_eq!((wm.attempts(), wm.delay), (0, Duration::ZERO));
    // Accepted, it is no longer reported missing.
    assert!(wm.fixture.wm.profile_report.text().contains("no-window-manager"));
    wm.configure(true);
    assert_eq!(wm.fixture.wm.profile_report.text(), "complete\n");
}

#[test]
fn one_that_dies_again_after_the_key_gets_the_same_restarts_and_the_same_end() {
    let mut wm = Restarts::stopped();
    for _ in 0..2 {
        assert_eq!(wm.key(14), Some(WmSessionAction::RestartWm));
        wm.fixture.wm.request_deliberate_restart();
        assert!(wm.restart().unwrap());
        assert_eq!(wm.delay, Duration::ZERO);
        for delay in [0, 500, 1000] {
            wm.configure(true);
            // Meanwhile it is the window manager that a key goes to.
            assert_eq!(wm.key(14), None);
            assert!(wm.restart().unwrap());
            assert_eq!(wm.delay, Duration::from_millis(delay));
        }
        wm.configure(true);
        assert!(!wm.restart().unwrap());
        assert!(wm.fixture.wm.degraded);
        assert_eq!(wm.key(12), Some(WmSessionAction::Logout));
    }
}

/// A full queue ends the session, and here nobody would empty it.
#[test]
fn requests_do_not_pile_up_without_a_window_manager() {
    let mut wm = Restarts::stopped();
    let output = sophia_engine::HeadlessOutput::deterministic();
    for index in 1..=2 * WM_OWNER_REQUEST_CAPACITY as u32 {
        let surface = SurfaceId::new(index, 1);
        let session = &mut wm.fixture.wm;
        let admission = session.enqueue_manage(surface, &wm.layout, output).unwrap();
        assert_eq!(admission, LiveWmRequestAdmission::Admitted);
        assert!(session.poll_public_restart(&mut wm.layout, output).unwrap().is_none());
        assert_eq!(session.pending_request_count(), 0);
    }
}

fn write_profile(fixture: &ReloadFixture, shortcuts: &str, policy: &str) {
    std::fs::write(
        fixture
            .source
            .config
            .desktop_profile_source
            .as_ref()
            .unwrap(),
        format!(
            "schema 1\n{policy}shell {{ enabled #false; }}\nshortcut {{ profile \"reload\"; {shortcuts} }}\n"
        ),
    )
    .unwrap();
}

#[test]
fn a_login_leaves_out_the_unknown_bind_and_a_reload_with_one_is_refused() {
    let mut fixture = ReloadFixture::new();
    write_profile(
        &fixture,
        "bind \"Super+j\" \"policy:focus\"; bind \"Super+k\" \"policy:fcous\";",
        "",
    );
    let loaded = sophia_config::load_prepared_desktop_profile(
        fixture.source.config.desktop_profile_source.as_deref(),
        sophia_config::ConfigGeneration::from_raw(1),
    )
    .unwrap();
    fixture.wm.public.as_mut().unwrap().shortcut_profile_slot =
        sophia_config::DesktopProfileCandidateSlot::with_candidate(loaded.candidates.shortcut)
            .unwrap();
    let mut configuration = fixture.configuration();
    configuration.actions = vec![action(1, "focus")];
    // The second time is a window manager that was restarted.
    for _ in 0..2 {
        assert_eq!(
            fixture.stage_configuration(&configuration),
            sophia_protocol::PolicyProjectionOutcome::Committed
        );
        assert_eq!(fixture.wm.profile_report.revision, 1);
    }
    let registry = &fixture.wm.pending_policy_configuration.as_ref().unwrap().1;
    assert_eq!(registry.binding_count(), 1);
    let left_out = "left-out Super+K unknown policy action fcous\n";
    assert_eq!(fixture.wm.profile_report.text(), left_out);
    fixture.settle(true);
    assert_eq!(fixture.wm.reference_shortcuts().unwrap().bindings.len(), 1);

    // The commands alone change: refused at once.
    write_profile(&fixture, "bind \"Super+l\" \"policy:nope\";", "");
    assert_eq!(fixture.reload(), DesktopProfileReloadOutcome::Declined);
    let text = fixture.wm.profile_report.text();
    let refused = "Super+L names the unknown policy action nope\n";
    assert!(text.starts_with(&format!("{left_out}reload-refused ")), "{text}");
    assert!(text.ends_with(&format!(" shortcuts {refused}")), "{text}");

    // The policy changes too: the new window manager is asked, then the old
    // profile goes on.
    write_profile(
        &fixture,
        "bind \"Super+l\" \"policy:nope\";",
        "policy { layout \"grid\"; }\n",
    );
    assert_eq!(
        fixture.reload(),
        DesktopProfileReloadOutcome::RestartRequired
    );
    fixture.replacement_started();
    let mut configuration = fixture.configuration();
    configuration.actions = vec![action(1, "focus")];
    assert_eq!(
        fixture.stage_configuration(&configuration),
        sophia_protocol::PolicyProjectionOutcome::RejectedInvalid
    );
    fixture.wm.rollback_desktop_reload().unwrap();
    let text = fixture.wm.profile_report.text();
    assert!(text.starts_with(left_out), "{text}");
    assert!(text.ends_with(&format!(" window-manager {refused}")), "{text}");
}

#[test]
fn an_agents_window_action_needs_a_window_manager_that_runs() {
    let mut wm = Restarts::new(1);
    wm.configure(true);
    wm.fixture.settle(true);
    let runs = &mut wm.fixture.wm;
    let signature = ControlSignature::of(runs);
    assert!(ControlSignature::for_agent(signature, Some(runs)).is_ok());

    let refused = Some("no window manager");
    let missing = ControlSignature::for_agent(signature, None);
    assert_eq!(missing.err(), refused);
    let mut wm = Restarts::stopped();
    let stopped = &mut wm.fixture.wm;
    let signature = ControlSignature::of(stopped);
    let stopped = ControlSignature::for_agent(signature, Some(stopped));
    assert_eq!(stopped.err(), refused);
}

#[test]
fn without_a_monitor_only_lock_and_logout_act() {
    let mut wm = Restarts::stopped();
    // The same while the window manager runs.
    for degraded in [true, false] {
        wm.fixture.wm.degraded = degraded;
        let mut press = |raw| {
            let input = PhysicalPolicyInput::Action(WmActionId::from_raw(raw));
            wm.fixture.wm.input_without_a_monitor(input).unwrap()
        };
        assert_eq!(press(SESSION_LOCK_SHORTCUT_ACTION.raw()), InputWithoutMonitor::Pass);
        assert!(matches!(
            press(12),
            InputWithoutMonitor::Logout((_, WmSessionAction::Logout, None))
        ));
        for other in [11, 13, 14, 15, 99] {
            assert_eq!(press(other), InputWithoutMonitor::Dropped, "{other}");
        }
    }
    let click = PhysicalPolicyInput::ClickFocus(SurfaceId::new(1, 1));
    let click = wm.fixture.wm.input_without_a_monitor(click).unwrap();
    assert_eq!(click, InputWithoutMonitor::Dropped);
}
