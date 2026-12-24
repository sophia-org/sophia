fn shell_feedback_after_visit(at_visit: Option<u64>, before_wait: Option<u64>) -> bool {
    matches!((at_visit, before_wait), (Some(a), Some(b)) if a != b)
}

fn shell_output_pending(
    shell: Option<&LiveMetadataShell>,
    components: Option<&metadata_shell::component_session::ShellComponentSession>,
) -> bool {
    shell.is_some_and(|s| s.output_pending()) || components.is_some_and(|c| c.output_pending())
}

/// Return whether a live reader still owes an ACK, even at the cutoff.
fn account_shell_feedback(
    snapshot: &mut SessionQuiescenceSnapshot,
    at_visit: Option<u64>,
    runtime: Option<&LiveProductionVisualRuntime>,
    shell: Option<&LiveMetadataShell>,
    components: Option<&metadata_shell::component_session::ShellComponentSession>,
    before_deadline: bool,
) -> bool {
    let components = components.filter(|_| runtime.is_some());
    // Give a reader the rest of this drain to collect its outcome. A missing
    // ACK alone must never fail shutdown or extend the deadline.
    let awaiting_ack = shell.is_some_and(|s| s.outcome_ack_pending())
        || components.is_some_and(|c| c.outcome_ack_pending());
    // A late flip can leave the shell one visit behind even after KMS is idle.
    if shell_feedback_after_visit(at_visit, runtime.map(|r| r.shell_retirement_serial()))
        || shell_output_pending(shell, components)
        || (before_deadline && awaiting_ack)
    {
        snapshot.pending_coordinator_work = snapshot.pending_coordinator_work.saturating_add(1);
    }
    awaiting_ack
}

fn cap_shell_output_wait(plan: &mut owner_wake::WaitPlan, retired: bool, queued: bool) {
    use owner_wake::WaitReason::ShellOutput;
    // New feedback gets one immediate visit. A blocked publication still
    // needs its usual retry budget on subsequent turns.
    if retired || queued {
        plan.pending(ShellOutput);
        let budget = if retired { Duration::ZERO } else { Duration::from_millis(1) };
        plan.cap(budget, ShellOutput);
    }
}

// Deadline attribution preserves the existing short and maintenance budgets.
fn authority_wait_plan(
    physical_input: bool,
    proof_session: bool,
    held: OwnerHeldWork,
    motion_until_due: Option<Duration>,
    cursor: bool,
    control: bool,
) -> owner_wake::WaitPlan {
    use owner_wake::{WaitPlan, WaitReason as R};
    let mut plan = WaitPlan::new(Duration::from_millis(25), R::Maintenance);
    // Buffered motion is delivered at a deadline known when it is first held,
    // so the owner waits for that deadline and does not poll for it (t389).
    // An overdue deadline keeps the 1 ms budget motion had before and never
    // gives a zero wait: routing can be suppressed while motion is held, and
    // nothing delivers it or clears its timestamp until routing runs again.
    // First, so an overdue motion keeps the Input attribution it always had.
    if let Some(until_due) = motion_until_due {
        plan.pending(R::Input);
        // Without a poller no holder caps the wait; motion does not either.
        if physical_input {
            plan.cap(until_due.max(Duration::from_millis(1)), R::Input);
        }
    }
    // Record overlapping work independently of the one cap that wins. This
    // order is also the stable tie-break for equal 1 ms caps.
    for (pending, reason) in [
        (held.input, R::Input),
        (held.input_receipts, R::InputReceipts),
        (held.frames, R::Frames),
        (held.output_topology, R::Topology),
        (held.seat, R::Seat),
        (held.shell_interaction, R::ShellInteraction),
        (held.lifecycle, R::Lifecycle),
    ] {
        if pending {
            plan.pending(reason);
            if physical_input {
                plan.cap(Duration::from_millis(1), reason);
            }
        }
    }
    for (active, reason) in [
        (cursor, R::Cursor),
        (control, R::Controls),
        (physical_input && proof_session, R::Proof),
    ] {
        if active {
            plan.pending(reason);
            plan.cap(Duration::from_millis(1), reason);
        }
    }
    debug_assert!(
        motion_until_due.is_some()
            || plan.timeout
                == authority_wait_timeout(
                    owner_input_work_pending(physical_input, proof_session, held), cursor, control,
                ),
    );
    plan
}
