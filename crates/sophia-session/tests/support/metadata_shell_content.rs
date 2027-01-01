#![cfg(test)]

use super::*;
use sophia_protocol::*;
use sophia_runtime::{
    ContentCandidateContext, ContentCandidateStore, ContentResourceStore, IsbPixelValidation,
    ValidatedIsbPixels,
};

// The independently reusable native-launcher fixture also includes this
// cross-crate helper; neither fixture owns the other's module tree.
#[cfg(feature = "experimental-combined-frame-job")]
#[path = "metadata_shell_frame_commit_projection.rs"]
mod frame_commit_projection;
#[allow(clippy::duplicate_mod)]
#[path = "../../../sophia-runtime/tests/support/content_isb.rs"]
mod isb;
#[cfg(feature = "experimental-output-bindings")]
#[path = "metadata_shell_output_geometry.rs"]
mod output_geometry;
#[cfg(all(
    feature = "experimental-output-bindings",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[path = "metadata_shell_output_rollback.rs"]
mod output_rollback;
#[path = "metadata_shell_popout.rs"]
mod popout;

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 7,
    content_grant_epoch: 9,
};
const OUTPUT: ContentOutputId = ContentOutputId {
    id: 2,
    generation: 3,
};
const ALLOCATION: ContentAllocationId = ContentAllocationId {
    id: 1,
    generation: 1,
};
fn tx(raw: u64) -> TransactionId {
    TransactionId::from_raw(raw)
}

#[test]
fn output_facts_publish_logical_extents_and_refuse_lossy_scale_conversion() {
    let session = LiveContentSession::new(true, false, None);
    let facts = session
        .output_facts_entry(HeadlessOutput {
            id: OutputId::from_raw(8),
            size: Size {
                width: 2560,
                height: 1440,
            },
            scale: 2,
        })
        .unwrap();
    assert_eq!((facts.local_width, facts.local_height), (1280, 720));
    assert_eq!((facts.scale_numerator, facts.scale_denominator), (2, 1));
    assert!(
        session
            .output_facts_entry(HeadlessOutput {
                id: OutputId::from_raw(8),
                size: Size {
                    width: 2559,
                    height: 1440,
                },
                scale: 2,
            })
            .is_err()
    );
}

#[test]
fn panel_allowance_is_enforced_against_resolved_physical_thickness() {
    let output = HeadlessOutput {
        id: OutputId::from_raw(2),
        size: Size {
            width: 200,
            height: 100,
        },
        scale: 2,
    };
    let request = ContentAllocationRequest {
        grant: GRANT,
        output: OUTPUT,
        allocation_request_id: 1,
        operation: 1,
        role: 1,
        edge: 1,
        prior: ContentAllocationId::default(),
        parent: ContentAllocationId::default(),
        parent_presentation_epoch: 0,
        anchor_parent_rect: ContentPixelRect::default(),
        desired_width: 100,
        desired_height: 16,
        margins: ContentMargins::default(),
    };
    let mut session = LiveContentSession::new(true, false, Some(32));
    let resolved = session
        .resolve_allocation(&request, &[output], &[])
        .unwrap();
    assert_eq!(resolved.pixel.height, 32);
    assert_eq!(resolved.allowed_reservation_extent, 32);

    let mut oversized = request;
    oversized.desired_height = 17;
    assert_eq!(
        session.resolve_allocation(&oversized, &[output], &[]),
        Err(sophia_runtime::ContentAllocationError::Budget)
    );
}

fn allocation() -> ContentAllocationSnapshot {
    ContentAllocationSnapshot {
        native_opening: None,
        output: OUTPUT,
        allocation: ALLOCATION,
        scale_generation: 4,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: ContentMargins::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: 64,
            height: 32,
        },
        pixel: ContentPixelRect {
            x: 10,
            y: 20,
            width: 64,
            height: 32,
        },
        parent: ContentAllocationId::default(),
        anchor_parent_rect: ContentPixelRect::default(),
        allowed_reservation_extent: 32,
    }
}

fn render_bundle() -> ContentRenderBundle {
    render_bundle_with_placements(1)
}

fn render_bundle_with_placements(count: u16) -> ContentRenderBundle {
    let limits = ContentLimits::prototype(GRANT);
    let mut resources = ContentResourceStore::new(limits.clone()).unwrap();
    // The pixels arrive as a real sealed mapping, validated before admission.
    for id in 1..=u64::from(count) {
        isb::accept(
            &mut resources,
            tx(1),
            ContentResourceBegin {
                grant: GRANT,
                resource: ContentResourceId { id, generation: 1 },
                width_px: 2,
                height_px: 1,
                rendered_scale_numerator: 1,
                rendered_scale_denominator: 1,
                pixel_format: 1,
                chunk_count: 1,
                total_bytes: 8,
            },
            &[u8::try_from(id - 1).unwrap(), 0, 255, 255, 0, 128, 0, 128],
            0,
        );
    }
    let mut candidates = ContentCandidateStore::new(limits).unwrap();
    candidates.grant_permit(tx(4), OUTPUT, 1, 1, 0).unwrap();
    candidates
        .begin(
            tx(5),
            ContentCandidateBegin {
                grant: GRANT,
                candidate_generation: 1,
                output: OUTPUT,
                facts_generation: 6,
                pacing_permit: 1,
                interaction_generation: 8,
                surface_count: 1,
                placement_count: u32::from(count),
                target_count: 0,
            },
            1,
        )
        .unwrap();
    candidates
        .chunk(
            tx(6),
            ContentCandidateChunk {
                grant: GRANT,
                candidate_generation: 1,
                chunk_ordinal: 0,
                surfaces: vec![ContentSurface {
                    allocation: ALLOCATION,
                    scale_generation: 4,
                    role: 1,
                    edge: 1,
                    margins: ContentMargins::default(),
                    reservation_extent: 24,
                    parent_surface_index: u16::MAX,
                    anchor_parent_rect: ContentPixelRect::default(),
                }],
                placements: (0..count)
                    .map(|index| ContentPlacement {
                        resource: ContentResourceId {
                            id: u64::from(index) + 1,
                            generation: 1,
                        },
                        surface_index: 0,
                        destination_x_px: 3 + i32::from(index) * 2,
                        destination_y_px: 4,
                    })
                    .collect(),
                targets: vec![],
            },
            2,
        )
        .unwrap();
    let allocation = allocation();
    candidates
        .end(
            tx(7),
            ContentCandidateEnd {
                grant: GRANT,
                candidate_generation: 1,
                surface_count: 1,
                placement_count: u32::from(count),
                target_count: 0,
            },
            ContentCandidateContext {
                output: OUTPUT,
                facts_generation: 6,
                interaction_generation: 8,
                allocations: std::slice::from_ref(&allocation),
            },
            &resources,
            3,
        )
        .unwrap();
    candidates.begin_submission(OUTPUT, 1, 4).unwrap()
}

#[test]
fn reservation_rounds_outward_at_the_acknowledged_scale() {
    let mut bundle = render_bundle();
    bundle.surfaces[0].reservation_extent = 7;
    let mut allocation = allocation();
    allocation.scale_numerator = 5;
    allocation.scale_denominator = 4;
    let root = Rect {
        x: 0,
        y: 0,
        width: 64,
        height: 32,
    };
    let bounds = [(OutputId::from_raw(OUTPUT.id), root)];
    let project = |allocation| candidate_bands(&bundle, &[allocation], &bounds, root);
    assert_eq!(
        project(allocation.clone()).unwrap()[0].band.unwrap().depth,
        6
    );
    allocation.scale_numerator = 0;
    assert!(project(allocation).is_err());
}

#[test]
fn projection_keeps_exact_pixels_and_allocation_local_placement() {
    let bundle = render_bundle();
    let projected = project_render_bundle(
        &bundle,
        HeadlessOutput {
            id: OutputId::from_raw(2),
            size: Size {
                width: 1920,
                height: 1080,
            },
            scale: 1,
        },
        OUTPUT,
        &[allocation()],
    )
    .unwrap();
    assert_eq!(projected.candidate_generation, 1);
    assert_eq!(projected.images.len(), 1);
    assert_eq!(
        projected.images[0].geometry_px,
        Rect {
            x: 13,
            y: 24,
            width: 2,
            height: 1,
        }
    );
    assert_eq!(projected.images[0].resource.cpu_bytes().unwrap().len(), 8);
    assert!(projected.targets.is_empty());
    let allocation = allocation();
    assert_eq!(
        projected.allocations,
        vec![(allocation.allocation, allocation.logical, allocation.pixel)],
        "visible content with no rows must still occlude input"
    );
}

#[test]
fn projection_retains_three_distinct_placements_after_the_bundle_is_dropped() {
    let bundle = render_bundle_with_placements(3);
    let projected = project_render_bundle(
        &bundle,
        HeadlessOutput {
            id: OutputId::from_raw(2),
            size: Size {
                width: 1920,
                height: 1080,
            },
            scale: 1,
        },
        OUTPUT,
        &[allocation()],
    )
    .unwrap();
    assert_eq!(projected.images.len(), 3);
    assert_eq!(projected.allocations.len(), 1);
    assert!(projected.targets.is_empty());
    for (index, image) in projected.images.iter().enumerate() {
        let id = ContentResourceId {
            id: index as u64 + 1,
            generation: 1,
        };
        assert_eq!(
            image.geometry_px,
            Rect {
                x: 13 + index as i32 * 2,
                y: 24,
                width: 2,
                height: 1
            }
        );
        // This pins today's projection, not damage or upload reuse.
        assert_eq!(
            image.node,
            CompositorNodeId::ShellContent {
                grant: GRANT,
                output: OutputId::from_raw(2),
                candidate: 1,
                surface: 0,
                placement: index as u16,
            }
        );
        assert_eq!(
            image.resource.cpu_bytes().unwrap().as_ptr(),
            bundle.resource(id).unwrap().cpu_bytes().unwrap().as_ptr()
        );
    }
    drop(bundle);
    for (index, image) in projected.images.iter().enumerate() {
        assert_eq!(
            image.resource.cpu_bytes().unwrap(),
            &[index as u8, 0, 255, 255, 0, 128, 0, 128]
        );
    }
}

#[test]
fn a_scaled_popout_keeps_the_exact_physical_anchor_origin() {
    let output = HeadlessOutput {
        id: OutputId::from_raw(2),
        size: Size {
            width: 200,
            height: 100,
        },
        scale: 2,
    };
    let parent_id = ContentAllocationId {
        id: 5,
        generation: 1,
    };
    let parent = ContentAllocationSnapshot {
        native_opening: None,
        output: OUTPUT,
        allocation: parent_id,
        scale_generation: 1,
        scale_numerator: 2,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: ContentMargins::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: 100,
            height: 16,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: 200,
            height: 32,
        },
        parent: ContentAllocationId::default(),
        anchor_parent_rect: ContentPixelRect::default(),
        allowed_reservation_extent: 16,
    };
    let request = ContentAllocationRequest {
        grant: GRANT,
        output: OUTPUT,
        allocation_request_id: 1,
        operation: 1,
        role: 2,
        edge: 1,
        prior: ContentAllocationId::default(),
        parent: parent_id,
        parent_presentation_epoch: 8,
        anchor_parent_rect: ContentPixelRect {
            x: 11,
            y: 0,
            width: 10,
            height: 10,
        },
        desired_width: 20,
        desired_height: 10,
        margins: ContentMargins::default(),
    };
    let mut session = LiveContentSession::new(true, false, Some(32));
    let resolved = session
        .resolve_allocation(&request, &[output], &[parent])
        .unwrap();

    assert_eq!(resolved.pixel.x, 11);
    assert_eq!(resolved.pixel.y, 10);
    assert_eq!(resolved.pixel.width, 40);
    assert_eq!(resolved.pixel.height, 20);
    assert_eq!(resolved.logical.x, 5);
    assert_eq!(resolved.allowed_reservation_extent, 0);
}

fn native_allocation_fixture() -> (
    LiveContentSession,
    ContentAllocationRequest,
    NativeLauncherOpening,
    HeadlessOutput,
) {
    let grant = ContentGrant {
        connection_epoch: 4,
        content_grant_epoch: 7,
    };
    let output = ContentOutputId {
        id: 2,
        generation: 1,
    };
    (
        LiveContentSession::new(true, true, None),
        ContentAllocationRequest {
            grant,
            output,
            allocation_request_id: 1,
            operation: 1,
            role: 3,
            edge: 1,
            prior: ContentAllocationId::default(),
            parent: ContentAllocationId::default(),
            parent_presentation_epoch: 0,
            anchor_parent_rect: ContentPixelRect::default(),
            desired_width: 300,
            desired_height: 100,
            margins: ContentMargins::default(),
        },
        NativeLauncherOpening {
            grant,
            opening: 9,
            output,
            catalog_generation: 3,
            state_revision: 1,
        },
        HeadlessOutput {
            id: OutputId::from_raw(2),
            size: Size {
                width: 1600,
                height: 1200,
            },
            scale: 2,
        },
    )
}

#[test]
fn native_allocation_uses_the_published_scale_even_after_returning_to_the_same_ratio() {
    let (mut state, request, opening, mut output) = native_allocation_fixture();
    for (generation, scale) in [(1, 2), (2, 1), (3, 2)] {
        output.scale = scale;
        let facts = state.output_facts_entry(output).unwrap();
        assert_eq!(facts.scale_generation, generation);
        state.facts_generation = generation;
        state.published_facts = vec![facts];
        let allocation = state
            .resolve_native_allocation(&request, opening, &[output])
            .unwrap();
        assert_eq!(allocation.scale_generation, generation);
        assert_eq!(allocation.pixel.width, request.desired_width * scale);
    }
}

#[test]
fn native_allocation_is_bounded_parentless_and_retains_exact_opening() {
    let (mut state, mut request, opening, output) = native_allocation_fixture();
    for (edge, x, y) in [(1, 250, 0), (2, 500, 250), (3, 250, 500), (4, 0, 250)] {
        request.edge = edge;
        let allocation = state
            .resolve_native_allocation(&request, opening, &[output])
            .unwrap();
        assert_eq!(allocation.native_opening, Some(9));
        assert_eq!(allocation.role, 3);
        assert_eq!(allocation.allowed_reservation_extent, 0);
        assert_eq!(allocation.parent, ContentAllocationId::default());
        assert_eq!((allocation.logical.x, allocation.logical.y), (x, y));
        assert_eq!((allocation.pixel.x, allocation.pixel.y), (x * 2, y * 2));
        assert_eq!(
            (allocation.pixel.width, allocation.pixel.height),
            (600, 200)
        );
    }
    assert_eq!(state.next_allocation_id, 5);
}

#[test]
fn native_allocation_refusals_do_not_mint_ids() {
    let (mut state, request, opening, output) = native_allocation_fixture();
    let mut variants = Vec::new();
    let mut wrong = request.clone();
    wrong.output.generation += 1;
    variants.push(wrong);
    let mut wrong = request.clone();
    wrong.grant.content_grant_epoch += 1;
    variants.push(wrong);
    let mut wrong = request.clone();
    wrong.role = 1;
    variants.push(wrong);
    let mut wrong = request.clone();
    wrong.desired_width = 801;
    variants.push(wrong);
    let mut wrong = request.clone();
    wrong.desired_height = 0;
    variants.push(wrong);
    let mut wrong = request.clone();
    wrong.margins.left = -1;
    variants.push(wrong);
    let mut wrong = request.clone();
    wrong.edge = 0;
    variants.push(wrong);
    for wrong in variants {
        assert!(
            state
                .resolve_native_allocation(&wrong, opening, &[output])
                .is_err()
        );
    }
    assert!(
        state
            .resolve_native_allocation(&request, opening, &[])
            .is_err()
    );
    assert_eq!(state.next_allocation_id, 1);
}

#[test]
fn native_resize_keeps_id_and_refuses_generation_exhaustion() {
    let (mut state, mut request, opening, output) = native_allocation_fixture();
    request.operation = 2;
    request.prior = ContentAllocationId {
        id: 20,
        generation: 5,
    };
    assert_eq!(
        state
            .resolve_native_allocation(&request, opening, &[output])
            .unwrap()
            .allocation,
        ContentAllocationId {
            id: 20,
            generation: 6
        }
    );
    request.prior.generation = u64::MAX;
    assert_eq!(
        state.resolve_native_allocation(&request, opening, &[output]),
        Err(sophia_runtime::ContentAllocationError::Budget)
    );
    assert_eq!(state.next_allocation_id, 1);
}

#[test]
fn explicit_component_edge_is_enforced_in_logical_units_before_allocation() {
    use sophia_config::{ShellComponentEdge, ShellComponentReservation};
    let output = HeadlessOutput {
        id: OutputId::from_raw(2),
        size: Size {
            width: 200,
            height: 200,
        },
        scale: 2,
    };
    let mut request = ContentAllocationRequest {
        grant: GRANT,
        output: OUTPUT,
        allocation_request_id: 1,
        operation: 1,
        role: 1,
        edge: 3,
        prior: ContentAllocationId::default(),
        parent: ContentAllocationId::default(),
        parent_presentation_epoch: 0,
        anchor_parent_rect: ContentPixelRect::default(),
        desired_width: 100,
        desired_height: 24,
        margins: ContentMargins::default(),
    };
    let mut session = LiveContentSession::new(true, false, Some(24));
    session.component_reservation = Some(ShellComponentReservation {
        edge: ShellComponentEdge::Bottom,
        max_thickness: 24,
    });
    let initial_id = session.next_allocation_id;
    request.edge = 1;
    assert_eq!(
        session.resolve_allocation(&request, &[output], &[]),
        Err(sophia_runtime::ContentAllocationError::Malformed)
    );
    assert_eq!(session.next_allocation_id, initial_id);
    request.edge = 3;
    request.desired_height = 25;
    assert_eq!(
        session.resolve_allocation(&request, &[output], &[]),
        Err(sophia_runtime::ContentAllocationError::Budget)
    );
    assert_eq!(session.next_allocation_id, initial_id);
    request.desired_height = 24;
    let admitted = session
        .resolve_allocation(&request, &[output], &[])
        .unwrap();
    assert_eq!(admitted.pixel.height, 48);
    assert_eq!(admitted.pixel.y, 152);
    assert_eq!(admitted.allowed_reservation_extent, 48);
}

fn project_pointer_rows(
    bundle: &ContentRenderBundle,
) -> Result<LiveShellContentFrame, &'static str> {
    project_render_bundle(
        bundle,
        HeadlessOutput {
            id: OutputId::from_raw(OUTPUT.id),
            size: Size {
                width: 1920,
                height: 1080,
            },
            scale: 1,
        },
        OUTPUT,
        &[allocation()],
    )
}

fn pointer_bundle() -> ContentRenderBundle {
    let mut bundle = render_bundle();
    bundle.targets = (0..3_u16)
        .map(|index| ContentTarget {
            surface_index: 0,
            action_kind: 1,
            target_id: 3 - u64::from(index),
            target_generation: 1,
            action_id: 9,
            bounds_px: ContentPixelRect {
                x: i32::from(index) * 10,
                y: 0,
                width: 10,
                height: 8,
            },
        })
        .collect();
    bundle.target_flags = vec![0; 3];
    bundle
}

#[test]
fn projection_pointer_flags_follow_their_target_in_candidate_order() {
    use sophia_engine::ContentPointerPolicy;
    use sophia_runtime::content_target_flags::*;
    let mut bundle = pointer_bundle();
    bundle.drag_axis_steps = 256;
    bundle.target_flags = vec![
        PRESS | DRAG_X | STEPS_VERTICAL,
        0,
        HOVER | PRESS | STEPS_HORIZONTAL | DRAG_Y,
    ];
    let frame = project_pointer_rows(&bundle).unwrap();
    let [track, ordinary, vertical] = frame.targets.as_slice() else {
        panic!("expected all three targets");
    };
    assert_eq!(
        [track.target_id, ordinary.target_id, vertical.target_id],
        [3, 2, 1]
    );
    assert_eq!(
        track.pointer,
        ContentPointerPolicy {
            press: true,
            drag_x: true,
            steps_vertical: true,
            drag_axis_steps: 256,
            ..Default::default()
        }
    );
    assert_eq!(ordinary.pointer, ContentPointerPolicy::default());
    assert_eq!(
        vertical.pointer,
        ContentPointerPolicy {
            hover: true,
            press: true,
            drag_y: true,
            steps_horizontal: true,
            drag_axis_steps: 256,
            ..Default::default()
        }
    );
}

#[test]
fn projection_pointer_flags_do_not_add_authority_to_legacy_targets() {
    let frame = project_pointer_rows(&pointer_bundle()).unwrap();
    assert_eq!(frame.targets.len(), 3);
    assert!(
        frame
            .targets
            .iter()
            .all(|row| row.pointer == Default::default())
    );
}

#[test]
fn projection_pointer_flags_must_have_one_word_per_target() {
    let mut bundle = pointer_bundle();
    for count in [0, 2, 4] {
        bundle.target_flags = vec![0; count];
        assert_eq!(
            project_pointer_rows(&bundle).err(),
            Some("content target and pointer flag counts differ")
        );
    }
}

#[test]
fn projection_pointer_flags_refuse_invalid_tracks() {
    use sophia_runtime::content_target_flags::{DRAG_X, PRESS};
    let mut bundle = pointer_bundle();
    for (flags, steps) in [
        (DRAG_X, 256),
        (PRESS | DRAG_X, 0),
        (PRESS | DRAG_X, 15),
        (PRESS | DRAG_X, 4097),
        (1 << 6, 0),
    ] {
        bundle.target_flags[1] = flags;
        bundle.drag_axis_steps = steps;
        assert_eq!(
            project_pointer_rows(&bundle).err(),
            Some("invalid content pointer policy")
        );
    }
}
