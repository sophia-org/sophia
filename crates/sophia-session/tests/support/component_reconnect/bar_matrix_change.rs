//! Revision 22 while output 2 comes, goes, returns and is rescaled. Output 1
//! must keep its bar throughout. Supplied besides the flips and the clicks: the
//! new outputs, which reach the runtime in the order of Session's own rebuild.
use super::lock::{presented, replayed};
use super::*;

pub(super) struct Steps {
    pub(super) done: Vec<serde_json::Value>,
    /// Clicks that the client had taken on each output when the last step ended.
    pub(super) taken: [usize; 2],
}

impl Steps {
    pub(super) fn end(&mut self, bars: &mut Bars, name: &str) {
        bars.quiet();
        let taken = [LEFT, RIGHT].map(|output| bars.taken_on(output));
        let heads = bars.desktop.heads.clone();
        let outputs: Vec<_> = heads
            .iter()
            .map(|head| {
                let place = bars.place(head.id);
                serde_json::json!({
                    "id": head.id.raw(), "x": place.x, "y": place.y,
                    "width": place.width, "height": place.height, "scale": head.scale})
            })
            .collect();
        let mut keys: Vec<_> = bars.rows().iter().filter_map(bound).collect();
        keys.sort_by_key(|key| key.output.id);
        let shown: Vec<_> = keys
            .iter()
            .map(|key| {
                let output = OutputId::from_raw(key.output.id);
                let pictures = bars.desktop.h.backend.bar_pictures(output);
                let [(_, picture)] = pictures.as_slice() else {
                    panic!("one picture expected after {name}")
                };
                let image = picture.description();
                serde_json::json!({
                    "output": key.output.id, "binding": key.binding_generation,
                    "source": key.source, "width": image.width_px, "height": image.height_px,
                    "picture": digest(picture.cpu_bytes().unwrap()),
                    "presented": digest(&bars.pixels(output, bars.bar(output)))})
            })
            .collect();
        let allocated = bars.desktop.allocated();
        let first = allocated.iter().find(|row| row.output.id == LEFT.raw());
        let first = first.unwrap().allocation;
        self.done.push(serde_json::json!({
            "step": name, "outputs": outputs, "bars": shown,
            "work_areas": bars.desktop.work_areas(),
            "allocation": [first.id, first.generation],
            "actions": [taken[0] - self.taken[0], taken[1] - self.taken[1]]}));
        self.taken = taken;
        // Shows where a failed run stopped. The checker does not read it.
        console(&format!("change-step {name} done"));
    }
}

pub(super) fn bound(row: &OutputBindingRow) -> Option<OutputBindingKey> {
    match row {
        OutputBindingRow::Bound(key) => Some(*key),
        _ => None,
    }
}

/// None before Session's first publication, which comes after the welcome.
fn rows(h: &mut Harness, key: ComponentConnectionKey) -> Vec<OutputBindingRow> {
    h.owner
        .with_service(key, |_, wire| {
            let published = wire.content_output_bindings();
            published.map_or_else(Vec::new, |bindings| bindings.rows.clone())
        })
        .unwrap()
}

impl Bars {
    fn rows(&mut self) -> Vec<OutputBindingRow> {
        rows(&mut self.desktop.h, self.desktop.key)
    }

    /// Session's order for a rebuild: pause the bar, settle what is over, put
    /// the outputs to the runtime, resume.
    pub(super) fn rearrange(&mut self, heads: Vec<HeadlessOutput>, bounds: Vec<(OutputId, Rect)>) {
        for output in [LEFT, RIGHT] {
            let find = |heads: &[HeadlessOutput]| heads.iter().find(|h| h.id == output).copied();
            if find(&heads) != find(&self.desktop.heads) {
                self.shown[index(output)].clear();
            }
        }
        let Harness { owner, backend, .. } = &mut self.desktop.h;
        owner.pause_presentation(true).unwrap();
        owner
            .settle_revocations(Some(backend.runtime_mut()))
            .unwrap();
        backend.replace_outputs(&heads, &bounds).unwrap();
        owner.set_presentation_available(true).unwrap();
        (self.desktop.heads, self.desktop.bounds) = (heads, bounds);
    }

    /// Every output that is there has its bar, and no other does.
    pub(super) fn whole(&mut self) -> bool {
        let heads = self.desktop.heads.clone();
        let rows = self.rows();
        rows.len() == heads.len()
            && rows.iter().all(|row| bound(row).is_some())
            && self.desktop.allocated().len() == heads.len()
            && self.desktop.h.owner.work_area_bands().len() == heads.len()
            && heads.iter().all(|head| {
                let pictures = self.desktop.h.backend.bar_pictures(head.id);
                let [(_, picture)] = pictures.as_slice() else {
                    return false;
                };
                let drawn = digest(picture.cpu_bytes().unwrap());
                self.desktop.h.backend.shown(head.id).is_some()
                    && drawn == digest(&self.pixels(head.id, self.bar(head.id)))
            })
    }
}

pub(super) fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let one = (asked.heads[..1].to_vec(), asked.bounds[..1].to_vec());
    let two = (asked.heads.clone(), asked.bounds.clone());
    // The same pixels at twice the scale.
    let mut scaled = two.clone();
    scaled.0[1].scale = 2;
    scaled.1[1].1.width /= 2;
    scaled.1[1].1.height /= 2;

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
    let reserved = serde_json::json!({
        "outputs": bars.desktop.heads.len(), "sources": mapped_pictures(&pid)});

    let (heads, bounds) = two.clone();
    bars.rearrange(heads, bounds);
    bars.until("bar on the new output", Bars::whole);
    steps.end(&mut bars, "added");

    // Output 2 goes while it shows a popout.
    let second = |bars: &mut Bars| {
        let rows = bars.rows();
        let mut keys = rows.iter().filter_map(bound);
        keys.find(|key| key.output.id == RIGHT.raw()).unwrap()
    };
    let key = second(&mut bars);
    let original = presented(&bars.desktop.h, RIGHT);
    bars.press(RIGHT, 2);
    bars.until("popout on output 2", |bars| bars.popouts(RIGHT) == 1);
    bars.quiet();
    let (heads, bounds) = one.clone();
    bars.rearrange(heads, bounds);
    bars.until("end of output 2 and its popout", Bars::whole);
    let absent = replayed(&mut bars.desktop.h, std::slice::from_ref(&original));
    steps.end(&mut bars, "popout-removed");
    let removed = serde_json::json!({
        "output": 2, "binding": key.binding_generation, "end": "removed", "dismissed": 0});

    // The one popout of the connection is free again.
    bars.press(LEFT, 2);
    bars.until("popout on output 1", |bars| bars.popouts(LEFT) == 1);
    bars.quiet();
    let place = bars.place(LEFT);
    let dismissed = bars.press_at((place.x + place.width - 8, place.y + place.height - 8));
    bars.until("end of the popout on output 1", |bars| {
        bars.popouts(LEFT) == 0 && bars.whole()
    });
    steps.end(&mut bars, "popout-dismissed");
    let dismissed = serde_json::json!({
        "output": 1, "binding": 1, "end": "dismissed", "dismissed": dismissed});

    let (heads, bounds) = two.clone();
    bars.rearrange(heads, bounds);
    bars.until("bar on the output that returned", Bars::whole);
    let returned = replayed(&mut bars.desktop.h, &[original]);
    steps.end(&mut bars, "replugged");

    // Output 2 goes while its copy is held.
    let key = second(&mut bars);
    let prior = presented(&bars.desktop.h, RIGHT);
    let slot = usize::from(key.source) - 1;
    let settled = bars.probe().unwrap().settled[slot];
    let requests = bars.requests[slot].len();
    bars.hold(key.source, true);
    bars.press(RIGHT, 1);
    bars.until("copy request for output 2", |bars| {
        bars.requests[slot].len() > requests
    });
    let held = Instant::now();
    bars.until("click taken on output 2", |bars| bars.taken(RIGHT, 1) == 1);
    let before = bars.shown[0].len();
    bars.repaint(LEFT);
    let other_shown = bars.shown[0].len() - before;
    let (heads, bounds) = one;
    bars.rearrange(heads, bounds);
    let retiring = OutputBindingRow::Retiring(key);
    bars.until("retiring output", |bars| bars.rows().contains(&retiring));
    let during_copy = replayed(&mut bars.desktop.h, std::slice::from_ref(&prior));
    steps.end(&mut bars, "held-removed");
    let waiting = bars.probe().unwrap();
    let still = waiting.held[slot] && bars.rows().contains(&retiring);
    bars.hold(key.source, false);
    assert!(held.elapsed() < HELD, "held for {:?}", held.elapsed());
    bars.until("end of the held output", Bars::whole);
    bars.repaint(LEFT);
    steps.end(&mut bars, "settled");
    let held = serde_json::json!({
        "output": 2, "binding": key.binding_generation,
        "requests": bars.requests[slot].len() - requests, "retiring": still,
        "other_shown": other_shown, "settled_while_held": waiting.settled[slot] - settled,
        "settled": bars.probe().unwrap().settled[slot] - settled});

    let (heads, bounds) = two;
    bars.rearrange(heads, bounds);
    bars.until("bar on the output that returned again", Bars::whole);
    // Same output and target number, different lifetime. Submit the old
    // target and the current one through the very same Session entry point.
    let fresh = presented(&bars.desktop.h, RIGHT);
    assert_eq!(
        (prior.output.id, prior.target_id),
        (fresh.output.id, fresh.target_id)
    );
    assert_ne!(prior.allocation, fresh.allocation);
    let replaced = replayed(&mut bars.desktop.h, &[prior]);
    let before = (bars.taken(RIGHT, 1), bars.shown[1].len());
    let accepted = replayed(&mut bars.desktop.h, &[fresh]);
    assert_eq!(accepted, 1, "a current target must still activate");
    bars.until("current target on the replacement bar", |bars| {
        bars.taken(RIGHT, 1) > before.0 && bars.shown[1].len() > before.1
    });
    steps.end(&mut bars, "replugged-again");

    let old = second(&mut bars);
    let unscaled = presented(&bars.desktop.h, RIGHT);
    let (heads, bounds) = scaled;
    bars.rearrange(heads, bounds);
    bars.until("bar at the new scale", |bars| {
        bars.whole() && bars.rows().iter().all(|row| bound(row) != Some(old))
    });
    let rescaled = replayed(&mut bars.desktop.h, &[unscaled]);
    steps.end(&mut bars, "rescaled");
    bars.repaint(LEFT);
    steps.end(&mut bars, "last-click");

    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    assert_eq!(bars.desktop.client(), (pid, members.clone()));
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": bars.desktop.launches, "processes": members.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "reserved": reserved, "steps": steps.done,
            "popouts": [removed, dismissed], "held": held,
            "targets": {"absent": absent, "returned": returned, "retiring": during_copy,
                        "replaced": replaced, "current": accepted, "rescaled": rescaled}})
    ));
    bars.desktop.finish();
}

/// A made-up bar on output 1 while output 2 goes and returns at twice the scale.
#[test]
fn a_bar_is_shown_again_after_the_other_output_changes() {
    let heads = [LEFT, RIGHT].map(head);
    let bounds = [(LEFT, at(0, 0)), (RIGHT, at(64, 0))];
    let mut h = Harness::new();
    h.backend = SessionContentFixture::new(&heads)
        .unwrap()
        .with_viewports(&bounds);
    h.backend.keep_pictures();
    h.wm = Some(wm_on_both(LEFT).1);
    let (key, mut peer) = pull_bar(&mut h);
    assert!(rows(&mut h, key).is_empty(), "nothing is published yet");
    h.service_at(&heads, &bounds, ComponentPresentation::Active);
    facts(&mut h, key, &mut peer);
    allocate(&mut h, key, &mut peer, &heads, &bounds, (1, LEFT));
    show(&mut h, key, &mut peer, &heads, LEFT);
    let before = h.backend.shown(LEFT).unwrap().clone();

    let mut scaled = heads;
    scaled[1].scale = 2;
    scaled[1].size = Size {
        width: 128,
        height: 64,
    };
    for count in [1, 2] {
        h.backend
            .replace_outputs(&scaled[..count], &bounds[..count])
            .unwrap();
        assert!(h.backend.shown(LEFT).is_none(), "the old flip is over");
        for (output, _) in &bounds[..count] {
            assert!(h.backend.queued(*output));
            h.backend.simulate_submit(*output);
            h.backend.simulate_completion(*output);
        }
        assert_eq!(h.backend.shown(LEFT).unwrap().bytes, before.bytes);
        let size = h.backend.shown(RIGHT).map(|frame| frame.size);
        assert_eq!(size, (count == 2).then_some(scaled[1].size));
    }
}
