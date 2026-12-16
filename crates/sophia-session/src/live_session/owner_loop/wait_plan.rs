fn shell_feedback_after_visit(at_visit: Option<u64>, before_wait: Option<u64>) -> bool {
    matches!((at_visit, before_wait), (Some(a), Some(b)) if a != b)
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
    cursor: bool,
    control: bool,
) -> owner_wake::WaitPlan {
    use owner_wake::{WaitPlan, WaitReason as R};
    let mut plan = WaitPlan::new(Duration::from_millis(25), R::Maintenance);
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
    debug_assert_eq!(
        plan.timeout,
        authority_wait_timeout(
            owner_input_work_pending(physical_input, proof_session, held), cursor, control,
        ),
    );
    plan
}
