const WM_OWNER_REQUEST_CAPACITY: usize = 16;
const WM_OWNER_REJECTION_DIAGNOSTIC_LIMIT: usize = 16;

const fn report_wm_rejection_diagnostic(rejections: usize) -> bool {
    rejections <= WM_OWNER_REJECTION_DIAGNOSTIC_LIMIT
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LiveWmProposalSource {
    Action(WmActionId),
    /// A lifecycle cause for a chord the WM follows. Never elided as a
    /// duplicate and never handled as an ordinary or session-operation Action.
    Chord(sophia_engine::WmChordToken),
    Focus(SurfaceId),
    PointerFocus,
    PointerGesture {
        surface: SurfaceId,
        mode: sophia_protocol::WmPointerGestureMode,
    },
    Manage(SurfaceId),
    Relayout,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LiveWmRequestAdmission {
    Admitted,
    RejectedCapacity,
    Duplicate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LivePhysicalWmActionDisposition {
    Admitted,
    Coalesced,
    RejectedCapacity,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LiveOrderedWmActionAdmission {
    Admitted { serial: u64 },
    RejectedCapacity { report: bool },
}

/// The admitted Actions of one chord the WM follows, for its lifecycle causes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LiveChordRecord {
    /// The chord's first admitted Action.
    serial: u64,
    action: WmActionId,
    /// Its admitted Actions, saturating.
    count: u32,
}

/// What became of one shortcut activation of a chord the WM follows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LiveChordActionAdmission {
    Admitted,
    /// The WM is gone or not configured: refused with the chord.
    Withheld,
    /// A join of a chord whose opener was never admitted.
    Discarded,
    RejectedCapacity { report: bool },
}

/// What became of one Held or Ended the router reported.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LiveChordEventAdmission {
    Queued,
    /// Held found the public queue full; the chord still ends.
    HeldDropped,
    /// No admitted opener: the event belongs to a chord the WM never saw.
    Discarded,
}

impl From<LiveWmRequestAdmission> for LivePhysicalWmActionDisposition {
    fn from(admission: LiveWmRequestAdmission) -> Self {
        match admission {
            LiveWmRequestAdmission::Admitted => Self::Admitted,
            LiveWmRequestAdmission::Duplicate => Self::Coalesced,
            LiveWmRequestAdmission::RejectedCapacity => Self::RejectedCapacity,
        }
    }
}

fn require_wm_request_admission(
    admission: LiveWmRequestAdmission,
    source: &'static str,
) -> Result<(), Box<dyn std::error::Error>> {
    match admission {
        LiveWmRequestAdmission::Admitted | LiveWmRequestAdmission::Duplicate => Ok(()),
        LiveWmRequestAdmission::RejectedCapacity => {
            Err(format!("WM {source} request exceeded the owner queue capacity").into())
        }
    }
}

struct LiveWmSession {
    supervisor: ProcessSupervisor,
    supervisor_state: sophia_runtime::SupervisorState,
    restart_policy: RestartPolicy,
    socket_path: std::path::PathBuf,
    // Request and restart visits temporarily take ownership of this long-lived state.
    public: Option<Box<LivePublicPolicyState>>,
    _shell_profile: Option<PreparedAuthorityFragment>,
    _broker_profile: Option<PreparedAuthorityFragment>,
    requests: usize,
    request_peak_depth: usize,
    request_rejections: usize,
    action_requests_ordered: usize,
    /// Seats last reported with unknown modifiers, for transition lines only.
    uncertain_seats: BTreeSet<SeatId>,
    /// Whether physical keys were last matched against shortcuts; leaving it
    /// ends the open chords cancelled, once.
    keyboard_matching: bool,
    /// Chords with an admitted opener, for this WM epoch.
    chord_ledger: BTreeMap<sophia_engine::WmChordToken, LiveChordRecord>,
    stale_responses: usize,
    work_area_relayout_required: bool,
    /// The last topology or reservation update found the request queue full.
    work_area_refresh_refused: bool,
    /// The output policy of that refused update, if it carried one.
    work_area_refused_policy: Option<output_realization::OutputPolicyLayout>,
    /// The shell's presented work-area claim, mirrored here because the WM
    /// session owns the reduction. The coordinator that admits it lives with
    /// the shell connection; this is the committed result only.
    shell_reservation_bands: Vec<sophia_engine::ShellReservationBand>,
    shell_indicator_publication: Option<std::sync::Arc<sophia_engine::PolicyIndicatorPublication>>,
    shortcuts: Option<WmShortcutRouter>,
    command_registry: SessionCommandRegistry,
    desktop_reload: Option<PendingDesktopReload>,
    /// Counts rolled-back reloads, so a settled reload can say which way it went.
    desktop_reload_rollbacks: u64,
    profile_report: ProfileReport,
    /// Since when this process has had an accepted configuration.
    accepted_at: Option<Instant>,
    /// Somebody asked for the next restart, so it is no failure.
    restart_asked: bool,
    /// Why the last configuration was rejected, until the restart that it causes.
    configuration_rejection: Option<String>,
    _other_authority_fragments: Option<sophia_config::DesktopProfileFragments>,
    pending_policy_launch_spec: Option<ProcessLaunchSpec>,
    pending_policy_configuration: Option<(sophia_protocol::PolicyConfiguration, sophia_engine::WmShortcutRegistry)>,
    wm_chrome_supported: bool,
    chrome: sophia_protocol::WmChromePolicy,
    fallback_chrome: sophia_engine::SurfaceChromeStyle,
    visual_chrome: sophia_engine::SurfaceChromeStyle,
    pending_visual_chrome: Option<sophia_engine::SurfaceChromeStyle>,
    force_transport_restart: bool,
    committed: usize,
    last_committed_at: Option<Instant>,
    max_request: Duration,
    max_queue_dwell: Duration,
    restarts: usize,
    degraded: bool,
    control_restart: Option<ControlRestartJob>,
    control_lifetime: Option<ControlProcessLifetime>,
    authentication: Option<WmLaunchAuthentication>,
}

struct LiveWmProposal {
    transaction: TransactionId,
    layers: Vec<LayerSnapshot>,
    requested_sizes: BTreeMap<SurfaceId, Size>,
    presentation_states: BTreeMap<SurfaceId, sophia_protocol::PolicyPresentationState>,
    configure_deliveries: usize,
    focus: Option<SurfaceId>,
    timeout: Duration,
    update: WmTransactionUpdate,
    moved_surfaces: usize,
    source: Option<LiveWmProposalSource>,
    policy_settlement: Option<LivePolicySettlementIdentity>,
}

struct LiveWmCommitResult {
    operator_committed: bool,
    update: WmTransactionUpdate,
    source: Option<LiveWmProposalSource>,
    policy_settlement: Option<LivePolicySettlementIdentity>,
}

struct LiveWmOwnerCommit {
    update: WmTransactionUpdate,
    physical_action: Option<WmActionId>,
    pointer_gesture: Option<sophia_protocol::WmPointerGestureMode>,
    session_action: Option<(TransactionId, WmSessionAction, Option<SurfaceId>)>,
    workspace_projection: Option<LiveWmWorkspaceProjection>,
    clear_focus: Option<(TransactionId, SurfaceId)>,
}

#[derive(Clone, Copy)]
struct LiveWmWorkspaceProjection {
    transaction: TransactionId,
    output: sophia_protocol::OutputId,
    workspace: WorkspaceId,
    visible_surfaces: usize,
    focus_present: bool,
}

impl LiveWmSession {
    fn prepare_public_launch(
        config: &mut PersistentXtermSessionConfig,
    ) -> Result<Option<PreparedPublicPolicyLaunch>, Box<dyn std::error::Error>> {
        if config.wm_process.is_some()
            && config.wm_interface == sophia_config::ExternalWmInterface::SophiaWmV1
        {
            let mut prepared = PreparedPublicPolicyLaunch::new(config)?;
            let key = sophia_config::DesktopProfileActivationKey::from(&config.desktop_profile);
            let report = prepared.prepare_startup(
                &mut config.session_profile,
                &mut config.input_profile,
                &mut config.output_profile,
                &config.desktop_profile_activation,
                key,
            )?;
            if report.disposition
                != crate::desktop_profile_activation::DesktopProfileStartupPreparationDisposition::Prepared
            {
                return Err("desktop profile startup preparation was rejected".into());
            }
            config.desktop_profile_activation = report.model;
            return Ok(Some(prepared));
        }
        Ok(None)
    }

    fn activate_public_launch_authenticated(
        config: &mut PersistentXtermSessionConfig,
        prepared_launch: Option<PreparedPublicPolicyLaunch>,
        mut context: WmStartupContext<'_>,
    ) -> Result<Option<StartedPublicPolicyLaunch>, Box<dyn std::error::Error>> {
        if prepared_launch.is_some() && config.factotum.is_none() {
            return Err("public WM requires the Session authenticator".into());
        }
        let result = Self::activate_public_launch_inner(config, prepared_launch, Some(&mut context));
        if result.is_err() && let Some(registration) = context.registration {
            let _ = context.launches.revoke(registration, Instant::now());
        }
        result
    }

    fn activate_public_launch_inner(
        config: &mut PersistentXtermSessionConfig,
        prepared_launch: Option<PreparedPublicPolicyLaunch>,
        mut authentication: Option<&mut WmStartupContext<'_>>,
    ) -> Result<Option<StartedPublicPolicyLaunch>, Box<dyn std::error::Error>> {
        let Some(mut prepared) = prepared_launch else {
            return Ok(None);
        };
        let key = sophia_config::DesktopProfileActivationKey::from(&config.desktop_profile);
        let activation = prepared.activate_startup_until_policy(
            &mut config.session_profile,
            &mut config.input_profile,
            &mut config.output_profile,
            &config.desktop_profile_activation,
            key,
        )?;
        if activation.disposition
            != crate::desktop_profile_activation::DesktopProfileExternalActivationDisposition::AwaitingPolicy
        {
            config.desktop_profile_activation = activation.model;
            return Err("desktop profile local startup activation was rejected".into());
        }
        let policy_effect = activation
            .effect
            .ok_or("desktop profile startup omitted the external policy effect")?;
        let process = config
            .wm_process
            .clone()
            .ok_or("desktop profile activation requires a public WM process")?;
        let launching = Instant::now();
        let runtime = match prepared.start_runtime(config, &process, Some(key), authentication.as_deref_mut()) {
            Ok(runtime) => runtime,
            Err(error) => {
                config.desktop_profile_activation = prepared.reject_policy_startup(
                    &mut config.session_profile,
                    &mut config.input_profile,
                    &mut config.output_profile,
                    &activation.model,
                    policy_effect,
                )?;
                return Err(error);
            }
        };
        let launch_usec = launching.elapsed().as_micros();
        let negotiating = Instant::now();
        let failure = if let Some(context) = authentication {
            context.wait_negotiated(&runtime.worker)
        } else { match runtime.worker.event_timeout(Duration::from_secs(5)) {
            Ok(PolicyTransportEvent::Negotiated) => None,
            Ok(PolicyTransportEvent::Failed(error)) => Some(error),
            Ok(_) => Some("policy worker emitted normal traffic before profile admission".to_owned()),
            Err(RecvTimeoutError::Timeout) => Some("policy profile admission timed out".to_owned()),
            Err(RecvTimeoutError::Disconnected) => {
                Some("policy profile admission worker disconnected".to_owned())
            }
        }};
        crate::session_println!(
            "sophia_live_wm_startup schema=1 launch_usec={launch_usec} negotiation_usec={}",
            negotiating.elapsed().as_micros()
        );
        if let Some(reason) = failure {
            drop(runtime);
            config.desktop_profile_activation = prepared.reject_policy_startup(
                &mut config.session_profile,
                &mut config.input_profile,
                &mut config.output_profile,
                &activation.model,
                policy_effect,
            )?;
            return Err(reason.into());
        }
        let activated_policy_slot =
            sophia_config::activate_desktop_profile_candidate_slot(
                &prepared.policy_profile.slot,
                key,
            );
        let Ok(activated_policy_slot) = activated_policy_slot else {
            drop(runtime);
            config.desktop_profile_activation = prepared.reject_policy_startup(
                &mut config.session_profile,
                &mut config.input_profile,
                &mut config.output_profile,
                &activation.model,
                policy_effect,
            )?;
            return Err("desktop profile policy retention slot rejected activation".into());
        };
        prepared.policy_profile.slot = activated_policy_slot;
        let settled =
            crate::desktop_profile_activation::settle_desktop_profile_policy_activation(
                &activation.model,
                policy_effect,
                true,
            )?;
        if !settled.effects.is_empty() {
            return Err("desktop profile activation emitted effects after promotion".into());
        }
        config.desktop_profile_activation = settled.model;
        Ok(Some(prepared.into_started(runtime, Some(key))))
    }

    fn from_config(
        config: &PersistentXtermSessionConfig,
        outputs: &[sophia_engine::HeadlessOutput],
        public_launch: Option<StartedPublicPolicyLaunch>,
        output_bootstrap: Option<LiveOutputAuthorityBootstrap>,
    ) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let Some(_) = config.wm_process.as_deref() else {
            if public_launch.is_some() {
                return Err("public WM preparation exists without a configured process".into());
            }
            return Ok(None);
        };
        let started =
            public_launch.ok_or("public WM launch requires an activated desktop profile")?;
        Self::from_started_public_config(config, outputs, started, output_bootstrap).map(Some)
    }

    /// Replaces the policy client because someone asked, not because
    /// something broke.
    ///
    /// The restart machinery is the same one a transport fault uses: the
    /// process is replaced, the profile handshake runs again, and the
    /// checkpoint carries the windows across. Only the evidence differs, and
    /// it has to, because a restart nobody requested is a fault and a restart
    /// someone pressed a key for is not.
    /// Also the way back from a session that went on without a window manager.
    pub(crate) fn request_deliberate_restart(&mut self) {
        self.restart_asked = true;
        self.degraded = false;
        self.request_transport_restart("wm_restart_requested", None);
    }

    fn request_transport_restart(&mut self, reason: &str, error: Option<&str>) {
        if let Some(public) = self.public.as_mut() {
            public.fence_inspection(0, self.supervisor.peer_id());
        }
        self.force_transport_restart = true;
        crate::session_println!(
            "sophia_live_wm schema=2 status=restart_requested reason={reason} error={}",
            error.unwrap_or("none"),
        );
    }

    fn poll_restart(
        &mut self,
        layout: &mut PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
    ) -> Result<Option<LiveWmProposal>, Box<dyn std::error::Error>> {
        self.poll_public_restart(layout, output)
    }

    fn enqueue_manage(
        &mut self,
        surface: SurfaceId,
        layout: &PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        if !layout.is_policy_managed(surface) {
            return Ok(LiveWmRequestAdmission::Duplicate);
        }
        let public = self.public.as_mut().ok_or("public WM state is unavailable")?;
        Ok(public.queue_cause(LivePublicPolicyCause {
            source: LiveWmProposalSource::Manage(surface),
            cause: sophia_protocol::PolicyRequestCause::SceneChanged,
            affected_outputs: public.all_outputs(output.id),
        }))
    }

    fn enqueue_relayout(
        &mut self,
        layout: &PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        let _ = layout;
        let public = self.public.as_mut().ok_or("public WM state is unavailable")?;
        Ok(public.queue_cause(LivePublicPolicyCause {
            source: LiveWmProposalSource::Relayout,
            cause: sophia_protocol::PolicyRequestCause::SceneChanged,
            affected_outputs: public.all_outputs(output.id),
        }))
    }

    fn enqueue_surface_removed(
        &mut self,
        surface: SurfaceId,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        let public = self.public.as_mut().ok_or("public WM state is unavailable")?;
        public.launch_classifications.remove(&surface);
        if let Ok(mut origins) = public.launch_origins.lock() { origins.withdraw(surface); }
        let active = public
            .outputs
            .first()
            .map(|output| output.id)
            .ok_or("public WM has no live output")?;
        Ok(public.queue_cause(LivePublicPolicyCause {
            // Relayout rather than Manage, so closing an application asks for
            // one relayout instead of one per surface it owned.
            //
            // The queue deduplicates by source, and Manage names a surface, so
            // withdrawals never coalesced with each other: quitting a browser
            // with seventeen surfaces filled a sixteen-deep queue and ended
            // the session. Nothing downstream wanted the identity here --
            // Manage carries it so a committed proposal can claim a launch
            // classification, which is about a surface arriving, and the
            // per-surface bookkeeping for a departure already happened on the
            // line above. The policy interface is snapshot-based, so one
            // relayout after any number of removals still tells the whole
            // truth.
            source: LiveWmProposalSource::Relayout,
            cause: sophia_protocol::PolicyRequestCause::SceneChanged,
            affected_outputs: public.all_outputs(active),
        }))
    }

    fn register_launch_placement(
        &mut self,
        surface: SurfaceId,
        classification: u64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if !surface.is_valid() || classification == 0 {
            return Err("trusted launch placement has an invalid identity".into());
        }
        let public = self.public.as_mut().ok_or("public WM state is unavailable")?;
        match public.launch_classifications.entry(surface) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(classification);
                Ok(())
            }
            std::collections::btree_map::Entry::Occupied(entry)
                if *entry.get() == classification =>
            {
                Ok(())
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                Err("trusted launch placement changed for one surface".into())
            }
        }
    }

    /// Queue the action behind a view pill the shell was actually shown.
    ///
    /// The action must appear in the current publication for that output. A
    /// shell echoes identities it was given; it cannot mint one, so an action
    /// it never received -- or one that belonged to a different output -- buys
    /// nothing. Drawing a pill is not authority to invoke arbitrary policy.
    fn enqueue_indicator_action(
        &mut self,
        action: WmActionId,
        output: sophia_protocol::OutputId,
    ) -> Result<LiveIndicatorAdmissionResult, Box<dyn std::error::Error>> {
        let public = self.public.as_mut().ok_or("public WM state is unavailable")?;
        LiveIndicatorAdmission {
            policy_connection_epoch: public.connection_epoch,
            publication: &public.reducer.indicator_publication(),
            outputs: &public.outputs,
            output_generations: &public.output_generations,
            capabilities: public.selected_capabilities,
            next_transaction: &mut public.next_transaction,
            queue: &mut public.queue,
            in_flight_source: public.in_flight_source,
            in_flight: public.in_flight_request.is_some(),
        }.enqueue(action, output)
    }

    fn enqueue_action(
        &mut self,
        action: WmActionId,
        _layout: &PersistentLiveLayout,
        _output: sophia_engine::HeadlessOutput,
    ) -> Result<LiveOrderedWmActionAdmission, Box<dyn std::error::Error>> {
        self.enqueue_activation(action, None)
    }

    /// Queue one admitted activation. `chord` is `None` for an ordinary
    /// Action. With `chord_actions` selected, a followed chord's activation is
    /// a ChordAction instead: `Some(None)` for its opener, whose chord serial
    /// is its own, `Some(Some(chord_serial))` for a join.
    fn enqueue_activation(
        &mut self,
        action: WmActionId,
        chord: Option<Option<u64>>,
    ) -> Result<LiveOrderedWmActionAdmission, Box<dyn std::error::Error>> {
        let public = self.public.as_mut().ok_or("public WM state is unavailable")?;
        let activation_serial = public.mint_transaction()?.raw();
        let active_output = public.active_output;
        let cause = match chord {
            None => sophia_protocol::PolicyRequestCause::Action {
                activation_serial,
                action,
            },
            Some(chord_serial) => sophia_protocol::PolicyRequestCause::ChordAction {
                activation_serial,
                chord_serial: chord_serial.unwrap_or(activation_serial),
                action,
            },
        };
        let admission = public.queue_cause(LivePublicPolicyCause {
            source: LiveWmProposalSource::Action(action),
            cause,
            affected_outputs: public.all_outputs(active_output),
        });
        match admission {
            LiveWmRequestAdmission::Admitted => {
                self.action_requests_ordered = self.action_requests_ordered.saturating_add(1);
                Ok(LiveOrderedWmActionAdmission::Admitted { serial: activation_serial })
            }
            LiveWmRequestAdmission::RejectedCapacity => {
                self.request_rejections = self.request_rejections.saturating_add(1);
                Ok(LiveOrderedWmActionAdmission::RejectedCapacity {
                    report: report_wm_rejection_diagnostic(self.request_rejections),
                })
            }
            LiveWmRequestAdmission::Duplicate => {
                unreachable!("ordered WM actions are never duplicate-elided")
            }
        }
    }

    /// Install bindings and the WM's declared chords, keeping the router: its
    /// record of keys down, refusals and owed chords outlive a reload. Equal
    /// bindings keep open chords and take the new metadata; changed bindings
    /// end them cancelled. A new epoch's reset happens at the epoch boundary,
    /// never here.
    fn install_shortcuts(
        &mut self,
        registry: sophia_engine::WmShortcutRegistry,
        lifecycles: &[sophia_protocol::PolicyActionLifecycleInterest],
    ) {
        let router = match self.shortcuts.as_mut() {
            Some(router) => {
                router.replace_registry(registry);
                router
            }
            None => self.shortcuts.insert(WmShortcutRouter::new(registry)),
        };
        router.set_action_lifecycles(lifecycles);
    }

    /// Record whether this turn matches physical keys. The transition out of
    /// matching (CursorOnly or Suppressed) ends every open chord cancelled,
    /// exactly once, whether or not any key or poller follows; key tracking and
    /// consumed-release pairing continue.
    fn observe_keyboard_matching(&mut self, matching: bool) {
        if self.keyboard_matching && !matching
            && let Some(router) = self.shortcuts.as_mut()
        {
            router.cancel_all_chords();
        }
        self.keyboard_matching = matching;
    }

    /// The per-turn shortcut service, run whatever physical input is doing:
    /// holds, sequence timeouts and Helds that fell due, and anything seat,
    /// reload, routing or removal paths left in the router, in order. Seats
    /// whose modifiers became unknown or known again are reported once, on
    /// the change.
    fn service_shortcuts(&mut self, now_msec: u64) -> Vec<sophia_engine::WmShortcutOutput> {
        let Some(router) = self.shortcuts.as_mut() else {
            return Vec::new();
        };
        router.poll_shortcuts(now_msec);
        let events = router.take_outputs();
        let uncertain = router.uncertain_seats().collect::<BTreeSet<_>>();
        for seat in uncertain.symmetric_difference(&self.uncertain_seats) {
            crate::session_println!(
                "sophia_live_shortcuts schema=1 status=shortcut_seat_uncertain seat={} state={}",
                seat.raw(),
                if uncertain.contains(seat) { "entered" } else { "cleared" },
            );
        }
        self.uncertain_seats = uncertain;
        events
    }

    /// Whether a live policy replacing its configuration holds every physical
    /// input in order. A WM that is gone, restarting or degraded holds nothing;
    /// its inputs are refused instead, so the hold never outlives the epoch.
    fn holds_physical_inputs(&self) -> bool {
        self.control_restart.is_none()
            && !self.degraded
            && self.public.as_ref().is_some_and(|public| {
                !public.configured && !public.transport_unavailable
            })
    }

    /// Whether a configured policy can still be delivered to: not restarting,
    /// not degraded, and its transport not given up. A failed restart can keep
    /// an old configured public object while degraded, and an aborted
    /// settlement marks the transport unavailable without clearing
    /// `configured`; neither may spend a chord credit.
    fn policy_live(&self) -> bool {
        self.control_restart.is_none()
            && !self.degraded
            && self.public.as_ref().is_some_and(|public| {
                public.configured && !public.transport_unavailable
            })
    }

    /// Admit one activation of a chord the WM follows, or refuse it with the
    /// chord whenever the policy is not live. A refusal can end a join's chord; that Ended is queued at once,
    /// at this position, so nothing passes it.
    fn admit_chord_action(
        &mut self,
        action: WmActionId,
        chord: sophia_engine::WmChordActivation,
        device: sophia_protocol::DeviceId,
        keycode: u32,
        layout: &PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
    ) -> Result<LiveChordActionAdmission, Box<dyn std::error::Error>> {
        let admission = if !self.policy_live() {
            LiveChordActionAdmission::Withheld
        } else if !chord.opens && !self.chord_admitted(chord.token) {
            // Not an ordinary Action: it is discarded with the chord.
            LiveChordActionAdmission::Discarded
        } else {
            let _ = (layout, output);
            // With chord_actions the WM is told which activations are this
            // chord's: the opener names itself, a join names the opener.
            let chord_actions = self.public.as_ref().is_some_and(|public| {
                public.selected_capabilities & sophia_protocol::SOPHIA_WM_CAPABILITY_CHORD_ACTIONS
                    != 0
            });
            let representation = chord_actions.then(|| {
                if chord.opens {
                    None
                } else {
                    self.chord_ledger.get(&chord.token).map(|record| record.serial)
                }
            });
            match self.enqueue_activation(action, representation)? {
                LiveOrderedWmActionAdmission::Admitted { serial } => {
                    self.record_chord_action(chord.token, chord.opens, serial, action);
                    return Ok(LiveChordActionAdmission::Admitted);
                }
                LiveOrderedWmActionAdmission::RejectedCapacity { report } => {
                    LiveChordActionAdmission::RejectedCapacity { report }
                }
            }
        };
        if let Some(router) = self.shortcuts.as_mut() {
            // Only this refusal's own terminal is queued here; any other
            // output stays in the router for the next ordered take.
            let ended = if chord.opens {
                router.chord_opener_refused(chord.token);
                None
            } else {
                router.chord_join_refused(chord.token, device, keycode)
            };
            if let Some(event) = ended {
                self.enqueue_chord_event(event)?;
            }
        }
        Ok(admission)
    }

    /// Whether a chord's opener was admitted this epoch; a join of any other
    /// chord is discarded rather than delivered as an ordinary Action.
    fn chord_admitted(&self, token: sophia_engine::WmChordToken) -> bool {
        self.chord_ledger.contains_key(&token)
    }

    /// Record an admitted Action of a chord: the opener starts its record, a
    /// join counts.
    fn record_chord_action(
        &mut self,
        token: sophia_engine::WmChordToken,
        opens: bool,
        serial: u64,
        action: WmActionId,
    ) {
        if opens {
            self.chord_ledger.insert(token, LiveChordRecord { serial, action, count: 1 });
        } else if let Some(record) = self.chord_ledger.get_mut(&token) {
            record.count = record.count.saturating_add(1);
        }
    }

    /// Queue Held or Ended for a chord with an admitted opener. Ended is the
    /// chord's last cause: its record goes, and it enters the public queue
    /// past the request bound (the credits bound it) but behind every cause
    /// queued before it.
    fn enqueue_chord_event(
        &mut self,
        event: sophia_engine::WmChordEvent,
    ) -> Result<LiveChordEventAdmission, Box<dyn std::error::Error>> {
        let (token, phase) = match event {
            sophia_engine::WmChordEvent::Held { token } => {
                (token, sophia_protocol::PolicyChordPhase::Held)
            }
            sophia_engine::WmChordEvent::Ended { token, end } => {
                (token, sophia_protocol::PolicyChordPhase::Ended(end))
            }
        };
        let Some(record) = self.chord_ledger.get(&token).copied() else {
            return Ok(LiveChordEventAdmission::Discarded);
        };
        let public = self.public.as_mut().ok_or("public WM state is unavailable")?;
        let active_output = public.active_output;
        let cause = LivePublicPolicyCause {
            source: LiveWmProposalSource::Chord(token),
            cause: sophia_protocol::PolicyRequestCause::ActionLifecycle {
                activation_serial: record.serial,
                action: record.action,
                phase,
                count: record.count,
            },
            affected_outputs: public.all_outputs(active_output),
        };
        if matches!(phase, sophia_protocol::PolicyChordPhase::Ended(_)) {
            self.chord_ledger.remove(&token);
            public.queue_chord_terminal(cause);
            return Ok(LiveChordEventAdmission::Queued);
        }
        Ok(match public.queue_cause(cause) {
            LiveWmRequestAdmission::Admitted => LiveChordEventAdmission::Queued,
            LiveWmRequestAdmission::RejectedCapacity => LiveChordEventAdmission::HeldDropped,
            LiveWmRequestAdmission::Duplicate => {
                unreachable!("chord causes are never duplicate-elided")
            }
        })
    }

    fn enqueue_pointer_interaction(
        &mut self,
        interaction: FloatingPointerPolicyInteraction,
        layout: &PersistentLiveLayout,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        if !layout.is_policy_managed(interaction.surface) {
            return Ok(LiveWmRequestAdmission::Duplicate);
        }
        let source = LiveWmProposalSource::PointerGesture {
            surface: interaction.surface,
            mode: interaction.mode,
        };
        let Some(public) = self.public.as_mut() else {
            return Ok(LiveWmRequestAdmission::Duplicate);
        };
        // Routing observes committed content rectangles. Policy consumes outer
        // allocations; sending content directly would inset chrome twice,
        // shrinking even a stationary Begin. Use the committed visual style.
        let Ok(geometry) =
            sophia_engine::outer_surface_geometry(interaction.geometry, self.visual_chrome)
        else {
            crate::session_eprintln!(
                "sophia_live_wm_pointer schema=2 status=interaction_dropped reason=geometry_overflow phase={:?} mode={:?} surface={}",
                interaction.phase,
                interaction.mode,
                interaction.surface.index(),
            );
            return Ok(LiveWmRequestAdmission::Duplicate);
        };
        // Neither miss below is the session's failure. Both used to be raised
        // with `?`, which the owner loop treats as fatal, and a Super+button
        // on a window whose placement was between two committed layouts took
        // the whole desktop down with it (2026-09-23, release bf43425d). A
        // gesture with nowhere to go is dropped and recorded, like one on a
        // surface policy does not manage.
        let Some(outline) = clamp_floating_pointer_outline(
            FloatingPointerOutline {
                surface: interaction.surface,
                start: interaction.start,
                geometry,
            },
            &wm_output_bounds(&public.outputs),
        ) else {
            crate::session_eprintln!(
                "sophia_live_wm_pointer schema=2 status=interaction_dropped reason=outside_outputs phase={:?} mode={:?} surface={}",
                interaction.phase,
                interaction.mode,
                interaction.surface.index(),
            );
            return Ok(LiveWmRequestAdmission::Duplicate);
        };
        let Some(output) =
            committed_output_placing(&public.reducer.committed(), interaction.surface)
        else {
            crate::session_eprintln!(
                "sophia_live_wm_pointer schema=2 status=interaction_dropped reason=target_unplaced phase={:?} mode={:?} surface={}",
                interaction.phase,
                interaction.mode,
                interaction.surface.index(),
            );
            return Ok(LiveWmRequestAdmission::Duplicate);
        };
        // Topology changes revalidate the final entry as the placement output.
        let affected_outputs = if output == public.active_output {
            vec![output]
        } else {
            vec![public.active_output, output]
        };
        let cause = LivePublicPolicyCause {
            source,
            cause: sophia_protocol::PolicyRequestCause::Interaction {
                phase: interaction.phase,
                kind: match interaction.mode {
                    sophia_protocol::WmPointerGestureMode::Move => {
                        sophia_protocol::PolicyInteractionKind::Move
                    }
                    sophia_protocol::WmPointerGestureMode::Resize => {
                        sophia_protocol::PolicyInteractionKind::Resize
                    }
                },
                axis: sophia_protocol::PolicyInteractionAxis::None,
                target: interaction.surface,
                geometry: outline.geometry,
            },
            affected_outputs,
        };
        Ok(if interaction.phase == sophia_protocol::PolicyInteractionPhase::Cancel {
            public.queue_security_cancel(cause)
        } else {
            public.queue_cause(cause)
        })
    }

    fn enqueue_pointer_gesture(
        &mut self,
        gesture: sophia_protocol::WmPointerGestureCompleted,
        layout: &PersistentLiveLayout,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        if !layout.is_policy_managed(gesture.surface) {
            return Ok(LiveWmRequestAdmission::Duplicate);
        }
        // Public policy receives Begin/Update/End above. The completed gesture
        // is an Engine-side compatibility notification and carries no second
        // policy request.
        Ok(LiveWmRequestAdmission::Duplicate)
    }

    /// Called only after an exact presented tab action and its broker grant
    /// have been validated. Hidden members need no current renderable layer.
    fn enqueue_tab_focus(&mut self, surface:SurfaceId, output:sophia_protocol::OutputId)
        -> Result<LiveWmRequestAdmission,Box<dyn std::error::Error>> {
        let public=self.public.as_mut().ok_or("public WM state is unavailable")?;
        let eligible=public.reducer.indicator_publication().tab_groups.iter().any(|g|g.output==output && g.members.contains(&surface))
            && public.reducer.scene().surfaces.iter().any(|s|s.surface==surface && s.capabilities.focusable && !s.current_state.minimized);
        if !eligible {return Ok(LiveWmRequestAdmission::Duplicate);}
        let affected_outputs=if output==public.active_output{vec![output]}else{vec![public.active_output,output]};
        Ok(public.queue_cause(LivePublicPolicyCause{source:LiveWmProposalSource::Focus(surface),
            cause:sophia_protocol::PolicyRequestCause::Focus{target:surface},affected_outputs}))
    }

    fn enqueue_focus(
        &mut self,
        surface: SurfaceId,
        layout: &PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        if !layout.layers.contains_key(&surface) {
            // A click names the last presented input scene. A newer layout
            // can hide or remove that surface before policy admission; do not
            // revive it, retarget the click, or turn stale input into a fatal.
            crate::session_println!(
                "sophia_live_wm schema=3 status=request_rejected source=pointer_focus reason=stale_target surface={}",
                surface.index(),
            );
            return Ok(LiveWmRequestAdmission::Duplicate);
        }
        let public = self.public.as_mut().ok_or("public WM state is unavailable")?;
        let target_output = public
            .reducer
            .committed()
            .into_iter()
            .find(|projection| {
                projection
                    .placements
                    .iter()
                    .any(|placement| placement.surface == surface)
            })
            .map_or(output.id, |projection| projection.output);
        let affected_outputs = if target_output == public.active_output {
            vec![target_output]
        } else {
            vec![public.active_output, target_output]
        };
        Ok(public.queue_cause(LivePublicPolicyCause {
            source: LiveWmProposalSource::Focus(surface),
            cause: sophia_protocol::PolicyRequestCause::Focus { target: surface },
            affected_outputs,
        }))
    }

    fn poll_request(
        &mut self,
        layout: &mut PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
        allow_new_cycle: bool,
    ) -> Result<Option<LiveWmProposal>, Box<dyn std::error::Error>> {
        // Ahead of the public branch, not behind it. A work area that has moved
        // invalidates the geometry every policy computed from it, and which kind
        // of policy that was is not part of the question. `enqueue_relayout`
        // opens by handling the public case, so it was written for this path;
        // the check that reaches it simply sat below the early return and never
        // did. Chrome clearance changing from zero to two raised this flag, three
        // writers set it and one reader read it, and that reader was unreachable
        // whenever a public policy was driving -- which is every session that
        // runs one. Windows stayed placed against the old clearance while their
        // focus ring was drawn against the new one, so the ring landed outside
        // the output it belonged to and only the sliver that crossed into a
        // neighbouring output was ever visible.
        if self.work_area_relayout_required {
            match self.enqueue_relayout(layout, output)? {
                LiveWmRequestAdmission::Admitted | LiveWmRequestAdmission::Duplicate => {}
                LiveWmRequestAdmission::RejectedCapacity => {
                    return Err("WM work-area relayout exceeded the owner request capacity".into());
                }
            }
        }
        self.poll_public_request(layout, output, allow_new_cycle)
    }

    fn mark_committed(&mut self) {
        self.committed = self.committed.saturating_add(1);
        self.last_committed_at = Some(Instant::now());
        self.profile_report.window_manager_answered();
    }
}

impl LiveWmSession {
    fn pointer_focus_enabled(&self) -> bool {
        self.public.as_ref().is_some_and(|p| p.configured && p.negotiated &&
            p.selected_capabilities & sophia_protocol::SOPHIA_WM_CAPABILITY_POINTER_FOCUS != 0)
    }

    fn pointer_focus_pending(&self) -> bool {
        self.public.as_ref().is_some_and(|p|
            p.in_flight_source == Some(LiveWmProposalSource::PointerFocus) ||
            p.queue.iter().any(|c| c.source == LiveWmProposalSource::PointerFocus))
    }

    fn enqueue_pointer_focus(&mut self, observation: PresentedPointerFocus) -> LiveWmRequestAdmission {
        if !self.pointer_focus_enabled() { return LiveWmRequestAdmission::Duplicate; }
        let public = self.public.as_mut().expect("negotiated policy");
        if observation.output == public.active_output && observation.target.is_none_or(|target|
            public.reducer.scene().outputs.iter().any(|output|
                output.output == observation.output && output.focus == Some(target))) {
            return LiveWmRequestAdmission::Duplicate;
        }
        let cause = sophia_protocol::PolicyRequestCause::PointerFocus {
            output: observation.output, target: observation.target,
        };
        if !policy_cause_subject_is_live(cause, public.reducer.scene()) {
            return LiveWmRequestAdmission::Duplicate;
        }
        public.queue_cause(LivePublicPolicyCause {
            source: LiveWmProposalSource::PointerFocus,
            cause,
            affected_outputs: public.all_outputs(observation.output),
        })
    }
}
