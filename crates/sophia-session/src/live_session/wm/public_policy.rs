#[derive(Clone, Debug)]
struct LivePublicPolicyCause {
    source: LiveWmProposalSource,
    cause: sophia_protocol::PolicyRequestCause,
    affected_outputs: Vec<sophia_protocol::OutputId>,
}

/// Whether the surface a cause was raised about is still in the scene.
///
/// The projection reducer validates this itself and rejects a cause naming a
/// withdrawn surface, but its rejection is an error that ends the session
/// rather than a signal to skip. Checking here keeps a queued cause from
/// outliving its own subject.
fn policy_cause_subject_is_live(
    cause: sophia_protocol::PolicyRequestCause,
    scene: &sophia_protocol::PolicySceneSnapshot,
) -> bool {
    let live = |target| scene.surfaces.iter().any(|surface| surface.surface == target);
    match cause {
        sophia_protocol::PolicyRequestCause::OutputAction { output, output_generation, .. } => {
            scene.outputs.iter().any(|o| o.output == output && o.generation == output_generation)
        }
        sophia_protocol::PolicyRequestCause::PointerFocus { output, target } => {
            scene.outputs.iter().any(|o| o.output == output) && target.is_none_or(|t|
                scene.surfaces.iter().any(|s| s.surface == t && s.current_output == Some(output) && s.capabilities.focusable))
        }
        sophia_protocol::PolicyRequestCause::Focus { target }
        | sophia_protocol::PolicyRequestCause::Interaction { target, .. } => live(target),
        // A chord names no surface or output, and it is never withdrawn: its
        // Ended is the WM's terminal obligation and carries its credit.
        sophia_protocol::PolicyRequestCause::ActionLifecycle { .. } => true,
        // Like Action: it names no surface or output to outlive.
        sophia_protocol::PolicyRequestCause::ChordAction { .. } => true,
        _ => true,
    }
}

/// Narrows a queued cause's outputs to those the scene still has.
///
/// A cause names the outputs it was raised for, and it may have been queued
/// before a topology change replaced them. Those outputs are a hint about where
/// work is owed rather than an identity, so they are resolved against the scene
/// the request will actually carry. Every live output is returned when nothing
/// it named survived: a cause that outlived its outputs still needs servicing,
/// because the topology moving is itself a reason to lay out again, and the
/// alternative is refusing a request whose only fault is that it waited.
fn resolve_public_policy_affected_outputs(
    affected: Vec<sophia_protocol::OutputId>,
    live: impl IntoIterator<Item = sophia_protocol::OutputId>,
) -> Vec<sophia_protocol::OutputId> {
    let live = live.into_iter().collect::<std::collections::BTreeSet<_>>();
    let retained = affected
        .into_iter()
        .filter(|output| live.contains(output))
        .collect::<Vec<_>>();
    if retained.is_empty() {
        let mut all = live.into_iter().collect::<Vec<_>>();
        all.sort_by_key(|output| output.raw());
        return all;
    }
    retained
}

fn public_launch_classification_snapshot(
    classifications: &BTreeMap<SurfaceId, u64>,
    scene: &sophia_protocol::PolicySceneSnapshot,
) -> Vec<sophia_protocol::PolicySurfaceClassification> {
    let live_surfaces = scene
        .surfaces
        .iter()
        .map(|surface| surface.surface)
        .collect::<BTreeSet<_>>();
    classifications
        .iter()
        .filter(|(surface, _)| live_surfaces.contains(surface))
        .map(|(surface, classification)| sophia_protocol::PolicySurfaceClassification {
            surface: *surface,
            classification: *classification,
        })
        .collect()
}

/// Retains focus only when the same complete snapshot proves it is usable.
///
/// Committed policy may still name a surface during the owner turn that
/// withdraws it. The snapshot must not carry that stale identity after its
/// surface record has disappeared: independent clients validate the complete
/// transfer before they reconcile private policy state.
fn public_policy_snapshot_focus(
    output: sophia_protocol::OutputId,
    focus: Option<SurfaceId>,
    surfaces: &[sophia_protocol::PolicySurfaceSnapshot],
) -> Option<SurfaceId> {
    focus.filter(|focus| {
        surfaces.iter().any(|surface| {
            surface.surface == *focus
                && surface.current_output == Some(output)
                && surface.capabilities.focusable
                && !surface.current_state.minimized
        })
    })
}

fn consume_public_launch_classification(
    classifications: &mut BTreeMap<SurfaceId, u64>,
    source: Option<LiveWmProposalSource>,
    outcome: sophia_protocol::PolicyProjectionOutcome,
) -> Option<(SurfaceId, u64)> {
    if outcome != sophia_protocol::PolicyProjectionOutcome::Committed {
        return None;
    }
    let Some(LiveWmProposalSource::Manage(surface)) = source else {
        return None;
    };
    classifications
        .remove(&surface)
        .map(|classification| (surface, classification))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LivePolicySettlementIdentity {
    connection_epoch: u64,
    request_id: u64,
    scene_generation: u64,
    transaction: TransactionId,
    expect_session_operation: bool,
    session_operation: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PublicPolicyFaultPoint {
    ProposalStaged,
    FrontendPending,
    Prepared,
    TerminalOutcomeQueued,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct PolicyCheckpointIdentity {
    device: u64,
    inode: u64,
}

fn policy_checkpoint_identity(
    path: &std::path::Path,
) -> Result<Option<PolicyCheckpointIdentity>, std::io::Error> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(Some(PolicyCheckpointIdentity {
            device: metadata.dev(),
            inode: metadata.ino(),
        })),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn policy_checkpoint_replaced(
    before: Option<PolicyCheckpointIdentity>,
    current: Option<PolicyCheckpointIdentity>,
) -> bool {
    current.is_some() && before != current
}

impl PublicPolicyFaultPoint {
    fn parse(value: &str) -> Result<Self, Box<dyn std::error::Error>> {
        match value {
            "proposal_staged" => Ok(Self::ProposalStaged),
            "frontend_pending" => Ok(Self::FrontendPending),
            "prepared" => Ok(Self::Prepared),
            "terminal_outcome_queued" => Ok(Self::TerminalOutcomeQueued),
            _ => Err(format!(
                "--wm-proof-fault-after expects proposal_staged, frontend_pending, prepared, or terminal_outcome_queued; got {value:?}"
            )
            .into()),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::ProposalStaged => "proposal_staged",
            Self::FrontendPending => "frontend_pending",
            Self::Prepared => "prepared",
            Self::TerminalOutcomeQueued => "terminal_outcome_queued",
        }
    }
}

struct LivePublicPolicyState {
    inspection: Option<LivePolicyInspection>,
    wm_transport: WmTransportSelection,
    wm_filesystem_qids: policy_transport_worker::PolicyFilesystemQids,
    control_generation: u64,
    control_catalog_serial: u64,
    control_tickets: BTreeMap<u64, sophia_runtime::ControlTicket>,
    worker: Option<PolicyTransportWorker>,
    output_service: Option<LiveOutputService>,
    output_authority: Option<crate::live_output_authority::LiveOutputAuthorityOwner>,
    output_effect_dispatched: bool,
    /// A reloaded profile asked for a different output topology, and the owner
    /// loop has not yet built a candidate from it.
    ///
    /// The request is a flag rather than the candidate itself because building
    /// one needs the native scanout, which the policy state does not hold; the
    /// owner loop has it and does the work when the session is next idle.
    output_topology_reload_pending: bool,
    /// Private desktop-profile transaction. It shares the physical authority
    /// reducer with client proposals but has no protocol peer awaiting an outcome.
    startup_output_transaction: Option<TransactionId>,
    /// Private transaction for a reloaded profile's topology. Like the startup
    /// one it is Session's own: no output client asked for it, so its outcome
    /// is settled locally and never written to a client connection.
    reload_output_transaction: Option<TransactionId>,
    output_cancel_requested: Option<(TransactionId, String)>,
    output_pending_connection_epoch: Option<u64>,
    output_peer_loss_observation: Option<OutputPeerLossObservation>,
    next_output_snapshot_transaction: u64,
    output_capabilities: Vec<sophia_backend_live::LibdrmNativeOutputCapability>,
    _profile_fragments: sophia_config::DesktopProfileFragments,
    _profile_slot: PreparedAuthorityFragment,
    profile_key: Option<sophia_config::DesktopProfileActivationKey>,
    checkpoint_path: std::path::PathBuf,
    directory: PolicySessionDirectory,
    reducer: sophia_engine::PolicyProjectionReducer,
    presentation_input: sophia_engine::PresentedPolicyState,
    presentation_capture: sophia_engine::PolicyInputCapture,
    presentation_receipts: VecDeque<sophia_protocol::PolicyPresentationReceipt>,
    presentation_withdrawals: VecDeque<sophia_protocol::PolicyPresentationReceipt>,
    presentation_withdrawal_pending: bool,
    presentation_scene_dirty: bool,
    native_presentation_capable: bool,
    connection_epoch: u64,
    next_connection_epoch: u64,
    next_transaction: u64,
    configured: bool,
    negotiated: bool,
    selected_capabilities: u64,
    cycle_submitted: bool,
    transport_ready: bool,
    queue: VecDeque<LivePublicPolicyCause>,
    pending_dirty_outputs: BTreeSet<sophia_protocol::OutputId>,
    in_flight_source: Option<LiveWmProposalSource>,
    in_flight_request: Option<sophia_protocol::PolicyProjectionRequest>,
    staged: Option<sophia_engine::StagedPolicyProjection>,
    prepared: Option<LivePolicySettlementIdentity>,
    shortcut_profile_slot:
        sophia_config::DesktopProfileCandidateSlot<sophia_config::DesktopShortcutCandidate>,
    actions: Vec<sophia_protocol::PolicyActionRegistration>,
    accepted_configuration: Option<sophia_protocol::PolicyConfiguration>,
    /// One-shot trusted launch classes retained until the surface's manage
    /// projection commits. Reconnects replay them; rejected/stale cycles do not
    /// consume them.
    launch_classifications: BTreeMap<SurfaceId, u64>,
    launch_origins: Arc<Mutex<crate::launch_origin::LaunchOriginRegistry>>,
    staged_launch_contexts: Vec<sophia_protocol::PolicyLaunchContext>,
    staged_output_launch_contexts: Vec<sophia_protocol::PolicyOutputLaunchContext>,
    in_flight_origin_surfaces: Vec<SurfaceId>,
    outputs: Vec<sophia_engine::HeadlessOutput>,
    output_bounds: BTreeMap<sophia_protocol::OutputId, Rect>,
    output_generations: BTreeMap<sophia_protocol::OutputId, u64>,
    output_policy_keys: BTreeMap<String, u64>,
    /// Replacement layout can reach the WM before the output authority's
    /// presentation barrier. Keep its key join separate from published caps.
    output_policy_capabilities: Option<Vec<sophia_backend_live::LibdrmNativeOutputCapability>>,
    live_output_ids: BTreeSet<sophia_protocol::OutputId>,
    /// Numbers that name another monitor than in the last scene, only while
    /// the scene is advanced to say so.
    replaced_outputs: BTreeSet<sophia_protocol::OutputId>,
    work_areas: BTreeMap<sophia_protocol::OutputId, Rect>,
    session_operations: Vec<sophia_protocol::PolicySessionOperation>,
    dropped_default_shortcuts: Vec<sophia_config::DesktopSessionShortcut>,
    operation_actions: BTreeMap<u64, WmSessionAction>,
    expected_operation_slot: Option<u16>,
    pending_operation: Option<(TransactionId, sophia_protocol::PolicySessionOperationRequest)>,
    active_output: sophia_protocol::OutputId,
    deferred_command: Option<PolicyTransportCommand>,
    transport_unavailable: bool,
    proof_fault_after: Option<PublicPolicyFaultPoint>,
    proof_fault_triggered: bool,
    proof_restart_after_action: Option<WmActionId>,
    proof_restart_checkpoint_before: Option<Option<PolicyCheckpointIdentity>>,
    proof_restart_triggered: bool,
}

struct PreparedPublicPolicyLaunch {
    wm_filesystem_qids: policy_transport_worker::PolicyFilesystemQids,
    profile_fragments: sophia_config::DesktopProfileFragments,
    directory: PolicySessionDirectory,
    policy_profile: PreparedAuthorityFragment,
    shell_profile: PreparedAuthorityFragment,
    shortcut_profile_slot:
        sophia_config::DesktopProfileCandidateSlot<sophia_config::DesktopShortcutCandidate>,
    broker_profile: PreparedAuthorityFragment,
}

struct StartedPublicPolicyLaunch {
    wm_filesystem_qids: policy_transport_worker::PolicyFilesystemQids,
    runtime: StartedPublicPolicyRuntime,
    profile_fragments: sophia_config::DesktopProfileFragments,
    policy_profile: PreparedAuthorityFragment,
    shell_profile: PreparedAuthorityFragment,
    shortcut_profile_slot:
        sophia_config::DesktopProfileCandidateSlot<sophia_config::DesktopShortcutCandidate>,
    broker_profile: PreparedAuthorityFragment,
    profile_key: Option<sophia_config::DesktopProfileActivationKey>,
    directory: PolicySessionDirectory,
}

struct StartedPublicPolicyRuntime {
    supervisor: ProcessSupervisor,
    authentication: Option<WmLaunchAuthentication>,
    supervisor_state: sophia_runtime::SupervisorState,
    restart_policy: RestartPolicy,
    worker: PolicyTransportWorker,
    output_transport: Option<PreparedOutputTransport>,
    socket_path: std::path::PathBuf,
    checkpoint_path: std::path::PathBuf,
}

/// Whether rejecting a response with this outcome leaves the owner owing the
/// client a replacement cycle.
///
/// A stateless client that retries by waiting for a fresh snapshot times out if
/// the owner considers itself idle, and the owner is the party that observed
/// the scene move.
///
/// Retrying an invalid projection could spin on the same faulty proposal.
/// The connection stays ready for a new cause. A disconnected client has
/// no cycle to receive.
const fn public_policy_rearm_after_outcome(
    outcome: sophia_protocol::PolicyProjectionOutcome,
) -> bool {
    match outcome {
        sophia_protocol::PolicyProjectionOutcome::RejectedStale
        | sophia_protocol::PolicyProjectionOutcome::TimedOut => true,
        sophia_protocol::PolicyProjectionOutcome::Committed
        | sophia_protocol::PolicyProjectionOutcome::RejectedInvalid
        | sophia_protocol::PolicyProjectionOutcome::Disconnected => false,
    }
}

/// Folds owner-observed dirty outputs into at most one queued relayout cause.
///
/// Merging keeps the queue bounded: a stale-rejection storm re-arms repeatedly
/// but can never enqueue more than the one relayout entry it finds or creates.
fn materialize_public_dirty_cause(
    queue: &mut VecDeque<LivePublicPolicyCause>,
    pending: &mut BTreeSet<sophia_protocol::OutputId>,
    in_flight_source: Option<LiveWmProposalSource>,
) {
    if pending.is_empty() || in_flight_source == Some(LiveWmProposalSource::Relayout) {
        return;
    }
    if let Some(queued) = queue
        .iter_mut()
        .find(|queued| queued.source == LiveWmProposalSource::Relayout)
    {
        let mut outputs = queued
            .affected_outputs
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        outputs.append(pending);
        queued.affected_outputs = outputs.into_iter().collect();
        return;
    }
    let affected_outputs = std::mem::take(pending).into_iter().collect();
    queue.push_back(LivePublicPolicyCause {
        source: LiveWmProposalSource::Relayout,
        cause: sophia_protocol::PolicyRequestCause::SceneChanged,
        affected_outputs,
    });
}

fn enqueue_public_policy_cause(
    queue: &mut VecDeque<LivePublicPolicyCause>,
    in_flight_source: Option<LiveWmProposalSource>,
    in_flight: bool,
    cause: LivePublicPolicyCause,
) -> LiveWmRequestAdmission {
    let replaceable_interaction_update = matches!(
        cause.cause,
        sophia_protocol::PolicyRequestCause::Interaction {
            phase: sophia_protocol::PolicyInteractionPhase::Update,
            ..
        }
    );
    if replaceable_interaction_update
        && let Some(pending) = queue.iter_mut().rev().find(|pending| {
            pending.source == cause.source
                && matches!(
                    pending.cause,
                    sophia_protocol::PolicyRequestCause::Interaction {
                        phase: sophia_protocol::PolicyInteractionPhase::Update,
                        ..
                    }
                )
        })
    {
        *pending = cause;
        return LiveWmRequestAdmission::Duplicate;
    }
    if !matches!(
        cause.source,
        LiveWmProposalSource::Action(_)
            | LiveWmProposalSource::Chord(_)
            | LiveWmProposalSource::PointerGesture { .. }
    ) && (in_flight_source == Some(cause.source)
        || queue.iter().any(|pending| pending.source == cause.source))
    {
        return LiveWmRequestAdmission::Duplicate;
    }
    if queue.len().saturating_add(usize::from(in_flight)) >= WM_OWNER_REQUEST_CAPACITY {
        return LiveWmRequestAdmission::RejectedCapacity;
    }
    queue.push_back(cause);
    LiveWmRequestAdmission::Admitted
}

fn enqueue_public_policy_security_cancel(
    queue: &mut VecDeque<LivePublicPolicyCause>,
    in_flight: bool,
    cause: LivePublicPolicyCause,
) -> LiveWmRequestAdmission {
    debug_assert!(matches!(
        cause.cause,
        sophia_protocol::PolicyRequestCause::Interaction {
            phase: sophia_protocol::PolicyInteractionPhase::Cancel,
            ..
        }
    ));
    queue.retain(|pending| pending.source != cause.source);
    if queue.len().saturating_add(usize::from(in_flight)) >= WM_OWNER_REQUEST_CAPACITY
        && let Some(index) = queue.iter().rposition(|pending| {
            matches!(pending.source, LiveWmProposalSource::Relayout)
                || matches!(
                    pending.cause,
                    sophia_protocol::PolicyRequestCause::Interaction {
                        phase: sophia_protocol::PolicyInteractionPhase::Update,
                        ..
                    }
                )
        })
    {
        queue.remove(index);
    }
    if queue.len().saturating_add(usize::from(in_flight)) >= WM_OWNER_REQUEST_CAPACITY {
        return LiveWmRequestAdmission::RejectedCapacity;
    }
    queue.push_front(cause);
    LiveWmRequestAdmission::Admitted
}

fn policy_profile_identity(
    connection_epoch: u64,
    key: sophia_config::DesktopProfileActivationKey,
) -> Result<sophia_protocol::PolicyProfileIdentity, Box<dyn std::error::Error>> {
    sophia_protocol::PolicyProfileIdentity::new(
        connection_epoch,
        key.generation().raw(),
        key.digest().bytes(),
    )
    .map_err(|error| format!("desktop profile identity is invalid: {error:?}").into())
}

include!("public_policy/transport.rs");
include!("public_policy/authentication.rs");
include!("public_policy/output_service.rs");
include!("public_policy/output_authentication.rs");

impl PreparedPublicPolicyLaunch {
    fn new(config: &PersistentXtermSessionConfig) -> Result<Self, Box<dyn std::error::Error>> {
        let directory = PolicySessionDirectory::create(
            config.wm_socket_path.with_extension("policy"),
        )?;
        #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
        let directory = {
            let mut directory = directory;
            directory.private = PrivatePolicy::prepare(config)?;
            directory
        };
        let profile_fragments =
            sophia_config::stage_desktop_profile(&config.desktop_profile, directory.path())?;
        sophia_config::validate_desktop_profile_fragments(
            &profile_fragments,
            sophia_config::DesktopProfileActivationKey::from(&config.desktop_profile),
        )?;
        let key = sophia_config::DesktopProfileActivationKey::from(&config.desktop_profile);
        let policy_profile = PreparedAuthorityFragment::new(
            &profile_fragments,
            sophia_config::DesktopAuthority::Policy,
            key,
        )?;
        let shell_profile = PreparedAuthorityFragment::new(
            &profile_fragments,
            sophia_config::DesktopAuthority::Shell,
            key,
        )?;
        let shortcut_profile_slot = sophia_config::DesktopProfileCandidateSlot::with_candidate(
            config.shortcut_profile_candidate.clone(),
        )?;
        let broker_profile = PreparedAuthorityFragment::new(
            &profile_fragments,
            sophia_config::DesktopAuthority::Broker,
            key,
        )?;
        Ok(Self {
            wm_filesystem_qids: policy_transport_worker::PolicyFilesystemQids::new(),
            profile_fragments,
            directory,
            policy_profile,
            shell_profile,
            shortcut_profile_slot,
            broker_profile,
        })
    }

    fn start_runtime(
        &self,
        config: &PersistentXtermSessionConfig,
        process: &str,
        profile_key: Option<sophia_config::DesktopProfileActivationKey>,
        authentication: Option<&mut WmStartupContext<'_>>,
    ) -> Result<StartedPublicPolicyRuntime, Box<dyn std::error::Error>> {
        let mut transport = bind_public_policy_transport(&self.directory, profile_key, config.wm_transport)?;
        #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
        if matches!(transport, PublicPolicyTransport::Inherited { .. }) && authentication.is_none() {
            return Err("private WM requires launch authentication".into());
        }
        let socket_path = transport.socket_path().to_path_buf();
        let output_transport = (config.native_scanout && config.output_process.is_some())
            .then(|| {
                PreparedOutputTransport::bind(config, &self.directory.path().join("output-endpoint"))
            })
            .transpose()?;
        let checkpoint_path = self.directory.checkpoint_path();
        let spec = public_policy_launch_spec(
            config,
            process,
            &socket_path,
            &checkpoint_path,
            self.profile_fragments
                .path(sophia_config::DesktopAuthority::Policy),
            profile_key.is_some(),
        )?;
        let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::WindowManager, spec);
        let restart_policy = WM_RESTART_POLICY;
        let mut supervisor_state =
            sophia_runtime::SupervisorState::new(SupervisedProcessKind::WindowManager);
        let (state, command) = update_supervisor(
            supervisor_state,
            SupervisorEvent::StartRequested,
            restart_policy,
        );
        supervisor_state = state;
        let (authentication, factory, started) = if let Some(context) = authentication {
            let started = context.start(supervisor, command, &mut transport)?;
            supervisor = started.supervisor;
            (Some(started.authentication), Some(started.factory), SupervisorEvent::ProcessStarted)
        } else {
            (None, None, supervisor.apply(command)?
                .ok_or("public WM supervisor did not start the policy client")?)
        };
        transport.authorize(&supervisor)?;
        let (state, _) = update_supervisor(supervisor_state, started, restart_policy);
        supervisor_state = state;
        let worker = start_public_policy_worker_authenticated(transport, 1, profile_key, config.native_scanout, &supervisor, self.wm_filesystem_qids.clone(), factory)?;
        Ok(StartedPublicPolicyRuntime {
            supervisor,
            authentication,
            supervisor_state,
            restart_policy,
            worker,
            output_transport,
            socket_path,
            checkpoint_path,
        })
    }

    fn into_started(
        self,
        runtime: StartedPublicPolicyRuntime,
        profile_key: Option<sophia_config::DesktopProfileActivationKey>,
    ) -> StartedPublicPolicyLaunch {
        let Self {
            wm_filesystem_qids,
            profile_fragments,
            directory,
            policy_profile,
            shell_profile,
            shortcut_profile_slot,
            broker_profile,
        } = self;
        StartedPublicPolicyLaunch {
            wm_filesystem_qids,
            runtime,
            profile_fragments,
            policy_profile,
            shell_profile,
            shortcut_profile_slot,
            broker_profile,
            profile_key,
            directory,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PublicPolicyRestartDecision {
    Idle,
    AbortSettlement,
    Restart,
}

const fn public_policy_restart_decision(
    restart_requested: bool,
    process_exited: bool,
    settlement_pending: bool,
) -> PublicPolicyRestartDecision {
    if !restart_requested && !process_exited {
        PublicPolicyRestartDecision::Idle
    } else if settlement_pending {
        PublicPolicyRestartDecision::AbortSettlement
    } else {
        PublicPolicyRestartDecision::Restart
    }
}

include!("public_policy/output_responses.rs");
include!("public_policy/output_publication.rs");
include!("public_policy/projection.rs");

fn public_policy_surface_snapshots(
    layout: &PersistentLiveLayout,
    current_output: &BTreeMap<SurfaceId, sophia_protocol::OutputId>,
    committed_geometry: &BTreeMap<SurfaceId, Rect>,
    committed_presentation: &BTreeMap<
        SurfaceId,
        sophia_protocol::PolicyPresentationState,
    >,
    chrome: sophia_engine::SurfaceChromeStyle,
) -> Result<Vec<sophia_protocol::PolicySurfaceSnapshot>, Box<dyn std::error::Error>> {
    // Retained pixels outlive withdrawal. Only current authority/planning
    // facts grant a surface standing in the WM snapshot.
    let mut surface_ids = layout
        .planning_surfaces
        .keys()
        .chain(layout.authority_surface_facts.keys())
        .copied()
        .collect::<BTreeSet<_>>();
    surface_ids.retain(|surface| {
        layout.is_policy_managed(*surface)
            && layout.client_routes.client_for_surface(*surface).is_some()
            && (layout.mapped_surfaces.contains(surface)
                || layout.planning_surfaces.contains_key(surface)
                || layout.admissions.state(*surface)
                    != sophia_engine::SurfacePresentationAdmissionState::Inactive)
    });
    let mut surfaces = Vec::with_capacity(surface_ids.len());
    for surface in surface_ids {
        let facts = layout
            .layout_facts(surface)
            .ok_or("public WM scene lost a known surface")?;
        // `LayerSnapshot::generation` identifies committed raster content. It
        // may advance on every client repaint without changing a single fact
        // the spatial policy can act on. The public protocol field is instead
        // the authority's window-state generation: using the raster identity
        // here made ordinary Kitty drawing retire an in-flight layout as stale
        // and forced a stateful policy client rebuild for nearly every frame.
        let state_generation = layout
            .authority_surface_facts
            .get(&surface)
            .map(|facts| facts.generation)
            .unwrap_or(facts.generation);
        let kind = match facts.kind {
            sophia_protocol::LayoutNodeKind::Toplevel => {
                sophia_protocol::PolicySurfaceKind::Toplevel
            }
            sophia_protocol::LayoutNodeKind::Dialog => {
                sophia_protocol::PolicySurfaceKind::Dialog
            }
            sophia_protocol::LayoutNodeKind::Utility => {
                sophia_protocol::PolicySurfaceKind::Utility
            }
            sophia_protocol::LayoutNodeKind::Popup => sophia_protocol::PolicySurfaceKind::Popup,
            sophia_protocol::LayoutNodeKind::Unknown => {
                sophia_protocol::PolicySurfaceKind::Unknown
            }
        };
        use crate::diagnostics::wm_geometry::{Context, Operation, report_failure};
        let geometry_context = Context {
            operation: Operation::SnapshotConstraints,
            surface,
            output: current_output.get(&surface).copied(),
            clearance: chrome.clearance(),
            geometry: facts.geometry,
            constraints: Some(facts.constraints),
            requested_size: None,
        };
        surfaces.push(sophia_protocol::PolicySurfaceSnapshot {
            surface,
            generation: state_generation.max(1),
            current_output: current_output.get(&surface).copied(),
            kind,
            capabilities: sophia_protocol::LayoutNodeCapabilities::STANDARD_TOPLEVEL,
            constraints: sophia_engine::outer_surface_constraints(facts.constraints, chrome)
                .map_err(|cause| report_failure(geometry_context, cause))?,
            exact_size: None,
            requested_state: committed_presentation
                .get(&surface)
                .copied()
                .unwrap_or_default(),
            current_state: committed_presentation
                .get(&surface)
                .copied()
                .unwrap_or_default(),
            transient_owner: facts.presentation_owner,
            geometry: committed_geometry
                .get(&surface)
                .copied()
                .map(Ok)
                .unwrap_or_else(|| sophia_engine::outer_surface_geometry(facts.geometry, chrome))
                .map_err(|cause| {
                    report_failure(
                        Context {
                            operation: Operation::SnapshotGeometry,
                            ..geometry_context
                        },
                        cause,
                    )
                })?,
        });
    }
    surfaces.sort_by_key(|surface| surface.surface);
    Ok(surfaces)
}

include!("public_policy/output_facade.rs");

impl Drop for LivePublicPolicyState {
    fn drop(&mut self) {
        for (_, ticket) in std::mem::take(&mut self.control_tickets) {
            ticket.finish(if ticket.dispatched() { sophia_protocol::ControlOutcome::Indeterminate } else { sophia_protocol::ControlOutcome::Stale });
        }
        // The checkpoint parent outlives each peer endpoint so supervised
        // replacement can preserve private policy state. Drop the endpoint
        // worker first, then remove the checkpoint and its session directory.
        self.worker.take();
        let _ = std::fs::remove_file(&self.checkpoint_path);
    }
}

fn observe_public_output_generations(
    generations: &mut BTreeMap<sophia_protocol::OutputId, u64>,
    live: &mut BTreeSet<sophia_protocol::OutputId>,
    outputs: &[sophia_engine::HeadlessOutput],
) -> Result<(), Box<dyn std::error::Error>> {
    let next = outputs.iter().map(|output| output.id).collect::<BTreeSet<_>>();
    for output in next.difference(live) {
        let generation = generations.entry(*output).or_insert(0);
        *generation = generation
            .checked_add(1)
            .ok_or("public WM output generation exhausted")?;
    }
    *live = next;
    Ok(())
}

fn public_session_operations(
    config: &PersistentXtermSessionConfig,
) -> (
    Vec<sophia_protocol::PolicySessionOperation>,
    BTreeMap<u64, WmSessionAction>,
) {
    let issuer = NEXT_POLICY_OPERATION_ISSUER.fetch_add(1, Ordering::Relaxed);
    assert!(
        issuer != 0 && issuer <= (u64::MAX >> 16),
        "public policy operation issuer identity exhausted"
    );
    let token = |slot: u16| (issuer << 16) | u64::from(slot);
    let mut operations = Vec::new();
    let mut actions = BTreeMap::new();
    let mut admit = |slot: u16, token: u64, action: WmSessionAction, target: bool| {
        operations.push(sophia_protocol::PolicySessionOperation {
            token,
            slot,
            permits_surface_target: target,
        });
        actions.insert(token, action);
    };
    if !config.normal_session || config.applications.terminal.is_some() {
        admit(
            1,
            token(1),
            WmSessionAction::LaunchApplication {
                application: TERMINAL_APPLICATION_ID,
            },
            false,
        );
    }
    if config.normal_session && config.applications.browser.is_some() {
        admit(
            2,
            token(2),
            WmSessionAction::LaunchApplication {
                application: BROWSER_APPLICATION_ID,
            },
            false,
        );
    }
    admit(3, token(3), WmSessionAction::CloseFocused, true);
    if config.applications.logout_enabled {
        admit(4, token(4), WmSessionAction::Logout, false);
    }
    // Reloading the profile and replacing the policy client are always
    // available. Neither depends on a configured application, and a desktop
    // whose configuration is wrong is exactly the one that needs them.
    admit(5, token(5), WmSessionAction::ReloadProfile, false);
    admit(6, token(6), WmSessionAction::RestartWm, false);
    if config.application_catalog.is_some() {
        admit(7, token(7), WmSessionAction::LaunchApplication { application: LAUNCHER_APPLICATION_ID }, false);
    }
    (operations, actions)
}

fn wm_bubblewrap_domain(
    config: &PersistentXtermSessionConfig,
) -> Result<sophia_runtime::ProtectionDomainSpec, sophia_runtime::ProtectionDomainSpecError> {
    let roles = [sophia_runtime::ProtectionDomainRole::SpatialPolicy];
    Ok(sophia_runtime::ProtectionDomainSpec::bubblewrap(roles)?
        .bubblewrap_path(&config.bubblewrap))
}

fn public_policy_launch_spec(
    config: &PersistentXtermSessionConfig,
    process: &str,
    socket_path: &std::path::Path,
    checkpoint_path: &std::path::Path,
    candidate_path: &std::path::Path,
    require_profile_activation: bool,
) -> Result<ProcessLaunchSpec, sophia_runtime::ProtectionDomainSpecError> {
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    if config.wm_launch != WmLaunch::Bubblewrap {
        let domain = match config.wm_launch {
            WmLaunch::Native => sophia_runtime::ProtectionDomainSpec::linux_wm_probe(),
            WmLaunch::PrivateBubblewrap => wm_bubblewrap_domain(config)?,
            WmLaunch::Bubblewrap => unreachable!(),
        };
        return Ok(ProcessLaunchSpec::new(process)
            .process_group()
            .protection_domain(domain.path(sophia_runtime::ProtectionPath::read_only(process))?));
    }
    let spec = ProcessLaunchSpec::new(process)
        .env(config.wm_transport.socket_env(), socket_path)
        .env("SOPHIA_WM_POLICY_CHECKPOINT", checkpoint_path)
        .env("SOPHIA_WM_POLICY_CANDIDATE", candidate_path)
        .process_group();
    let spec = if require_profile_activation {
        spec.env("SOPHIA_WM_POLICY_PROFILE_ACTIVATION", "required")
    } else {
        spec
    };
    let spec = config.wm_process_args.iter().fold(
        spec,
        |spec, argument| spec.arg(argument),
    );
    let mut domain = wm_bubblewrap_domain(config)?
        .path(sophia_runtime::ProtectionPath::read_only(candidate_path))?
        .path(sophia_runtime::ProtectionPath::read_only(
            socket_path
                .parent()
                .expect("a public policy socket always has a parent"),
        ))?
        .path(sophia_runtime::ProtectionPath::read_write(
            checkpoint_path
                .parent()
                .expect("a public policy checkpoint always has a parent"),
        ))?;
    for executable in &config.wm_process_executable_grants {
        domain = domain.path(sophia_runtime::ProtectionPath::read_only(executable))?;
    }
    Ok(spec.protection_domain(domain))
}

include!("public_policy/session_start.rs");
include!("public_policy/requests.rs");
include!("public_policy/restart.rs");
include!("public_policy/work_areas.rs");
include!("public_policy/commit_and_proof.rs");

include!("public_policy/proposal.rs");

include!("profile_reload.rs");
