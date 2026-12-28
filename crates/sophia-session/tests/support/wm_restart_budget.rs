//! What ends the restarts of a window manager whose configuration is rejected,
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

struct Restarts {
    fixture: ReloadFixture,
    launches: crate::launch_authentication::LaunchCoordinator,
    wake: OwnerWake,
    layout: PersistentLiveLayout,
    _commands: Option<Commands>,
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
            if matches!(
                pending.command,
                sophia_runtime::SupervisorCommand::StartProcess { .. }
            ) {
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

    fn attempts(&self) -> u32 {
        self.fixture.wm.supervisor_state.restart_attempts
    }
}

#[test]
fn a_rejected_configuration_counts_and_an_accepted_one_starts_the_count_over() {
    let mut wm = Restarts::new(0);
    for attempts in 1..=2 {
        wm.configure(false);
        assert!(wm.restart().unwrap());
        assert_eq!(wm.attempts(), attempts);
    }
    wm.configure(true);
    assert_eq!(wm.attempts(), 0);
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
