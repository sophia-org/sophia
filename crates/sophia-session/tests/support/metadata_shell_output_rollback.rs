//! A change of outputs that is taken back, before and after its retirement is
//! published. Session's service, both stores, the journal and the runtime's
//! rebind are real. Supplied: the decoded allocation request, the picture with
//! its receipt, the held copy and the flips. No peer reads the journal.
use super::super::super::panel_service::{PanelComponentService, Placement};
use super::*;
use sophia_backend_live::session_content_fixture::SessionContentFixture;
use sophia_engine::PresentedContentTarget;
use sophia_runtime::{OutputBindingKey, OutputBindingRow, ShellSessionTransport};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn head(id: u64) -> HeadlessOutput {
    HeadlessOutput {
        id: OutputId::from_raw(id),
        size: Size {
            width: 64,
            height: 32,
        },
        scale: 1,
    }
}

struct Desk {
    bar: PanelComponentService,
    backend: SessionContentFixture,
    scene: sophia_backend_live::LiveProductionCpuScene,
}

impl Desk {
    fn visit(&mut self, t: &mut ShellTransportConnection<'_>, outputs: &[HeadlessOutput]) {
        let bounds = crate::live_session::wm_output_bounds(outputs);
        let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
        t.service_owner_turn().unwrap();
        let runtime = self.backend.runtime_mut();
        self.bar
            .service_content(t, runtime, &self.scene, None, outputs, &bounds, root)
            .unwrap();
        t.poll_io().unwrap();
    }

    /// The runtime's own rebind, and a flip of whatever it then queues.
    fn rebind(&mut self, outputs: &[HeadlessOutput]) {
        let bounds = crate::live_session::wm_output_bounds(outputs);
        self.backend.replace_outputs(outputs, &bounds).unwrap();
        self.flip(outputs);
    }

    fn flip(&mut self, outputs: &[HeadlessOutput]) {
        for output in outputs {
            if self.backend.queued(output.id) {
                self.backend.simulate_submit(output.id);
                self.backend.simulate_completion(output.id);
            }
        }
    }

    /// Ask for a bar on this binding, then show a picture with one target on it.
    fn show(
        &mut self,
        t: &mut ShellTransportConnection<'_>,
        outputs: &[HeadlessOutput],
        key: OutputBindingKey,
        generation: u64,
    ) {
        t.output_request_for_test(
            key,
            ContentAllocationRequest {
                grant: GRANT,
                output: key.output,
                allocation_request_id: key.binding_generation,
                operation: 1,
                role: 1,
                edge: 1,
                prior: Default::default(),
                parent: Default::default(),
                parent_presentation_epoch: 0,
                anchor_parent_rect: Default::default(),
                desired_width: 64,
                desired_height: 8,
                margins: Default::default(),
            },
        );
        self.visit(t, outputs);
        let allocations = t.content_allocation_snapshots();
        let own = allocations.iter().find(|a| a.output == key.output);
        let own = own.expect("a bar on the output");
        // Each picture has a resource of its own.
        let count = u16::try_from(key.binding_generation).unwrap();
        let mut bundle = render_bundle_with_placements(count);
        bundle.placements.drain(..usize::from(count) - 1);
        bundle.placements[0].destination_x_px = 0;
        bundle.output = key.output;
        bundle.candidate_generation = generation;
        bundle.surfaces[0].allocation = own.allocation;
        bundle.surfaces[0].scale_generation = own.scale_generation;
        bundle.surfaces[0].reservation_extent = 0;
        bundle.targets = vec![ContentTarget {
            surface_index: 0,
            action_kind: 1,
            target_id: 1,
            target_generation: 1,
            action_id: 9,
            bounds_px: ContentPixelRect {
                x: 0,
                y: 0,
                width: 10,
                height: 8,
            },
        }];
        bundle.target_flags = vec![0];
        let output = *outputs
            .iter()
            .find(|o| o.id.raw() == key.output.id)
            .unwrap();
        let frame = project_render_bundle(&bundle, output, key.output, &allocations).unwrap();
        self.backend.admit(frame, persistent_layer(t)).unwrap();
        self.flip(outputs);
        let epoch = self
            .backend
            .runtime()
            .shell_content_presentation_epoch(output.id, GRANT, generation)
            .expect("a presented picture");
        self.bar.content.presented.insert(
            key.output,
            PresentedOutputContent {
                catalog: None,
                grant: GRANT,
                candidate_generation: generation,
                presentation_epoch: epoch,
                allocations: vec![(own.allocation, epoch)],
            },
        );
    }

    fn target(&self, output: ContentOutputId) -> Option<PresentedContentTarget> {
        let projections = self.backend.runtime().input_projections();
        let mut shown = projections.iter().flat_map(|p| &p.content);
        let binding = shown.find(|b| b.output == output && b.authority_current)?;
        binding.targets.first().cloned()
    }

    fn click(
        &mut self,
        t: &mut ShellTransportConnection<'_>,
        target: &PresentedContentTarget,
    ) -> Option<u64> {
        let runtime = self.backend.runtime();
        self.bar
            .issue_activation(t, target.clone(), runtime)
            .unwrap()
    }
}

fn bound(t: &ShellTransportConnection<'_>, output: OutputId) -> OutputBindingKey {
    let rows = &t.content_output_bindings().unwrap().rows;
    let key = rows.iter().find_map(|row| match row {
        OutputBindingRow::Bound(key) if key.output.id == output.raw() => Some(*key),
        _ => None,
    });
    key.expect("a bound bar")
}

/// Bars on outputs 1 and 2, each with a picture that takes clicks.
fn with_two_bars(
    run: impl FnOnce(&mut Desk, &mut ShellTransportConnection<'_>, [OutputBindingKey; 2]),
) {
    let root = std::env::temp_dir().join(format!(
        "sophia-rollback-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let limits = ContentLimits {
        max_resource_bytes: 2 << 20,
        max_staging_bytes: 4 << 20,
        max_resident_bytes: 12 << 20,
        max_retiring_bytes: 12 << 20,
        max_allocations_total: 3,
        max_allocations_per_output: 2,
        max_popouts_per_output: 1,
        max_live_resources: 6,
        max_open_transfers: 2,
        max_candidate_targets: 128,
        max_popout_extent_px: 2048,
        ..ContentLimits::prototype(GRANT)
    };
    let uid = rustix::process::geteuid().as_raw();
    let (mut owner, _peer) = ShellSessionTransport::output_bar_for_test(&root, uid, limits);
    let mut t = owner.connection();
    let both = [head(1), head(2)];
    let bounds = crate::live_session::wm_output_bounds(&both);
    let mut bar = PanelComponentService::new(&t, 8, true).unwrap();
    bar.content.each_output = true;
    bar.placement = Placement::Every;
    let mut desk = Desk {
        bar,
        backend: SessionContentFixture::new(&both)
            .unwrap()
            .with_viewports(&bounds),
        scene: sophia_backend_live::LiveProductionCpuScene::new(both[0].size),
    };
    desk.visit(&mut t, &both);
    let keys = both.map(|output| bound(&t, output.id));
    for key in keys {
        desk.show(&mut t, &both, key, 1);
    }
    run(&mut desk, &mut t, keys);
    desk.backend.teardown();
    let _ = std::fs::remove_dir_all(root);
}

/// Output 1 goes, or it stays with another scale.
fn changes() -> [Vec<HeadlessOutput>; 2] {
    let scaled = HeadlessOutput {
        scale: 2,
        ..head(1)
    };
    [vec![head(2)], vec![scaled, head(2)]]
}

/// Golden case m18-rollback.
#[test]
fn a_change_taken_back_before_its_publication_settles_nothing_and_restores_input() {
    for changed in changes() {
        with_two_bars(|desk, t, [a, b]| {
            let both = [head(1), head(2)];
            let first = desk.target(a.output).unwrap();
            let clicked = desk.click(t, &first).expect("output 1 takes clicks");
            // Another output that comes and goes fills the journal. It never
            // gets a source, so neither bar is concerned.
            let mut third = Vec::new();
            for turn in 0.. {
                assert!(turn < 200, "the journal never filled");
                let next = if third.is_empty() {
                    vec![head(3)]
                } else {
                    vec![]
                };
                desk.visit(t, &[&both[..], &next].concat());
                if desk.bar.content.publication_owed {
                    break;
                }
                third = next;
            }
            let with_third = |outputs: &[HeadlessOutput]| [outputs, &third].concat();
            desk.visit(t, &with_third(&both));
            assert!(!desk.bar.content.publication_owed);
            let bindings = t.content_output_bindings().unwrap().clone();
            let allocations = t.content_allocation_snapshots();
            assert_eq!([bound(t, head(1).id), bound(t, head(2).id)], [a, b]);

            // The copy outlives all of this. Its loan ends once, at the end.
            t.with_output_loan_for_test(a, |t| {
                desk.rebind(&changed);
                for _ in 0..2 {
                    desk.visit(t, &with_third(&changed));
                    assert!(desk.bar.content.publication_owed);
                    assert_eq!(t.content_output_bindings(), Some(&bindings));
                    assert_eq!(t.content_allocation_snapshots(), allocations);
                    assert_eq!(desk.click(t, &first), None);
                }
                desk.rebind(&both);
                // The picture is back. Session has not taken the change back yet.
                let restored = desk.target(a.output).expect("the same picture");
                assert_eq!(restored.presentation_epoch, first.presentation_epoch);
                assert_eq!(desk.click(t, &restored), None);
                desk.visit(t, &with_third(&both));
                assert!(!desk.bar.content.publication_owed);
                assert_eq!(t.content_output_bindings(), Some(&bindings));
                assert_eq!(t.content_allocation_snapshots(), allocations);
                let again = desk.click(t, &restored).expect("output 1 takes clicks");
                assert!(again > clicked);
                let other = desk.target(b.output).unwrap();
                assert!(desk.click(t, &other).is_some());
            });
            desk.visit(t, &with_third(&both));
            assert_eq!(t.content_output_bindings(), Some(&bindings));
        });
    }
}

/// Golden case m18-rollback-after-retirement.
#[test]
fn a_change_taken_back_after_its_publication_still_ends_the_old_binding_once() {
    for changed in changes() {
        with_two_bars(|desk, t, [a, b]| {
            let both = [head(1), head(2)];
            let first = desk.target(a.output).unwrap();
            let old = t.content_allocation_snapshots();
            let old = old
                .iter()
                .find(|s| s.output == a.output)
                .unwrap()
                .allocation;
            let retiring = OutputBindingRow::Retiring(a);
            let rows = |t: &ShellTransportConnection<'_>| {
                t.content_output_bindings().unwrap().rows.clone()
            };
            t.with_output_loan_for_test(a, |t| {
                desk.rebind(&changed);
                desk.visit(t, &changed);
                assert!(rows(t).contains(&retiring));
                desk.rebind(&both);
                for _ in 0..2 {
                    desk.visit(t, &both);
                    // The held copy still keeps the source, and nobody else gets it.
                    assert_eq!(rows(t), [retiring, OutputBindingRow::Bound(b)]);
                    assert!(desk.target(a.output).is_none());
                    assert_eq!(desk.click(t, &first), None);
                    let other = desk.target(b.output).unwrap();
                    assert!(desk.click(t, &other).is_some());
                }
            });
            let before = t.content_output_bindings().unwrap().bindings_revision;
            desk.visit(t, &both);
            let settled = t.content_output_bindings().unwrap().clone();
            assert_eq!(settled.bindings_revision, before + 1);
            let fresh = bound(t, head(1).id);
            assert_eq!(fresh.source, a.source);
            assert!(fresh.binding_generation > b.binding_generation);
            assert_eq!(bound(t, head(2).id), b);
            assert!(
                t.content_allocation_snapshots()
                    .iter()
                    .all(|s| s.allocation != old)
            );

            // The end is over: nothing settles it again, here or by its key.
            desk.visit(t, &both);
            assert!(
                t.settle_content_output_binding(tx(900), a, u64::MAX)
                    .is_err()
            );
            assert_eq!(t.content_output_bindings(), Some(&settled));
            assert_eq!(desk.click(t, &first), None);

            desk.show(t, &both, fresh, 2);
            let target = desk.target(fresh.output).unwrap();
            assert_ne!(target.allocation, first.allocation);
            assert!(desk.click(t, &target).is_some());
            assert_eq!(desk.click(t, &first), None);
            assert_eq!(t.content_output_bindings(), Some(&settled));
        });
    }
}

/// m14. The output returns with the same id and the client uses the same
/// target number. Its old reply must not settle an action on the new bar.
#[test]
fn a_late_reply_after_replug_cannot_acknowledge_the_new_bar() {
    with_two_bars(|desk, t, [a, b]| {
        let first = desk.target(a.output).unwrap();
        let old_event = desk.click(t, &first).unwrap();
        let single = [head(2)];
        desk.rebind(&single);
        desk.visit(t, &single);
        let both = [head(1), head(2)];
        desk.rebind(&both);
        desk.visit(t, &both);
        let fresh = bound(t, head(1).id);
        assert_eq!(fresh.source, a.source);
        assert!(fresh.binding_generation > b.binding_generation);
        assert_eq!(bound(t, head(2).id), b);
        desk.show(t, &both, fresh, 2);
        let target = desk.target(fresh.output).unwrap();
        let current = desk.click(t, &target).unwrap();
        desk.bar
            .content
            .check_replug_replies(&first, old_event, current);
        assert_eq!(desk.click(t, &first), None);
    });
}
