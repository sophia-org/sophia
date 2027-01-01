use super::*;
use sophia_backend_live::{
    LibdrmNativeOutputCapability, LibdrmNativeOutputTiming, LibdrmNativeVrrPropertyDiscoveryStatus,
};
use sophia_protocol::OutputId;

#[test]
fn reservation_changes_preserve_realized_output_positions() {
    use sophia_protocol::{
        AxisSpan, OutputEdge, OutputReservation, SurfaceOutputReservations, SurfacePresentationRole,
    };

    let mut fixture = ReloadFixture::new();
    let large = sophia_engine::HeadlessOutput {
        size: Size {
            width: 2560,
            height: 1440,
        },
        ..sophia_engine::HeadlessOutput::deterministic()
    };
    let small = sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(2),
        size: Size {
            width: 1920,
            height: 1080,
        },
        ..large
    };
    let outputs = [large, small];
    let mut layout = PersistentLiveLayout::default();
    let dock = SurfaceId::new(90, 1);
    layout.output_reservations.observe_presentation(
        dock,
        SurfacePresentationRole::ClientPositioned,
        true,
    );
    for (large_x, small_x) in [(1920, 0), (0, 2560), (-2560, 0)] {
        let bounds = [(large, large_x), (small, small_x)].map(|(o, x)| {
            (
                o.id,
                Rect {
                    x,
                    y: 0,
                    width: o.size.width,
                    height: o.size.height,
                },
            )
        });
        fixture
            .wm
            .update_output_work_areas_at(&layout, &outputs, &bounds, small)
            .unwrap();
        let active = fixture.wm.public.as_ref().unwrap().active_output;
        for shell in [true, false] {
            for depth in [24, 32, 0] {
                let band = (depth > 0).then_some(OutputReservation {
                    edge: OutputEdge::Top,
                    depth,
                    span: AxisSpan {
                        start: large_x,
                        end: large_x + 2560,
                    },
                });
                if shell {
                    let claim = band.map(|band| sophia_engine::ShellReservationBand {
                        output: large.id,
                        band,
                    });
                    fixture.wm.set_shell_reservation_bands(claim.as_slice());
                } else {
                    layout
                        .output_reservations
                        .observe_reservations(SurfaceOutputReservations {
                            surface: dock,
                            reservations: band.into_iter().collect(),
                        });
                }
                fixture
                    .wm
                    .refresh_reserved_work_areas(&layout, &outputs, small)
                    .unwrap();
                let public = fixture.wm.public.as_ref().unwrap();
                assert_eq!(public.output_bounds[&large.id], bounds[0].1);
                assert_eq!(
                    public.work_areas[&large.id],
                    Rect {
                        y: depth,
                        height: 1440 - depth,
                        ..bounds[0].1
                    }
                );
                assert_eq!(public.work_areas[&small.id], bounds[1].1);
                assert_eq!(public.active_output, active);
            }
        }
    }
}

pub(super) fn capability(
    output: sophia_engine::HeadlessOutput,
    connector: &str,
) -> LibdrmNativeOutputCapability {
    let mode =
        LibdrmNativeOutputTiming::new(output.size.width as u32, output.size.height as u32, 60_000);
    LibdrmNativeOutputCapability::new(
        output.id,
        output.id.raw() as u32,
        connector,
        [mode],
        Some(mode),
        mode,
        LibdrmNativeVrrPropertyDiscoveryStatus::Unsupported,
    )
    .unwrap()
}

pub(super) fn moved_policy(
    output: sophia_engine::HeadlessOutput,
) -> output_realization::OutputPolicyLayout {
    let mut bounds = wm_output_bounds(&[output]);
    bounds[0].1.x = 8;
    output_realization::OutputPolicyLayout {
        bounds,
        primary: output.id,
        keys: [("DP-2".into(), 1)].into(),
        capabilities: vec![capability(output, "DP-2")],
        timings: BTreeMap::new(),
    }
}

#[test]
fn moved_connector_affinity_and_geometry_share_one_scene_and_invalidate_reused_output_identity() {
    let mut fixture = ReloadFixture::new();
    let output = sophia_engine::HeadlessOutput::deterministic();
    let public = fixture.wm.public.as_mut().unwrap();
    public.output_capabilities = vec![capability(output, "DP-1")];
    public.output_policy_keys = [("DP-1".into(), 1)].into();
    let policy = moved_policy(output);
    let layout = PersistentLiveLayout::default();
    assert_eq!(
        fixture
            .wm
            .update_output_work_areas_for_realization(&layout, &[output], &policy)
            .unwrap(),
        LiveWmRequestAdmission::Admitted
    );
    let public = fixture.wm.public.as_ref().unwrap();
    let scene = public.reducer.scene();
    assert_eq!(scene.outputs[0].policy_key, Some(1));
    assert_eq!(scene.outputs[0].bounds.x, 8);
    assert_eq!(scene.outputs[0].work_area.x, 8);
    assert_eq!(scene.outputs[0].generation, 2);
    assert_eq!(
        public.output_capabilities[0].connector_key(),
        "DP-1",
        "hardware authority still awaits presentation"
    );
    assert_eq!(
        public.output_policy_capabilities.as_ref().unwrap()[0].connector_key(),
        "DP-2"
    );
    let before = scene.clone();
    assert_eq!(
        fixture
            .wm
            .update_output_work_areas_for_realization(&layout, &[output], &policy)
            .unwrap(),
        LiveWmRequestAdmission::Duplicate
    );
    assert_eq!(*fixture.wm.public.as_ref().unwrap().reducer.scene(), before);
}

#[test]
fn preferred_return_moves_the_key_once_without_stealing_live_focus() {
    let mut fixture = ReloadFixture::new();
    let fallback = sophia_engine::HeadlessOutput::deterministic();
    let preferred = sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(fallback.id.raw() + 1),
        ..fallback
    };
    let public = fixture.wm.public.as_mut().unwrap();
    public.output_capabilities = vec![capability(fallback, "DP-2")];
    public.output_policy_keys = [("DP-2".into(), 1)].into();
    let outputs = [fallback, preferred];
    let policy = output_realization::OutputPolicyLayout {
        bounds: wm_output_bounds(&outputs),
        primary: fallback.id,
        keys: [("DP-1".into(), 1)].into(),
        capabilities: vec![capability(fallback, "DP-2"), capability(preferred, "DP-1")],
        timings: BTreeMap::new(),
    };
    fixture
        .wm
        .update_output_work_areas_for_realization(
            &PersistentLiveLayout::default(),
            &outputs,
            &policy,
        )
        .unwrap();
    let scene = fixture.wm.public.as_ref().unwrap().reducer.scene();
    assert_eq!(scene.active_output, fallback.id);
    assert_eq!(
        scene
            .outputs
            .iter()
            .map(|output| (output.output, output.policy_key))
            .collect::<Vec<_>>(),
        [(fallback.id, None), (preferred.id, Some(1))]
    );
}

#[test]
fn duplicate_affinity_is_refused_before_mutating_the_wm_scene() {
    let mut fixture = ReloadFixture::new();
    let first = sophia_engine::HeadlessOutput::deterministic();
    let second = sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(first.id.raw() + 1),
        ..first
    };
    let outputs = [first, second];
    let policy = output_realization::OutputPolicyLayout {
        bounds: wm_output_bounds(&outputs),
        primary: first.id,
        keys: [("DP-1".into(), 1), ("DP-2".into(), 1)].into(),
        capabilities: vec![capability(first, "DP-1"), capability(second, "DP-2")],
        timings: BTreeMap::new(),
    };
    let before = fixture.wm.public.as_ref().unwrap().reducer.scene().clone();
    assert!(
        fixture
            .wm
            .update_output_work_areas_for_realization(
                &PersistentLiveLayout::default(),
                &outputs,
                &policy
            )
            .is_err()
    );
    let public = fixture.wm.public.as_ref().unwrap();
    assert_eq!(*public.reducer.scene(), before);
    assert!(public.output_policy_keys.is_empty());
    assert!(public.output_policy_capabilities.is_none());
}

#[test]
fn same_connector_recovery_preserves_live_focus_instead_of_reapplying_startup_focus() {
    let mut fixture = ReloadFixture::new();
    let first = sophia_engine::HeadlessOutput::deterministic();
    let second = sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(first.id.raw() + 1),
        ..first
    };
    let outputs = [first, second];
    let mut policy = output_realization::OutputPolicyLayout {
        bounds: wm_output_bounds(&outputs),
        primary: second.id,
        keys: [("DP-1".into(), 1), ("DP-2".into(), 2)].into(),
        capabilities: vec![capability(first, "DP-1"), capability(second, "DP-2")],
        timings: BTreeMap::new(),
    };
    fixture
        .wm
        .update_output_work_areas_for_realization(
            &PersistentLiveLayout::default(),
            &outputs,
            &policy,
        )
        .unwrap();
    assert_eq!(fixture.wm.reference_output(), Some(second.id));
    policy.primary = first.id;
    fixture
        .wm
        .update_output_work_areas_for_realization(
            &PersistentLiveLayout::default(),
            &outputs,
            &policy,
        )
        .unwrap();
    assert_eq!(fixture.wm.reference_output(), Some(second.id));
}

#[test]
fn startup_keeps_native_scale_and_stacked_position_through_frontend_publication() {
    use crate::desktop_output_publication::prepare_output_topology_publication;
    use crate::live_output_authority::LiveOutputAuthorityOwner;
    use sophia_engine::{HeadlessOutput, RenderHeadId};
    use sophia_protocol::{
        OutputHeadTargetProposal, OutputLogicalGroupProposal, OutputTopologyCandidate,
        OutputTopologyIntent, OutputTransform, OutputV1Proposal, OutputVrrPolicy, TransactionId,
    };
    let a = HeadlessOutput {
        size: Size {
            width: 1280,
            height: 800,
        },
        ..HeadlessOutput::deterministic()
    };
    let b = HeadlessOutput {
        id: OutputId::from_raw(2),
        size: Size {
            width: 1600,
            height: 900,
        },
        scale: 2,
    };
    let capabilities = [(a, "Virtual-1"), (b, "Virtual-2")].map(|(output, name)| {
        capability(output, name)
            .bind_head(RenderHeadId::from_raw(output.id.raw()))
            .unwrap()
    });
    let snapshot =
        sophia_backend_live::project_live_output_authority_snapshot(&capabilities, &[a, b], 1)
            .unwrap();
    let mut groups = snapshot
        .groups
        .iter()
        .map(|g| OutputLogicalGroupProposal {
            output: g.output,
            logical: g.logical,
            members: g.members.clone(),
        })
        .collect::<Vec<_>>();
    let below = Rect {
        x: 40,
        y: 800,
        width: 800,
        height: 450,
    };
    groups[1].logical = below;
    let proposal = OutputV1Proposal {
        connection_epoch: 1,
        candidate: OutputTopologyCandidate {
            base_topology_epoch: 1,
            intent: OutputTopologyIntent::Apply,
            primary_group_index: 0,
            groups,
            heads: snapshot
                .heads
                .iter()
                .map(|h| OutputHeadTargetProposal {
                    head: h.head,
                    head_generation: h.generation,
                    mode: h.current_mode.unwrap(),
                    transform: OutputTransform::Normal,
                    vrr: OutputVrrPolicy::Disabled,
                })
                .collect(),
        },
    };
    let mut owner = LiveOutputAuthorityOwner::new(1, snapshot.clone()).unwrap();
    owner
        .admit_on_outputs(
            TransactionId::from_raw(1),
            &proposal,
            &capabilities,
            &[b, a],
        )
        .unwrap();
    let effect = owner.active_effect().unwrap();
    assert_eq!(effect.resolved.outputs, [a, b]);
    assert_eq!(owner.published(), &snapshot);
    let frontend =
        prepare_output_topology_publication(&effect.candidate_snapshot, &effect.resolved, 2)
            .unwrap();
    assert_eq!(frontend.outputs[1].logical, below);
    assert_eq!(frontend.outputs[1].pixel_size, b.size);
    assert_eq!(frontend.outputs[1].scale, 2);
    let restored = crate::desktop_output_publication::output_topology_on_outputs(
        &effect.published_snapshot,
        &[b, a],
        3,
    )
    .unwrap();
    assert_eq!(restored.outputs[1].logical, snapshot.groups[1].logical);
    assert_eq!(restored.outputs[1].pixel_size, b.size);
    assert_eq!(restored.outputs[1].scale, 2);

    // Neither a scaled pixel extent nor a scale can be supplied by a wire client.
    let mut peer = LiveOutputAuthorityOwner::new(1, snapshot).unwrap();
    let mut mismatch = b;
    mismatch.size.width -= 1;
    assert!(
        peer.admit_on_outputs(
            TransactionId::from_raw(2),
            &proposal,
            &capabilities,
            &[a, mismatch]
        )
        .is_err()
    );
    assert!(peer.active_effect().is_none());
    peer.admit(TransactionId::from_raw(3), &proposal, &capabilities)
        .unwrap();
    assert_eq!(peer.active_resolved().unwrap().outputs[1].scale, 1);

    let mut wrong = effect.resolved;
    wrong.outputs[1].size.width -= 1;
    assert!(prepare_output_topology_publication(&effect.candidate_snapshot, &wrong, 2).is_err());
}
