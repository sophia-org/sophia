use super::*;

pub(super) fn role_limits(
    grant: ContentGrant,
    role: ShellComponentRole,
    has_dock: bool,
    count: usize,
    frame_with_edge: bool,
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
    let four = count == 4;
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
    // Revision 13 needs a second image slot. Charge it to the bar before
    // peers race to register their rings. Leave at least one retiring image.
    if frame_with_edge && role == ShellComponentRole::Bar {
        match (count, has_dock) {
            (3, false) => limits.max_retiring_bytes = 4 * MIB,
            (4, _) => {
                limits.max_resident_bytes = 7 * MIB;
                limits.max_retiring_bytes = 3 * MIB;
            }
            _ => {}
        }
    }
    limits
}

/// The two ceilings that draft revision 20 raises. The other limits stay: 128
/// targets with the most surfaces and placements still fit the candidate bytes.
#[cfg(all(
    feature = "experimental-target-pointer",
    target_os = "linux",
    target_arch = "x86_64"
))]
pub(super) fn raise_to_r20(limits: &mut ContentLimits) {
    limits.max_candidate_targets = 128;
    limits.max_popout_extent_px = 2048;
}

/// Three independent pairs of pictures, one copy per source. Physical
/// source and destination extents are funded separately before exec.
#[cfg(all(
    feature = "experimental-output-bindings",
    target_os = "linux",
    target_arch = "x86_64"
))]
pub(super) fn set_output_bar_limits(limits: &mut ContentLimits) {
    raise_to_r20(limits);
    limits.max_resource_bytes = 2 * MIB;
    limits.max_staging_bytes = 4 * MIB;
    limits.max_resident_bytes = 12 * MIB;
    limits.max_retiring_bytes = 12 * MIB;
    limits.max_allocations_total = 3;
    limits.max_allocations_per_output = 2;
    limits.max_popouts_per_output = 1;
    limits.max_live_resources = 6;
    limits.max_open_transfers = 2;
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
