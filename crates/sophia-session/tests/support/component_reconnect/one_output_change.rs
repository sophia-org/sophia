//! The selected output is lost while a one-row bar is on screen (t543, m32).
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
    for output in to {
        if h.backend.queued(output.id) {
            h.backend.simulate_submit(output.id);
            h.backend.simulate_completion(output.id);
        }
    }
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
