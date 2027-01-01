//! Revision 22 when output 2 joins output 1, goes with its popout on screen and
//! another copy for it outstanding, and is back before that copy ends. Output 1
//! is used meanwhile, and alone again at the end.
//! Supplied: the outputs, the flips, the hold, the clicks and the activations.
use super::change::{Steps, bound};
use super::lock::{presented, replayed};
use super::*;

/// Side by side the outputs are as asked. Stacked, output 2 is also this far to
/// the right, and its pixels are at twice the scale.
const OFFSET: i32 = 40;

fn arrange(asked: &Request) -> (Vec<HeadlessOutput>, Vec<(OutputId, Rect)>) {
    let (mut heads, mut bounds) = (asked.heads.clone(), asked.bounds.clone());
    let place = &mut bounds[1].1;
    if place.y != 0 {
        heads[1].scale = 2;
        place.x += OFFSET;
        place.width /= 2;
        place.height /= 2;
    }
    // Its popout must fit below its bar.
    assert!(place.width >= POPOUT.0 && place.height >= POPOUT.1 + i32::from(THICKNESS));
    (heads, bounds)
}

/// What source 2 has done since the popout's own copy.
struct Counts {
    requests: usize,
    settled: u64,
}

impl Counts {
    fn now(bars: &mut Bars, slot: usize) -> Self {
        Self {
            requests: bars.requests[slot].len(),
            settled: bars.probe().unwrap().settled[slot],
        }
    }

    fn since(&self, first: &Self) -> [u64; 2] {
        let requests = self.requests - first.requests;
        [requests as u64, self.settled - first.settled]
    }
}

/// Session's rows, and the number of the facts it published with them.
fn published(bars: &mut Bars) -> (u64, Vec<OutputBindingRow>) {
    let desktop = &mut bars.desktop;
    let read = desktop.h.owner.with_service(desktop.key, |_, wire| {
        let bindings = wire.content_output_bindings().unwrap();
        (bindings.facts_generation, bindings.rows.clone())
    });
    read.unwrap()
}

pub(super) fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let two = arrange(asked);
    let one = (two.0[..1].to_vec(), two.1[..1].to_vec());
    let scale = two.0[1].scale as i32;
    let launch = Request {
        heads: one.0.clone(),
        bounds: one.1.clone(),
        ..asked.clone()
    };
    let mut bars = Bars {
        desktop: Desktop::start(&launch, leaf, client),
        shown: Default::default(),
        requests: Default::default(),
    };
    while bars.desktop.welcome.is_none() {
        bars.desktop.poll();
    }
    let mut steps = Steps {
        done: Vec::new(),
        taken: [0; 2],
    };
    bars.until("bar on the only output", Bars::whole);
    steps.end(&mut bars, "alone");
    let (pid, members) = bars.desktop.client();
    let (heads, bounds) = two.clone();
    bars.rearrange(heads, bounds);
    bars.until("bar on the new output", Bars::whole);
    steps.end(&mut bars, "added");
    let allocations = bars.allocations();
    let (_, rows) = published(&mut bars);
    let mut keys = rows.iter().filter_map(bound);
    let key = keys.find(|key| key.output.id == RIGHT.raw()).unwrap();
    let slot = usize::from(key.source) - 1;
    let idle = presented(&bars.desktop.h, RIGHT);

    // The popout's frame is ready, and its flip has to wait. What the screen
    // shows is still the bar alone, so this click is one on the bar. The client
    // owes a repaint for it, which needs the source that the popout has used.
    bars.press(RIGHT, 2);
    bars.until_held_back("frame with the popout", RIGHT, |bars| {
        bars.desktop.h.backend.queued(RIGHT)
    });
    assert_eq!(bars.desktop.h.backend.bar_pictures(RIGHT).len(), 2);
    assert_eq!((bars.taken(RIGHT, 2), bars.popouts(RIGHT)), (1, 0));
    assert_eq!(bars.probe().unwrap().issued[slot], None);
    let first = Counts::now(&mut bars, slot);
    bars.hold(key.source, true);
    let held = Instant::now();
    let (_, early) = bars.press(RIGHT, 1);
    bars.until_held_back("click before the flip", RIGHT, |bars| {
        bars.taken(RIGHT, 1) == 1
    });
    assert_eq!((early, bars.popouts(RIGHT)), (0, 0));
    bars.until("popout on screen and a copy", |bars| {
        bars.popouts(RIGHT) == 1 && bars.probe().unwrap().issued[slot].is_some()
    });
    // The client reads that its popout is shown. One that lends early has the
    // copy out at the flip, and would hear of the removal first.
    bars.quiet();

    // All of this is read after the last pass before the removal.
    let waiting = bars.probe().unwrap();
    let popout = {
        let pictures = bars.desktop.h.backend.bar_pictures(RIGHT);
        let [_, (at, picture)] = pictures.as_slice() else {
            panic!("a bar and its popout expected")
        };
        let place = bars.place(RIGHT);
        let rect = Rect {
            x: place.x + at.x / scale,
            y: place.y + at.y / scale,
            width: at.width / scale,
            height: at.height / scale,
        };
        serde_json::json!({
            "output": RIGHT.raw(), "shown": bars.popouts(RIGHT),
            "width": at.width, "height": at.height,
            "picture": digest(picture.cpu_bytes().unwrap()),
            "presented": digest(&bars.pixels(RIGHT, rect)),
            "copy_held": waiting.held[slot] && waiting.issued[slot].is_some()})
    };
    let last = presented(&bars.desktop.h, RIGHT);
    assert_ne!(idle.presentation_epoch, last.presentation_epoch);
    let old = [idle, last];
    let mut counts = vec![Counts::now(&mut bars, slot).since(&first)];

    let retiring = OutputBindingRow::Retiring(key);
    let (heads, bounds) = one.clone();
    bars.rearrange(heads, bounds);
    bars.until("retiring output", |bars| {
        published(bars).1.contains(&retiring)
    });
    let mut stale = vec![replayed(&mut bars.desktop.h, &old)];
    steps.end(&mut bars, "removed");

    bars.repaint(LEFT);
    steps.end(&mut bars, "used");
    let mut kept = vec![published(&mut bars).1.contains(&retiring)];
    counts.push(Counts::now(&mut bars, slot).since(&first));

    // Back with the same id, and published, while the old copy still holds.
    let (facts, _) = published(&mut bars);
    let (heads, bounds) = two;
    bars.rearrange(heads, bounds);
    bars.until("publication of the returned output", |bars| {
        published(bars).0 > facts
    });
    stale.push(replayed(&mut bars.desktop.h, &old));
    steps.end(&mut bars, "returned");
    kept.push(published(&mut bars).1.contains(&retiring));
    counts.push(Counts::now(&mut bars, slot).since(&first));
    let waiting = bars.probe().unwrap();
    assert!(waiting.held[slot] && waiting.issued[slot].is_some());

    // The late copy ends. No copy for the new binding can have started yet.
    bars.hold(key.source, false);
    assert!(held.elapsed() < HELD, "held for {:?}", held.elapsed());
    bars.until("end of the old binding", |bars| {
        !published(bars).1.contains(&retiring)
    });
    counts.push(Counts::now(&mut bars, slot).since(&first));
    bars.until("bar on the returned output", Bars::whole);
    stale.push(replayed(&mut bars.desktop.h, &old));
    steps.end(&mut bars, "settled");
    counts.push(Counts::now(&mut bars, slot).since(&first));
    // Every picture that output 2 has shown since it returned.
    let returned = bars.shown[index(RIGHT)].clone();

    // The same entry point takes a target of the new bar. Then a routed click.
    let fresh = presented(&bars.desktop.h, RIGHT);
    for old in &old {
        assert_eq!(
            (old.output.id, old.target_id),
            (fresh.output.id, fresh.target_id)
        );
        assert_ne!(old.allocation, fresh.allocation);
    }
    let shown = bars.shown[index(RIGHT)].len();
    let current = replayed(&mut bars.desktop.h, &[fresh]);
    assert_eq!(current, 1, "a current target must still activate");
    bars.until("repaint after the activation", |bars| {
        bars.taken(RIGHT, 1) == 2 && bars.shown[index(RIGHT)].len() > shown
    });
    steps.end(&mut bars, "activated");
    bars.repaint(RIGHT);
    steps.end(&mut bars, "clicked");

    let (heads, bounds) = one;
    bars.rearrange(heads, bounds);
    bars.until("bar on the last output", Bars::whole);
    bars.repaint(LEFT);
    steps.end(&mut bars, "single");
    let cancelled = bars.probe().unwrap().cancelled;

    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    assert_eq!(bars.desktop.client(), (pid, members.clone()));
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": bars.desktop.launches, "processes": members.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "steps": steps.done, "allocations": allocations,
            "unplug": {
                "binding": key.binding_generation, "source": key.source,
                "popout": popout, "retiring": kept, "counts": counts,
                "supplied_cancellations": cancelled, "returned_pictures": returned,
                // Given to Session by this fixture. No pointer was there.
                "injected": {"old_targets": old.len(), "old": stale, "current": current}}})
    ));
    bars.desktop.finish();
}

/// The click before the flip, with a made-up client. The same place takes a
/// target before the flip and closes the popout after it.
#[test]
fn a_popout_that_is_not_flipped_yet_leaves_the_bar_its_clicks() {
    let heads = [output()];
    let bounds = crate::live_session::wm_output_bounds(&heads);
    let mut h = Harness::new();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let facts = scale::publish(&mut h, key, &mut peer, &heads, None).facts_generation;
    let request = wire::panel_request(key.grant, OUTPUT, 1);
    let parent = scale::allocate(&mut h, key, &mut peer, &heads, &request);
    let _pixels = h.submit_panel(key, &mut peer, &heads, OUTPUT, 1, facts);
    h.complete(key, &mut peer, 1);
    let shown = h.backend.runtime().input_projections()[0].content[0].clone();
    let request = ContentAllocationRequest {
        allocation_request_id: 2,
        role: 2,
        parent: parent.allocation,
        parent_presentation_epoch: shown.presentation_epoch,
        anchor_parent_rect: ContentPixelRect {
            x: 31,
            y: 0,
            width: 1,
            height: 1,
        },
        desired_width: 1,
        ..request
    };
    let child = scale::allocate(&mut h, key, &mut peer, &heads, &request);
    dismissal::submit_popout_frame(&mut h, key, &mut peer, &child, facts, 2);
    h.backend.simulate_submit(heads[0].id);
    let at = target(&h.backend, heads[0].id, None);
    assert_eq!(route_click(&mut h, &heads, &bounds, at), 0);
    h.owner
        .with_service(key, |_, t| t.poll_io().unwrap())
        .unwrap();
    let record = h.owner.with_service(key, |_, t| wire::read(t, &mut peer).1);
    let ShellContentRecord::Action(action) = record.unwrap() else {
        panic!("an action")
    };
    assert_eq!((action.kind, action.allocation), (1, parent.allocation));
    h.complete(key, &mut peer, 2);
    assert_eq!(route_click(&mut h, &heads, &bounds, at), 1);
}
