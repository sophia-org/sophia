#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NativeOutputCancellationRequest {
    AbortPreparation,
    Rollback,
}

/// Cancel through the physical owner before notifying policy. The caller
/// retains the resulting execution phase even when policy notification fails,
/// so completion can finish an already accepted rollback.
fn cancel_output_topology_execution<Native, Policy>(
    phase: &mut LiveOutputTopologyExecutionPhase,
    request_native: Native,
    reject_policy: Policy,
) -> Result<(), Box<dyn std::error::Error>>
where
    Native: FnOnce(
        NativeOutputCancellationRequest,
    ) -> Result<
        Option<sophia_backend_live::LiveProductionNativeTopologyPreparationPhase>,
        Box<dyn std::error::Error>,
    >,
    Policy: FnOnce() -> Result<(), Box<dyn std::error::Error>>,
{
    use LiveOutputTopologyExecutionPhase as Execution;
    use NativeOutputCancellationRequest as Request;
    use sophia_backend_live::LiveProductionNativeTopologyPreparationPhase as NativePhase;

    let request = match *phase {
        // Quiescence cancellation has its own reducer, before native work.
        Execution::WaitingForQuiescence | Execution::RollingBack => return Ok(()),
        Execution::Preparing | Execution::Applying => Request::AbortPreparation,
        Execution::AwaitingFirstPresentation | Execution::Reconciling => Request::Rollback,
    };
    let native_phase = request_native(request)?;
    match *phase {
        Execution::Preparing => {
            // The preparation service drains resources and reports its
            // terminal failure before policy settles the candidate.
            Ok(())
        }
        Execution::Applying => match native_phase {
            Some(NativePhase::RollingBack) => {
                *phase = Execution::RollingBack;
                reject_policy()
            }
            Some(NativePhase::Failed) => {
                // No card was mutated. Reuse preparation's resource cleanup
                // and terminal path, without claiming rollback has completed.
                *phase = Execution::Preparing;
                Ok(())
            }
            phase => Err(format!(
                "output cancellation produced an invalid native phase: {phase:?}"
            )
            .into()),
        },
        Execution::AwaitingFirstPresentation | Execution::Reconciling => {
            *phase = Execution::RollingBack;
            reject_policy()
        }
        Execution::WaitingForQuiescence | Execution::RollingBack => unreachable!(),
    }
}

/// What an overdue page flip does to the session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StalledMonitorAnswer {
    /// The session goes on without the monitor.
    LeaveOut,
    /// The monitor change is rolled back.
    RollBack,
    /// The running phase of the change has its own end, which decides alone.
    PhaseDecides,
}

/// Both places that see an overdue page flip ask here, so that it does not
/// matter which of them sees it first.
const fn stalled_monitor_answer(
    change: Option<LiveOutputTopologyExecutionPhase>,
) -> StalledMonitorAnswer {
    use LiveOutputTopologyExecutionPhase as Phase;
    match change {
        None => StalledMonitorAnswer::LeaveOut,
        Some(Phase::AwaitingFirstPresentation) => StalledMonitorAnswer::RollBack,
        Some(
            Phase::WaitingForQuiescence
            | Phase::Preparing
            | Phase::Applying
            | Phase::Reconciling
            | Phase::RollingBack,
        ) => StalledMonitorAnswer::PhaseDecides,
    }
}

/// The one line about a change that a silent monitor held up.
fn given_up_record(transaction: TransactionId, reason: &str) -> String {
    format!(
        "sophia_live_output_topology schema=1 status=given_up transaction={} reason={reason:?}",
        transaction.raw(),
    )
}

/// Tells the X frontend the published topology again if it has the candidate.
fn restore_frontend_output_topology(
    execution: &LiveOutputTopologyExecution,
    owner: &mut LiveOutputTopologyOwner,
    frontend: FrontendService<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    if !execution.frontend_candidate_published {
        return Ok(());
    }
    let generation = owner
        .publication_generation
        .checked_add(2)
        .ok_or("output publication generation exhausted")?;
    let snapshot =
        output_topology_on_outputs(
            &execution.effect.published_snapshot,
            &execution.published_outputs,
            generation,
        )?;
    let (ack_sender, ack_receiver) = sync_channel(1);
    frontend.update_output_topology(snapshot, ack_sender)?;
    if !matches!(
        ack_receiver.recv_timeout(Duration::from_secs(1))?,
        sophia_protocol::AuthorityOutputUpdateOutcome::Applied { .. }
    ) {
        return Err("X frontend rejected topology rollback".into());
    }
    owner.observe_policy_transport_rollback(generation)?;
    Ok(())
}
