//! Supply the selected profile and a held copy. No device, protected
//! component or copy helper is needed to drive the Session service.
use super::*;
use sophia_runtime::{OutputBindingKey, OutputBindingRow, ShellSessionTransport};

fn bound(transport: &ShellTransportConnection<'_>, output: OutputId) -> OutputBindingKey {
    transport
        .content_output_bindings()
        .unwrap()
        .rows
        .iter()
        .find_map(|row| match row {
            OutputBindingRow::Bound(key) if key.output.id == output.raw() => Some(*key),
            _ => None,
        })
        .expect("bound bar")
}

#[test]
fn held_copy_delays_only_its_binding_while_a_neighbor_keeps_its_allocation() {
    let h = Harness::new();
    let grant = ContentGrant {
        connection_epoch: 17,
        content_grant_epoch: 18,
    };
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
        ..ContentLimits::prototype(grant)
    };
    let (mut owner, _peer) = ShellSessionTransport::output_bar_for_test(
        &h.root.join("outputs"),
        rustix::process::geteuid().as_raw(),
        limits,
    );
    let mut t = owner.connection();
    let mut selection = h.owner.plans[0].selection().clone();
    selection.each_output = true;
    let mut bar = PanelComponentService::new(&t, 8, true)
        .unwrap()
        .with_selection(&selection);
    let [left, mut right] = panel_heads();
    right.size = Size {
        width: 128,
        height: 64,
    };
    right.scale = 2;
    let mut backend = SessionContentFixture::new(&[left, right]).unwrap();
    let scene = LiveProductionCpuScene::new(left.size);
    let mut visit = |t: &mut ShellTransportConnection<'_>, outputs: &[HeadlessOutput]| {
        let bounds = crate::live_session::wm_output_bounds(outputs);
        let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
        t.service_owner_turn().unwrap();
        bar.service_content(
            t,
            backend.runtime_mut(),
            &scene,
            None,
            outputs,
            &bounds,
            root,
        )
        .unwrap();
        t.poll_io().unwrap();
    };
    visit(&mut t, &[left, right]);
    let a = bound(&t, left.id);
    let b = bound(&t, right.id);
    assert_ne!(a.source, b.source);
    let original = t.content_output_bindings().unwrap().clone();
    for key in [a, b] {
        t.output_request_for_test(key, wire::panel_request(grant, key.output, 4));
    }
    visit(&mut t, &[right, left]);
    assert_eq!(t.content_output_bindings(), Some(&original));
    let allocations = t.content_allocation_snapshots();
    assert_eq!(allocations.len(), 2);
    let survivor = allocations
        .iter()
        .find(|s| s.output == b.output)
        .unwrap()
        .clone();
    assert_eq!(survivor.pixel.height, 8);
    assert_eq!(survivor.allowed_reservation_extent, 8);
    t.with_output_loan_for_test(a, |t| {
        for _ in 0..2 {
            visit(t, &[right]);
            assert_eq!(bound(t, right.id), b);
            assert!(
                t.content_output_bindings()
                    .unwrap()
                    .rows
                    .contains(&OutputBindingRow::Retiring(a))
            );
            assert_eq!(
                t.content_allocation_snapshots().as_slice(),
                std::slice::from_ref(&survivor)
            );
        }
    });
    visit(&mut t, &[right]);
    assert_eq!(
        t.content_output_bindings().unwrap().rows,
        [OutputBindingRow::Bound(b)]
    );
    visit(&mut t, &[left, right]);
    let replacement = bound(&t, left.id);
    assert_eq!(replacement.source, a.source);
    assert!(replacement.binding_generation > a.binding_generation);
    assert_eq!(bound(&t, right.id), b);
    assert_eq!(t.content_allocation_snapshots(), [survivor]);

    // A rescale can publish Retiring and then its replacement in this pass.
    let scaled = HeadlessOutput { scale: 2, ..left };
    visit(&mut t, &[scaled, right]);
    let rescaled = bound(&t, left.id);
    assert_eq!(rescaled.output, replacement.output);
    assert!(rescaled.binding_generation > replacement.binding_generation);
    assert!(
        backend
            .runtime_mut()
            .register_output_bar(grant, rescaled.output, left)
            .is_err()
    );
}
