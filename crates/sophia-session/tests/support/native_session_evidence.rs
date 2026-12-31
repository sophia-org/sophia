#![cfg(test)]
use super::*;

fn successful(submissions: usize, retirements: usize) -> NativeEvidenceSnapshot {
    NativeEvidenceSnapshot {
        submissions,
        retirements,
        nonzero_exports: submissions,
        ..Default::default()
    }
}

#[test]
fn replacements_preserve_disjoint_history_and_immediate_exit() {
    let mut session = NativeSessionEvidence::default();
    for reason in [
        "startup",
        "seat_resume",
        "vt_rejected",
        "disable_timeout",
        "startup_recovery",
        "topology_rebuild",
    ] {
        session.open(reason);
        session.close(&successful(100, 99), reason);
    }
    session.open("seat_resume");
    session.close(&successful(2, 0), "completion");
    let totals = session.snapshot(None);
    assert_eq!((totals.submissions, totals.retirements), (602, 594));
    assert!(totals.clean());
    assert_eq!(session.epoch, 7);
}

#[test]
fn previous_failures_and_unsettled_ownership_cannot_be_repaired_by_replacement() {
    let mut session = NativeSessionEvidence::default();
    session.open("startup");
    session.close(
        &NativeEvidenceSnapshot {
            submit_failures: 1,
            callback_rejected: 2,
            in_flight: true,
            cleanup_pending: true,
            ..successful(5, 3)
        },
        "forced_detach",
    );
    session.open("seat_resume");
    session.close(&successful(200, 199), "completion");
    let totals = session.snapshot(None);
    assert!(!totals.clean());
    assert_eq!(totals.submit_failures, 1);
    assert_eq!(totals.callback_rejected, 2);
    assert_eq!(session.unsettled_owners, 1);
    assert!(totals.in_flight && totals.cleanup_pending);
}

// Guest 162542. All three bounded readbacks saw black during the fade.
// The 145 export attempts below count exports, not framebuffer reads.
fn dark_start() -> NativeEvidenceSnapshot {
    NativeEvidenceSnapshot {
        submissions: 143,
        retirements: 142,
        callback_accepted: 142,
        mixed_exports: 145,
        export_attempts: 145,
        nonzero_exports: 0,
        ..Default::default()
    }
}

fn desktop() -> super::super::PersistentXtermSessionConfig {
    super::super::PersistentXtermSessionConfig::from_args(&[
        "--no-config".into(),
        "--no-input".into(),
        "--session-mode=normal".into(),
        "--session-app=terminal=/usr/bin/xterm".into(),
        "--session-start=terminal".into(),
        "--max-runtime-ms=30000".into(),
    ])
    .unwrap()
}

#[test]
fn a_clean_desktop_can_log_out_after_three_black_samples() {
    let totals = dark_start();
    assert!(super::super::independent_native_output_presented(
        totals.submissions,
        totals.retirements,
        totals.callback_accepted,
        true,
    ));
    assert!(totals.clean());
    let mut config = desktop();
    assert!(!config.startup_proof_requested());
    let ordinary = config.native_pixel_proof(true, false);
    assert_eq!(ordinary.check_session(&totals), Ok(()));
    assert_eq!(ordinary.check_heads([totals.nonzero_exports]), Ok(()));
    assert_eq!(totals.nonzero_exports, 0);

    config.startup_ready_timeout = Some(Duration::from_secs(2));
    assert!(config.startup_proof_requested());
    let proof = config.native_pixel_proof(true, false);
    assert!(proof.check_session(&totals).is_err());
    assert!(proof.check_heads([totals.nonzero_exports]).is_err());
    assert_eq!(
        config.native_pixel_proof(false, false),
        NativePixelProof::NotRequired
    );
}

#[test]
fn a_missing_retirement_or_cleanup_debt_fails_regardless_of_pixel_proof() {
    for mut totals in [dark_start(), successful(143, 142)] {
        assert!(totals.clean());
        totals.cleanup_pending = true;
        assert!(!totals.clean());
        totals.cleanup_pending = false;
        totals.retirements = 0;
        assert!(!totals.clean());
    }
}

#[test]
fn a_replaced_head_does_not_erase_the_session_proof_requirement() {
    let mut config = desktop();
    config.direct_overlay_proof = true;
    let lit = successful(143, 142);
    for replaced in [false, true] {
        let proof = config.native_pixel_proof(true, replaced);
        assert!(proof.check_session(&dark_start()).is_err());
        assert!(proof.check_session(&lit).is_ok());
        assert!(proof.check_heads([0, 1]).is_ok());
        assert_eq!(proof.check_heads([0, 0]).is_ok(), replaced);
    }
}

#[test]
fn normal_mode_proof_controls_still_require_a_lit_sample() {
    use super::super::{PublicPolicyFaultPoint, WmActionId};

    let plain = desktop();
    macro_rules! requires_light {
        ($field:ident, $value:expr) => {{
            let mut config = plain.clone();
            config.$field = $value;
            assert!(!config.startup_proof_requested());
            assert_eq!(
                config.native_pixel_proof(true, false),
                NativePixelProof::SessionAndCurrentHeads,
                stringify!($field)
            );
        }};
    }
    requires_light!(direct_cursor_proof, true);
    requires_light!(direct_overlay_proof, true);
    requires_light!(output_proof_readback, true);
    requires_light!(output_proof_peer_loss_after_apply, true);
    requires_light!(
        wm_public_fault_after,
        Some(PublicPolicyFaultPoint::Prepared)
    );
    requires_light!(
        wm_public_restart_after_action,
        Some(WmActionId::from_raw(1))
    );
    requires_light!(shell_proof_restart_after_visible, Some(1));
    requires_light!(firefox_m8_proof, true);
    requires_light!(firefox_m10_proof, true);
    requires_light!(firefox_m10_rendering_proof, true);
    requires_light!(firefox_m10_dialog_proof, true);
    requires_light!(firefox_m10_primary_proof, true);
    requires_light!(firefox_m10_selection_proof, true);
    requires_light!(firefox_m10_lifecycle_proof, true);
}

#[test]
fn maxima_gauges_and_sample_populations_have_different_aggregation_rules() {
    let mut first = successful(5, 4);
    first.max_submit_to_page_flip = Duration::from_millis(20);
    first.resources.uploads = 20;
    first.resources.snapshot_live_entries = 10;
    first.resources.frame_slots_high_watermark = 3;
    first
        .cost
        .record_offer_to_submit(false, Duration::from_micros(1));
    let mut next = successful(2, 1);
    next.max_submit_to_page_flip = Duration::from_millis(5);
    next.resources.uploads = 3;
    next.resources.snapshot_live_entries = 2;
    next.resources.frame_slots_high_watermark = 2;
    for _ in 0..3 {
        next.cost
            .record_offer_to_submit(false, Duration::from_micros(100));
    }
    first.append(&next);
    assert_eq!(first.max_submit_to_page_flip, Duration::from_millis(20));
    assert_eq!(first.resources.uploads, 23);
    assert_eq!(first.resources.snapshot_live_entries, 2);
    assert_eq!(first.resources.frame_slots_high_watermark, 3);
    let summary = first.cost.composed.offer_to_submit.summary().unwrap();
    assert_eq!((summary.frames, summary.p50), (4, 100));
    first.append(&NativeEvidenceSnapshot::default());
    assert_eq!(first.resources.snapshot_live_entries, 0);
    assert_eq!(first.resources.uploads, 23);
}

#[test]
#[should_panic(expected = "closed twice")]
fn duplicate_close_is_not_silently_counted() {
    let mut session = NativeSessionEvidence::default();
    session.open("startup");
    session.close(&successful(1, 1), "seat_release");
    session.close(&successful(1, 1), "seat_release");
}

#[test]
fn managed_resource_gauges_follow_the_owner_and_peaks_survive_its_absence() {
    let sample = |n: usize| NativeEvidenceSnapshot {
        resources: LivePersistentRenderMetrics {
            capture_pool_live_count: n,
            capture_pool_live_bytes: 2 * n as u64,
            capture_pool_idle_count: 3 * n,
            capture_pool_idle_bytes: 4 * n as u64,
            capture_managed_images: 5 * n,
            capture_pending_fences: 6 * n,
            capture_prepared_destinations: 7 * n,
            snapshot_budget_count: 8 * n,
            snapshot_budget_bytes: 9 * n as u64,
            capture_pool_peak_bytes: 10 * n as u64,
            snapshot_budget_peak_count: 11 * n,
            snapshot_budget_peak_bytes: 12 * n as u64,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut totals = NativeEvidenceSnapshot::default();
    for (current, peak) in [(4, 4), (2, 4), (0, 4), (6, 6)] {
        totals.append(&sample(current));
        let r = totals.resources;
        assert_eq!(r.capture_pool_live_count, current);
        assert_eq!(r.capture_pool_live_bytes, 2 * current as u64);
        assert_eq!(r.capture_pool_idle_count, 3 * current);
        assert_eq!(r.capture_pool_idle_bytes, 4 * current as u64);
        assert_eq!(r.capture_managed_images, 5 * current);
        assert_eq!(r.capture_pending_fences, 6 * current);
        assert_eq!(r.capture_prepared_destinations, 7 * current);
        assert_eq!(r.snapshot_budget_count, 8 * current);
        assert_eq!(r.snapshot_budget_bytes, 9 * current as u64);
        assert_eq!(r.capture_pool_peak_bytes, 10 * peak as u64);
        assert_eq!(r.snapshot_budget_peak_count, 11 * peak);
        assert_eq!(r.snapshot_budget_peak_bytes, 12 * peak as u64);
    }
}

#[test]
fn an_abandoned_replacement_is_opened_and_closed_like_any_other_owner() {
    // The topology phase opens each adopted replacement before resuming onto
    // it; a refused resume then closes that owner with no submissions.
    let mut session = NativeSessionEvidence::default();
    session.open("startup");
    session.close(&successful(10, 10), "topology_rebuild");
    assert_eq!(session.open("topology_rebuild"), 2);
    session.close(&NativeEvidenceSnapshot::default(), "replacement_refused");
    let totals = session.snapshot(None);
    assert_eq!((totals.submissions, totals.retirements), (10, 10));
    assert_eq!(session.unsettled_owners, 0);
    assert_eq!(session.epoch, 2);
}

/// Worker accounting proposal 01: combined counts add once per owner, a
/// repeated snapshot adds nothing, and an owner that closed owing a combined
/// cell stays visible after a clean replacement.
#[cfg(feature = "experimental-combined-frame-job")]
#[test]
fn combined_worker_counts_add_once_per_owner_and_debt_at_close_stays_visible() {
    use sophia_backend_live::LiveRendererCombinedWorkerMetrics as Counts;
    let owner = |accepted: usize, owed: usize| NativeEvidenceSnapshot {
        resources: LivePersistentRenderMetrics {
            worker_combined: Counts {
                admissions: accepted + owed,
                holds: accepted + owed,
                acceptances: accepted,
                completions: accepted,
                cells_not_free: owed,
                ..Counts::default()
            },
            ..Default::default()
        },
        ..successful(1, 1)
    };
    let mut session = NativeSessionEvidence::default();
    session.open("startup");
    session.close(&owner(10, 1), "topology_rebuild");
    session.open("topology_rebuild");
    session.close(&owner(5, 0), "completion");
    let first = session.snapshot(None).resources.worker_combined;
    assert_eq!(
        session.snapshot(None).resources.worker_combined,
        first,
        "a repeated snapshot adds nothing"
    );
    assert_eq!(
        (
            first.admissions,
            first.holds,
            first.acceptances,
            first.completions
        ),
        (16, 16, 15, 15)
    );
    assert_eq!(
        first.cells_not_free, 1,
        "a clean later owner does not erase the debt at close"
    );

    let mut clean = NativeSessionEvidence::default();
    clean.open("startup");
    clean.close(&owner(3, 0), "topology_rebuild");
    clean.open("topology_rebuild");
    clean.close(&owner(4, 0), "completion");
    let totals = clean.snapshot(None).resources.worker_combined;
    assert_eq!(
        (
            totals.acceptances,
            totals.completions,
            totals.cells_not_free
        ),
        (7, 7, 0)
    );
}
