#[derive(Clone, Debug)]
struct LiveOutputTopologyExecution {
    effect: crate::live_output_authority::LiveOutputAuthorityEffect,
    published_outputs: Vec<sophia_engine::HeadlessOutput>,
    phase: LiveOutputTopologyExecutionPhase,
    preparation_deadline: Instant,
    first_frames:
        BTreeMap<sophia_protocol::OutputId, sophia_backend_live::LiveProductionNativeFrameId>,
    frontend_candidate_published: bool,
    /// Whether this candidate has already forced presentation quiescence. The
    /// escalation is one-shot: a second expiry rejects rather than skipping
    /// more client work.
    quiescence_escalated: bool,
    last_preparation_progress:
        Option<sophia_backend_live::LiveProductionNativeTopologyPreparationReport>,
    /// Set on the first rollback turn. The reverse apply waits for candidate
    /// presentation ownership to settle, with its own deadline.
    rollback_quiescence: Option<OutputTopologyRollbackQuiescence>,
}

const OUTPUT_TOPOLOGY_QUIESCENCE_TIMEOUT: Duration = Duration::from_secs(2);

/// How long a committed topology waits for its layout to reach a screen before
/// input is restored anyway.
///
/// Generous relative to a client redraw and short relative to a desktop that
/// feels dead: pointer motion is dropped and every non-shortcut key discarded
/// for the whole wait, so an unbounded one is worse than presenting a frame
/// late.
const OUTPUT_TOPOLOGY_PRESENTATION_TIMEOUT: Duration = Duration::from_secs(2);

fn begin_output_topology_first_presentation_rollback<NativeRollback, PolicyRollback>(
    phase: &mut LiveOutputTopologyExecutionPhase,
    transaction: sophia_protocol::TransactionId,
    failure: &str,
    request_native_rollback: NativeRollback,
    reject_policy_candidate: PolicyRollback,
) -> Result<bool, Box<dyn std::error::Error>>
where
    NativeRollback: FnOnce(String) -> Result<(), Box<dyn std::error::Error>>,
    PolicyRollback:
        FnOnce(sophia_protocol::TransactionId) -> Result<(), Box<dyn std::error::Error>>,
{
    if *phase != LiveOutputTopologyExecutionPhase::AwaitingFirstPresentation {
        return Ok(false);
    }
    request_native_rollback(format!("first topology presentation failed: {failure}"))?;
    // Once the physical owner accepted reverse apply, retain that fact even if
    // policy notification fails. Session completion can then finish rollback
    // without mistaking the candidate for a merely queued transaction.
    *phase = LiveOutputTopologyExecutionPhase::RollingBack;
    reject_policy_candidate(transaction)?;
    Ok(true)
}

const fn hardware_output_snapshot_is_stale(snapshot_epoch: u64, current_epoch: u64) -> bool {
    snapshot_epoch <= current_epoch
}
