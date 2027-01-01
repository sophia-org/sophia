//! Outputs change while a one-row bar is on screen (t543, m32 and m33).
//! Session's pause, settlement, component pass and the runtime's rebind are
//! real. Supplied: the order of the owner loop's rebuild, the placement rule as
//! in the parent, and the flips.
use super::*;
use crate::live_session::{LiveOutputTopologyPhase, LiveOutputTopologyQuarantine};

/// Every output keeps its place, so only the change itself can move a bar.
fn places(outputs: &[HeadlessOutput]) -> Vec<(OutputId, Rect)> {
    let place = |output: &HeadlessOutput| Rect {
        height: output.size.height,
        ..at(64 * (output.id.raw() as i32 - 1), 0)
    };
    outputs.iter().map(|o| (o.id, place(o))).collect()
}

fn flip(h: &mut Harness, outputs: &[HeadlessOutput]) {
    for output in outputs {
        if h.backend.queued(output.id) {
            h.backend.simulate_submit(output.id);
            h.backend.simulate_completion(output.id);
        }
    }
}

/// The owner turn's order for a rebuild: a last pass under the quarantine, the
/// pause, its settlement, the rebind, then ordinary passes.
fn change(h: &mut Harness, from: &[HeadlessOutput], to: &[HeadlessOutput]) {
    let hotplug = LiveOutputTopologyPhase::Quarantined(LiveOutputTopologyQuarantine::Hotplug);
    let waiting = ComponentPresentation::for_turn(true, hotplug, false, false);
    h.service_at(from, &places(from), waiting);
    #[cfg(feature = "experimental-output-bindings")]
    h.owner.pause_presentation(true).unwrap();
    #[cfg(not(feature = "experimental-output-bindings"))]
    h.owner.set_presentation_available(false).unwrap();
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    h.backend.replace_outputs(to, &places(to)).unwrap();
    flip(h, to);
    for _ in 0..2 {
        h.service_at(to, &places(to), ComponentPresentation::Active);
    }
}

/// A launch that is told of one output, and shows a picture there.
fn launch(
    h: &mut Harness,
    outputs: &[HeadlessOutput],
    expected: OutputId,
) -> (ComponentConnectionKey, ShellConnection) {
    let (key, mut peer) = pull_bar(h);
    h.service_at(outputs, &places(outputs), ComponentPresentation::Active);
    let told = facts(h, key, &mut peer);
    assert_eq!(told.facts_generation, 1);
    assert_eq!(told.outputs.len(), 1);
    assert_eq!(told.outputs[0].output, content_id(expected));
    let bounds = places(outputs);
    let granted = allocate(h, key, &mut peer, outputs, &bounds, (1, expected));
    assert_eq!(granted.status, 1);
    show(h, key, &mut peer, outputs, expected);
    h.service_at(outputs, &bounds, ComponentPresentation::Active);
    assert!(shows(h, expected, key));
    (key, peer)
}

/// m32: losing the selected output ends the launch, which hears of no empty
/// set. The next launch selects the output that is left.
#[test]
fn a_shown_bar_ends_with_its_output_and_the_next_launch_selects_again() {
    let heads = panel_heads();
    for (lost, left) in [(LEFT, RIGHT), (RIGHT, LEFT)] {
        let mut h = Harness::new();
        h.backend = SessionContentFixture::new(&heads).unwrap();
        let (_root, wm) = wm_on_both(lost);
        h.wm = Some(wm);
        let (old, mut peer) = launch(&mut h, &heads, lost);
        assert_eq!(h.owner.work_area_bands()[0].output, lost);

        set_primary(h.wm.as_mut().unwrap(), left);
        change(&mut h, &heads, &[head(left)]);
        assert_ne!(
            h.owner.phase(old).ok(),
            Some(ComponentConnectionPhase::Connected)
        );
        // Whatever the ended launch can still read names no outputs.
        let deadline = Instant::now() + Duration::from_secs(5);
        while let Ok(record) = peer.poll_content() {
            assert!(
                !matches!(record, Some((_, ShellContentRecord::OutputFacts(_)))),
                "an ending bar was told of outputs"
            );
            assert!(Instant::now() < deadline, "the connection stayed open");
            std::thread::yield_now();
        }
        drop(peer);
        assert!(!shows(&mut h, left, old));

        let (fresh, _peer) = launch(&mut h, &[head(left)], left);
        assert_ne!(fresh.grant, old.grant);
        let bands = h.owner.work_area_bands();
        assert_eq!(bands.len(), 1);
        assert_eq!(bands[0].output, left);
    }
}

#[cfg(feature = "experimental-output-bindings")]
fn target(
    h: &Harness,
    output: OutputId,
    key: ComponentConnectionKey,
) -> sophia_engine::PresentedContentTarget {
    let projections = h.backend.runtime().input_projections();
    let shown = projections.iter().find(|p| p.output == output).unwrap();
    let mut own = shown.content.iter().filter(|b| b.grant == key.grant);
    let binding = own.next().expect("the bar is on screen");
    assert!(own.next().is_none());
    assert!(binding.authority_current);
    assert_eq!(
        binding.targets[0].presentation_epoch,
        binding.presentation_epoch
    );
    binding.targets[0].clone()
}

#[cfg(feature = "experimental-output-bindings")]
fn press(h: &mut Harness, target: &sophia_engine::PresentedContentTarget) -> Option<u64> {
    component_service::issue_component_activation(
        &mut h.owner,
        target.clone(),
        h.backend.runtime(),
        &mut h.catalog,
    )
    .unwrap()
}

/// Clicks the picture on screen. The action must be the client's next record,
/// so a change before it published nothing.
#[cfg(feature = "experimental-output-bindings")]
fn click(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    outputs: &[HeadlessOutput],
    own: OutputId,
) {
    let target = target(h, own, key);
    let event = press(h, &target).expect("the shown target takes input");
    let record = h.owner.with_service(key, |_, t| wire::read(t, peer).1);
    let ShellContentRecord::Action(action) = record.unwrap() else {
        panic!("the click was not the next record")
    };
    assert_eq!(
        (action.event_id, action.output, action.presentation_epoch),
        (event, content_id(own), target.presentation_epoch)
    );
    let ack = ShellContentRecord::ActionAck(wire::consumed(&action));
    h.owner
        .with_service(key, |_, t| wire::send(t, peer, ack))
        .unwrap();
    h.service_at(outputs, &places(outputs), ComponentPresentation::Active);
}

/// m33: another output comes, changes and goes. The client is sent nothing, its
/// facts, allocation, reservation and picture stay, and it still takes input.
#[cfg(feature = "experimental-output-bindings")]
#[test]
fn changes_to_another_output_leave_a_shown_bar_as_it_was() {
    for (own, other) in [(LEFT, RIGHT), (RIGHT, LEFT)] {
        let mut h = Harness::new();
        let alone = [head(own)];
        h.backend = SessionContentFixture::new(&alone).unwrap();
        let (_root, wm) = wm_on_both(own);
        h.wm = Some(wm);
        let (key, mut peer) = launch(&mut h, &alone, own);
        let allocations = |h: &mut Harness| {
            h.owner
                .with_service(key, |_, t| t.content_allocation_snapshots())
                .unwrap()
        };
        let allocated = allocations(&mut h);
        assert_eq!(allocated.len(), 1);
        let bands = h.owner.work_area_bands();
        assert_eq!(bands.len(), 1);
        let picture = target(&h, own, key);
        click(&mut h, key, &mut peer, &alone, own);

        let mut taller = head(other);
        taller.size.height *= 2;
        let mut from = alone.to_vec();
        for (request, to) in [
            vec![head(own), head(other)],
            vec![taller, head(own)],
            vec![HeadlessOutput { scale: 2, ..taller }, head(own)],
            alone.to_vec(),
            vec![head(other), head(own)],
        ]
        .into_iter()
        .enumerate()
        {
            change(&mut h, &from, &to);
            assert_eq!(
                h.owner.phase(key).unwrap(),
                ComponentConnectionPhase::Connected
            );
            assert_eq!(allocations(&mut h), allocated);
            assert_eq!(h.owner.work_area_bands(), bands);
            assert_eq!(target(&h, own, key), picture);
            click(&mut h, key, &mut peer, &to, own);
            // The other output is still not this bar's.
            let asked = (request as u64 + 2, other);
            let refused = allocate(&mut h, key, &mut peer, &to, &places(&to), asked);
            assert_eq!(
                (refused.status, refused.reason),
                (2, ContentReason::OutputLost as u16)
            );
            from = to;
        }

        // The first facts generation still serves the next picture.
        let _pixels = h.submit_panel(key, &mut peer, &from, content_id(own), 2, 1);
        h.backend.simulate_completion(own);
        with_bar_shown(&mut h, key);
        h.owner
            .with_service(key, |_, t| wire::outcome(t, &mut peer, 2, 2))
            .unwrap();
        let next = target(&h, own, key);
        assert_eq!(next.candidate_generation, 2);
        assert_ne!(next.presentation_epoch, picture.presentation_epoch);
        assert_eq!(press(&mut h, &picture), None);
        click(&mut h, key, &mut peer, &from, own);
    }
}

/// The pause keeps the bar only until Session compares its own row.
#[cfg(feature = "experimental-output-bindings")]
#[test]
fn a_change_to_its_own_output_still_ends_a_shown_bar() {
    let mut taller = head(LEFT);
    taller.size.height *= 2;
    for own in [
        taller,
        HeadlessOutput {
            scale: 2,
            ..head(LEFT)
        },
    ] {
        let heads = panel_heads();
        let mut h = Harness::new();
        h.backend = SessionContentFixture::new(&heads).unwrap();
        let (_root, wm) = wm_on_both(LEFT);
        h.wm = Some(wm);
        let (key, _peer) = launch(&mut h, &heads, LEFT);
        change(&mut h, &heads, &[own, head(RIGHT)]);
        assert_ne!(
            h.owner.phase(key).ok(),
            Some(ComponentConnectionPhase::Connected)
        );
        assert!(!shows(&mut h, LEFT, key));
    }
}

#[cfg(feature = "experimental-output-bindings")]
#[test]
fn a_pause_keeps_only_a_placed_bar_and_seat_loss_still_ends_it() {
    let mut h = Harness::new();
    let (key, _bar) = pull_bar(&mut h);
    let (neighbor, _menu) = wire::connect(&mut h.owner, 1);
    set_placement(&mut h, key, Placement::On(LEFT));
    let connected = Some(ComponentConnectionPhase::Connected);
    h.owner.pause_presentation(true).unwrap();
    assert_eq!(h.owner.phase(key).ok(), connected);
    assert_ne!(h.owner.phase(neighbor).ok(), connected);
    h.owner.pause_presentation(false).unwrap();
    assert_ne!(h.owner.phase(key).ok(), connected);
}

/// A lock during the rebuild ends what the old picture could still do.
#[cfg(feature = "experimental-output-bindings")]
#[test]
fn a_lock_during_a_rebuild_leaves_a_shown_bar_only_fresh_input() {
    let alone = [head(LEFT)];
    let both = panel_heads();
    let mut h = Harness::new();
    h.backend = SessionContentFixture::new(&alone).unwrap();
    let (_root, wm) = wm_on_both(LEFT);
    h.wm = Some(wm);
    let (key, mut peer) = launch(&mut h, &alone, LEFT);
    let before = target(&h, LEFT, key);

    h.owner.pause_presentation(true).unwrap();
    assert_eq!(press(&mut h, &before), None);
    h.owner.interrupt_paused_bar(8).unwrap();
    h.backend.queue_lock(Some(super::super::lock::lock_cover()));
    flip(&mut h, &alone);
    h.backend.replace_outputs(&both, &places(&both)).unwrap();
    flip(&mut h, &both);
    h.service_at(&both, &places(&both), ComponentPresentation::Covered);
    assert_eq!(press(&mut h, &before), None);

    h.backend.queue_lock(None);
    flip(&mut h, &both);
    h.service_at(&both, &places(&both), ComponentPresentation::Active);
    let after = target(&h, LEFT, key);
    assert_eq!(after.presentation_epoch, before.presentation_epoch);
    assert!(!sophia_engine::content_target_continues(&before, &after));
    assert_eq!(press(&mut h, &before), None);
    click(&mut h, key, &mut peer, &both, LEFT);
}
