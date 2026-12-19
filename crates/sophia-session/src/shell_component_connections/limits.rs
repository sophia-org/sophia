use super::*;

pub(super) fn role_limits(
    grant: ContentGrant,
    role: ShellComponentRole,
    has_dock: bool,
    four: bool,
) -> ContentLimits {
    let mut limits = ContentLimits::prototype(grant);
    if role == ShellComponentRole::Edge {
        limits.max_resource_bytes = MIB;
        limits.max_staging_bytes = MIB;
        limits.max_resident_bytes = 2 * MIB;
        limits.max_retiring_bytes = 2 * MIB;
        limits.max_popouts_per_output = 0;
        limits.max_margin_logical = 0;
        return limits;
    }
    // Four stores and their single-slot image rings use 3 × 19 + 6 MiB
    // plus headers. Keep every smaller inventory's existing grants intact.
    if four {
        limits.max_resource_bytes = 3 * MIB;
    }
    limits.max_staging_bytes = limits.max_resource_bytes;
    if has_dock {
        limits.max_resident_bytes = 8 * MIB;
        limits.max_retiring_bytes = 5 * MIB;
    } else {
        limits.max_resident_bytes = 12 * MIB;
        limits.max_retiring_bytes = 8 * MIB;
    }
    limits
}

pub(super) fn record_reconnect_budget(
    slot: usize,
    role: ShellComponentRole,
    nominal: &ContentLimits,
    budget: ContentReconnectBudget,
    allowance: ContentReconnectAllowance,
    granted: Option<&ContentLimits>,
) {
    let status = if granted.is_some() {
        "admitted_reduced"
    } else {
        "admission_refused"
    };
    let role = role.record_name();
    let nominal_bytes =
        nominal.max_staging_bytes + nominal.max_resident_bytes + nominal.max_retiring_bytes;
    let ContentReconnectAllowance {
        available_bytes,
        available_backing_bytes,
        required_bytes,
        required_backing_bytes,
    } = allowance;
    let constraint =
        if available_bytes < required_bytes || available_backing_bytes < required_backing_bytes {
            "bytes"
        } else if granted.is_none()
            && (budget.active_epochs >= MAX_SHELL_COMPONENTS
                || budget.active_epochs + budget.retired_epochs
                    >= ContentEpochRegistry::MAX_RETAINED_EPOCHS)
        {
            "epochs"
        } else if granted.is_none() {
            "reservation"
        } else {
            "bytes"
        };
    let (staging_bytes, resident_bytes, retiring_bytes) = granted.map_or((0, 0, 0), |limits| {
        (
            limits.max_staging_bytes,
            limits.max_resident_bytes,
            limits.max_retiring_bytes,
        )
    });
    // Emit typed host accounting before the process owner reduces errors to
    // text. One record per actual attempt, paced by the existing retry owner.
    crate::session_eprintln!(
        "sophia_shell_component schema=1 status={status} cause=content_budget budget_constraint={constraint} slot={slot} role={role} connection_epoch={} content_grant_epoch={} source_capacity_bytes={} backing_capacity_bytes={} nominal_bytes={nominal_bytes} own_retired_bytes={} own_retired_epochs={} reserved_bytes={} reserved_backing_bytes={} available_bytes={available_bytes} available_backing_bytes={available_backing_bytes} required_bytes={required_bytes} required_backing_bytes={required_backing_bytes} active_epochs={} retired_epochs={} active_capacity={} epoch_capacity={} staging_bytes={staging_bytes} resident_bytes={resident_bytes} retiring_bytes={retiring_bytes}",
        nominal.grant.connection_epoch,
        nominal.grant.content_grant_epoch,
        budget.capacity_bytes,
        budget.capacity_backing_bytes,
        budget.own_retired_bytes,
        budget.own_retired_epochs,
        budget.reserved_bytes,
        budget.reserved_backing_bytes,
        budget.active_epochs,
        budget.retired_epochs,
        MAX_SHELL_COMPONENTS,
        ContentEpochRegistry::MAX_RETAINED_EPOCHS,
    );
}
